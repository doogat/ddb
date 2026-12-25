//! Generated query field names must not collide with the fixed `Query`
//! fields or with each other.

use super::*;

/// `(member name, member type)` in declaration order.
pub(super) type Members = Vec<(String, String)>;

pub(super) fn typedef(name: &str) -> TableSchema {
    make_table_schema(name, vec![simple_column("label")])
}

pub(super) fn singleton(name: &str) -> TableSchema {
    TableSchema {
        singleton: true,
        ..typedef(name)
    }
}

pub(super) fn try_sdl(schemas: Vec<TableSchema>) -> Result<String, String> {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = test_actor_and_pool(tmp.path());
    build_schema(actor, pool, schemas, None).map(|schema| schema.sdl())
}

/// Members of `type <name>` with descriptions and arguments removed.
///
/// Descriptions go first: some contain `}`, which `sdl_type_members` takes
/// for the end of the type block.
pub(super) fn members(sdl: &str, name: &str) -> Members {
    let undescribed: String = sdl.split("\"\"\"").step_by(2).collect();
    let mut depth = 0_usize;
    let mut bare = String::new();
    for c in sdl_type_members(&undescribed, name).join("\n").chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if depth == 0 => bare.push(c),
            _ => {}
        }
    }
    bare.lines()
        .map(|line| {
            let (member, ty) = line.split_once(": ").expect("member must be `name: Type`");
            (member.to_string(), ty.to_string())
        })
        .collect()
}

fn query_fields(schemas: Vec<TableSchema>) -> Members {
    let sdl = try_sdl(schemas).expect("schema should build");
    members(&sdl, "Query")
}

pub(super) fn has(fields: &Members, name: &str) -> bool {
    fields.iter().any(|(field, _)| field == name)
}

/// Type of the member called exactly `name`, which must be declared once.
pub(super) fn type_of<'a>(fields: &'a Members, name: &str) -> &'a str {
    let types: Vec<&str> = fields
        .iter()
        .filter(|(field, _)| field == name)
        .map(|(_, ty)| ty.as_str())
        .collect();
    assert_eq!(
        types.len(),
        1,
        "`{name}` must be declared exactly once, got: {fields:?}"
    );
    types[0]
}

/// `capabilities` stays the fixed handshake field: declared once, and neither
/// a typedef connection nor a list. Its type name is not part of this contract.
fn assert_handshake_field_kept(fields: &Members) {
    let ty = type_of(fields, "capabilities");
    assert!(
        !ty.trim_end_matches('!').ends_with("Connection") && !ty.starts_with('['),
        "`capabilities` must stay the handshake field, got type: {ty}"
    );
}

/// Whole-word check, so `fooies_list` does not count as a mention of `fooies`.
fn mentions(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|token| token == word)
}

/// Query fields of `schemas`, after checking that the reversed slice gives the
/// same names and types.
fn query_fields_in_any_order(schemas: Vec<TableSchema>) -> Members {
    let reversed: Vec<TableSchema> = schemas.iter().rev().cloned().collect();
    let mut fields = query_fields(schemas);
    let mut reversed_fields = query_fields(reversed);
    fields.sort();
    reversed_fields.sort();
    assert_eq!(
        fields, reversed_fields,
        "slice order must not change the field names"
    );
    fields
}

#[tokio::test]
async fn list_field_yields_to_a_fixed_query_field() {
    let fields = query_fields(vec![typedef("capability"), typedef("tag")]);

    assert_handshake_field_kept(&fields);
    assert_eq!(
        type_of(&fields, "capabilities_list"),
        "CapabilityConnection!"
    );
    assert_eq!(
        type_of(&fields, "capabilitiesAggregate"),
        "CapabilityAggregate!"
    );
    assert!(!has(&fields, "capabilities_listAggregate"));

    // Every fixed field is reserved, not only `capabilities`.
    assert_eq!(type_of(&fields, "tags"), "[TagInfo!]!");
    assert_eq!(type_of(&fields, "tags_list"), "TagConnection!");
    assert_eq!(type_of(&fields, "tagsAggregate"), "TagAggregate!");
}

#[tokio::test]
async fn generated_fields_yield_to_other_fixed_query_fields() {
    let fixed = query_fields(vec![]);
    let fields = query_fields(vec![
        typedef("openAction"),
        singleton("search"),
        singleton("sql"),
    ]);

    for name in ["openActions", "search", "sql"] {
        assert_eq!(
            type_of(&fields, name),
            type_of(&fixed, name),
            "fixed field `{name}` must keep its type"
        );
    }
    assert_eq!(
        type_of(&fields, "openActions_list"),
        "OpenActionConnection!"
    );
    assert_eq!(
        type_of(&fields, "openActionsAggregate"),
        "OpenActionAggregate!"
    );
    assert_eq!(type_of(&fields, "search_singleton"), "Search");
    assert_eq!(type_of(&fields, "sql_singleton"), "Sql");
}

#[tokio::test]
async fn singleton_field_yields_to_the_fixed_capabilities_field() {
    let sdl = try_sdl(vec![singleton("capabilities")]).expect("schema should build");

    let fields = members(&sdl, "Query");
    assert_handshake_field_kept(&fields);
    assert_eq!(type_of(&fields, "capabilities_singleton"), "Capabilities");
    assert_eq!(
        type_of(&fields, "capabilitieses"),
        "CapabilitiesConnection!"
    );
    assert_eq!(
        type_of(&fields, "capabilitiesesAggregate"),
        "CapabilitiesAggregate!"
    );
    assert!(!has(&fields, "capabilities_list"));

    // Only the query field is renamed.
    let mutations = members(&sdl, "Mutation");
    type_of(&mutations, "update_capabilities");
    type_of(&mutations, "upsert_capabilities");
    assert!(!has(&mutations, "update_capabilities_singleton"));
    assert!(!has(&mutations, "upsert_capabilities_singleton"));
}

#[tokio::test]
async fn renamed_list_field_wins_over_a_singleton_field_in_any_order() {
    let fields =
        query_fields_in_any_order(vec![typedef("capability"), singleton("capabilities_list")]);

    assert_handshake_field_kept(&fields);
    assert_eq!(
        type_of(&fields, "capabilities_list"),
        "CapabilityConnection!"
    );
    assert_eq!(
        type_of(&fields, "capabilities_list_singleton"),
        "Capabilities_list"
    );
}

#[tokio::test]
async fn plain_list_field_wins_over_a_singleton_field_in_any_order() {
    let fields = query_fields_in_any_order(vec![typedef("bookmark"), singleton("bookmarks")]);

    assert_eq!(type_of(&fields, "bookmarks"), "BookmarkConnection!");
    assert_eq!(type_of(&fields, "bookmarksAggregate"), "BookmarkAggregate!");
    assert_eq!(type_of(&fields, "bookmarks_singleton"), "Bookmarks");
    assert_eq!(type_of(&fields, "bookmarkses"), "BookmarksConnection!");
    assert!(!has(&fields, "bookmarks_list"));
}

#[tokio::test]
async fn aggregate_field_wins_over_a_singleton_field_in_any_order() {
    let fields =
        query_fields_in_any_order(vec![typedef("bookmark"), singleton("bookmarksAggregate")]);

    assert_eq!(type_of(&fields, "bookmarks"), "BookmarkConnection!");
    assert_eq!(type_of(&fields, "bookmarksAggregate"), "BookmarkAggregate!");
    assert_eq!(
        type_of(&fields, "bookmarksAggregate_singleton"),
        "BookmarksAggregate"
    );
}

#[tokio::test]
async fn singleton_fields_are_named_in_slice_order() {
    let fields = query_fields(vec![singleton("tags"), singleton("tags_singleton")]);
    assert_eq!(type_of(&fields, "tags"), "[TagInfo!]!");
    assert_eq!(type_of(&fields, "tags_singleton"), "Tags");
    assert_eq!(
        type_of(&fields, "tags_singleton_singleton"),
        "Tags_singleton"
    );

    // Reversed, `tags_singleton` takes its bare name and `tags` has none left.
    let err = try_sdl(vec![singleton("tags_singleton"), singleton("tags")])
        .expect_err("`tags` has no free singular name");
    for word in ["tags", "tags_singleton"] {
        assert!(
            mentions(&err, word),
            "error must mention `{word}`, got: {err}"
        );
    }
}

#[tokio::test]
async fn typedefs_with_the_same_plural_get_names_in_slice_order() {
    for (first, second) in [("fooy", "fooie"), ("fooie", "fooy")] {
        let fields = query_fields(vec![typedef(first), typedef(second)]);
        let first_type = first.replacen('f', "F", 1);
        let second_type = second.replacen('f', "F", 1);

        assert_eq!(
            type_of(&fields, "fooies"),
            format!("{first_type}Connection!")
        );
        assert_eq!(
            type_of(&fields, "fooiesAggregate"),
            format!("{first_type}Aggregate!")
        );
        assert_eq!(
            type_of(&fields, "fooies_list"),
            format!("{second_type}Connection!")
        );
        assert_eq!(
            type_of(&fields, "fooies_listAggregate"),
            format!("{second_type}Aggregate!")
        );
    }
}

#[tokio::test]
async fn exhausted_list_names_fail_the_build_and_name_the_typedef() {
    for names in [["fooy", "fooie", "fooY"], ["fooY", "fooie", "fooy"]] {
        let err = try_sdl(names.map(typedef).to_vec())
            .expect_err("a third typedef with the same plural has no free list name");

        for word in [names[2], "fooies", "fooies_list"] {
            assert!(
                mentions(&err, word),
                "error for {names:?} must mention `{word}`, got: {err}"
            );
        }
    }
}

#[tokio::test]
async fn list_names_exhausted_by_a_fixed_field_fail_the_build() {
    for [first, second] in [["capability", "capabilitie"], ["capabilitie", "capability"]] {
        let err = try_sdl(vec![typedef(first), typedef(second)])
            .expect_err("the fixed field and the first typedef take both list names");

        for word in [second, "capabilities", "capabilities_list"] {
            assert!(
                mentions(&err, word),
                "error must mention `{word}`, got: {err}"
            );
        }
    }
}

#[tokio::test]
async fn typedef_without_a_collision_only_adds_its_plain_names() {
    let fixed = query_fields(vec![]);
    assert_handshake_field_kept(&fixed);

    let added: Members = query_fields(vec![typedef("bookmark")])
        .into_iter()
        .filter(|field| !fixed.contains(field))
        .collect();

    let expected = [
        ("bookmarks", "BookmarkConnection!"),
        ("bookmarksAggregate", "BookmarkAggregate!"),
    ]
    .map(|(name, ty)| (name.to_string(), ty.to_string()));
    assert_eq!(added, expected);
}

/// Execute `request` and return its data, failing on any GraphQL error.
pub(super) async fn run(
    schema: &async_graphql::dynamic::Schema,
    request: &str,
) -> serde_json::Value {
    let res = schema.execute(request).await;
    assert!(
        res.errors.is_empty(),
        "`{request}` failed: {:?}",
        res.errors
    );
    res.data.into_json().unwrap()
}

/// Run each SQL statement through the public `executeSql` mutation.
pub(super) async fn seed(actor: &ActorHandle, pool: &ReadPool, statements: &[&str]) {
    let seeder = build_schema(actor.clone(), pool.clone(), vec![], None).unwrap();
    for sql in statements {
        let request = format!(r#"mutation {{ executeSql(sql: "{sql}") {{ message }} }}"#);
        run(&seeder, &request).await;
    }
}

#[tokio::test]
async fn renamed_fields_resolve_to_the_rows_of_their_own_typedef() {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = test_actor_and_pool(tmp.path());
    let statements = [
        "CREATE TABLE capability (label TEXT)",
        "CREATE TABLE fooy (label TEXT)",
        "CREATE TABLE fooie (label TEXT)",
        "INSERT INTO capability (label) VALUES ('cap one')",
        "INSERT INTO capability (label) VALUES ('cap two')",
        "INSERT INTO fooie (label) VALUES ('only fooie')",
    ];
    seed(&actor, &pool, &statements).await;

    let schemas = ["capability", "fooy", "fooie"].map(typedef).to_vec();
    let schema = build_schema(actor, pool, schemas, None).expect("schema should build");

    let data = run(
        &schema,
        r#"{
            capabilities_list { totalCount items { type } }
            capabilitiesAggregate { count }
            fooies { totalCount }
            fooies_list { totalCount items { type } }
            fooies_listAggregate { count }
        }"#,
    )
    .await;
    assert_eq!(
        data,
        serde_json::json!({
            "capabilities_list": {
                "totalCount": 2,
                "items": [{ "type": "capability" }, { "type": "capability" }],
            },
            "capabilitiesAggregate": { "count": 2 },
            "fooies": { "totalCount": 0 },
            "fooies_list": { "totalCount": 1, "items": [{ "type": "fooie" }] },
            "fooies_listAggregate": { "count": 1 },
        })
    );
}

#[tokio::test]
async fn renamed_singleton_field_resolves_to_the_singleton_row() {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = test_actor_and_pool(tmp.path());
    let statements = [
        "CREATE TABLE bookmark (label VARCHAR(50))",
        "CREATE TABLE bookmarks (label VARCHAR(50))",
        "INSERT INTO bookmark (label) VALUES ('list row')",
        "INSERT INTO bookmarks (label) VALUES ('singleton row')",
        "ALTER TABLE bookmarks SET SINGLETON",
    ];
    seed(&actor, &pool, &statements).await;

    let schemas = vec![typedef("bookmark"), singleton("bookmarks")];
    let schema = build_schema(actor, pool, schemas, None).expect("schema should build");

    let data = run(
        &schema,
        "{ bookmarks { items { type label } } bookmarks_singleton { type label } }",
    )
    .await;
    assert_eq!(
        data,
        serde_json::json!({
            "bookmarks": { "items": [{ "type": "bookmark", "label": "list row" }] },
            "bookmarks_singleton": { "type": "bookmarks", "label": "singleton row" },
        })
    );
}

#[tokio::test]
async fn renamed_list_and_aggregate_fields_apply_their_arguments() {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = test_actor_and_pool(tmp.path());
    let statements = [
        "CREATE TABLE capability (label VARCHAR(50))",
        "INSERT INTO capability (label) VALUES ('red')",
        "INSERT INTO capability (label) VALUES ('blue')",
        "INSERT INTO capability (label) VALUES ('red')",
    ];
    seed(&actor, &pool, &statements).await;

    let schemas = vec![typedef("capability")];
    let schema = build_schema(actor, pool, schemas, None).expect("schema should build");

    let data = run(
        &schema,
        r#"{
            capabilities_list(where: { label: { eq: "red" } }, limit: 1) {
                totalCount
                items { label }
            }
            capabilitiesAggregate(groupBy: "label") { count groups { key count } }
        }"#,
    )
    .await;
    assert_eq!(
        data,
        serde_json::json!({
            "capabilities_list": { "totalCount": 2, "items": [{ "label": "red" }] },
            "capabilitiesAggregate": {
                "count": 3,
                "groups": [{ "key": "blue", "count": 1 }, { "key": "red", "count": 2 }],
            },
        })
    );
}

#[tokio::test]
async fn renamed_fields_declare_the_arguments_of_an_unrenamed_field() {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = test_actor_and_pool(tmp.path());
    let schemas = vec![typedef("capability"), typedef("bookmark")];
    let schema = build_schema(actor, pool, schemas, None).expect("schema should build");

    let data = run(
        &schema,
        r#"{ __type(name: "Query") { fields { name args { name } } } }"#,
    )
    .await;
    let fields = data["__type"]["fields"].as_array().unwrap();
    let args = |name: &str| {
        let field = fields.iter().find(|field| field["name"] == name);
        field.unwrap_or_else(|| panic!("Query must have `{name}`"))["args"].clone()
    };

    assert_eq!(args("capabilities_list"), args("bookmarks"));
    assert_eq!(args("capabilitiesAggregate"), args("bookmarksAggregate"));
}
