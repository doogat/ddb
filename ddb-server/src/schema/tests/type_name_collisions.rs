//! Generated object type names must not replace the handshake type, the other
//! fixed types or each other.

use super::field_name_collisions::{
    has, members, run, seed, singleton, try_sdl, type_of, typedef, Members,
};
use super::*;
// Imported, not written as paths: `tests/graphql_capabilities.rs` looks for the
// path form in every file under `src/schema/` to check the resolver.
use crate::capabilities::{capabilities, version};

/// Typedef names that generate a reserved type name, with that type name.
const RESERVED: [(&str, &str); 9] = [
    ("doogat", "Doogat"),
    ("type-def", "TypeDef"),
    ("checkbox-item", "CheckboxItem"),
    ("unlinked-mention", "UnlinkedMention"),
    ("suggestion", "Suggestion"),
    ("stale-doogat", "StaleDoogat"),
    ("orphan-doogat", "OrphanDoogat"),
    ("broken-sequence", "BrokenSequence"),
    ("tag-entry", "TagEntry"),
];

/// Other typedef names that generate the same reserved type names.
const RESERVED_OTHER_SPELLINGS: [(&str, &str); 9] = [
    ("Doogat", "Doogat"),
    ("typeDef", "TypeDef"),
    ("checkboxItem", "CheckboxItem"),
    ("unlinkedMention", "UnlinkedMention"),
    ("Suggestion", "Suggestion"),
    ("staleDoogat", "StaleDoogat"),
    ("OrphanDoogat", "OrphanDoogat"),
    ("Broken-sequence", "BrokenSequence"),
    ("TagEntry", "TagEntry"),
];

fn with_columns(name: &str, columns: &[&str]) -> TableSchema {
    make_table_schema(name, columns.iter().map(|c| simple_column(c)).collect())
}

/// `bookmark` with its own `label` and a `target` REFERENCES column.
fn bookmark_referencing(target: &str) -> TableSchema {
    let reference = ColumnDef {
        references: Some(target.into()),
        ..simple_column("target")
    };
    make_table_schema("bookmark", vec![simple_column("label"), reference])
}

fn sdl_of(schemas: Vec<TableSchema>) -> String {
    try_sdl(schemas).expect("schema should build")
}

/// How many times `sdl` declares an object type called exactly `name`.
fn declarations(sdl: &str, name: &str) -> usize {
    let header = format!("type {name} {{");
    sdl.lines().filter(|line| *line == header).count()
}

/// The handshake type is called `type_name`, is what `Query.capabilities`
/// returns, and has exactly its two fields.
fn assert_handshake_type(sdl: &str, type_name: &str) {
    assert_eq!(
        type_of(&members(sdl, "Query"), "capabilities"),
        format!("{type_name}!")
    );
    assert_eq!(declarations(sdl, type_name), 1);
    let mut fields = members(sdl, type_name);
    fields.sort();
    let expected =
        [("flags", "[String!]!"), ("version", "String!")].map(|(n, t)| (n.into(), t.into()));
    assert_eq!(fields, expected, "members of `{type_name}`");
}

/// Executing the handshake with `schemas` returns the real version and flags.
async fn assert_handshake_executes(schemas: Vec<TableSchema>) {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = test_actor_and_pool(tmp.path());
    let schema = build_schema(actor, pool, schemas, None).expect("schema should build");

    let data = run(&schema, "{ capabilities { version flags } }").await;
    assert_eq!(
        data,
        serde_json::json!({
            "capabilities": { "version": version(), "flags": capabilities() },
        })
    );
}

/// `actual` declares the same schema as `expected`. The root types, `Doogat`
/// and `fixed_type` are compared first, for a readable failure.
fn assert_same_schema(actual: &str, expected: &str, fixed_type: &str, case: &str) {
    for name in ["Query", "Mutation", "Subscription", "Doogat", fixed_type] {
        assert_eq!(
            members(actual, name),
            members(expected, name),
            "{case}: members of `{name}`"
        );
    }
    assert!(actual == expected, "{case}: SDL differs, got:\n{actual}");
}

/// The typedef has its object type with `column`, its `list` field, its
/// `accessor` on `Doogat` and its subscription field.
fn assert_typedef_exposed(sdl: &str, type_name: &str, column: &str, list: &str, accessor: &str) {
    assert_eq!(declarations(sdl, type_name), 1, "`{type_name}`");
    type_of(&members(sdl, type_name), column);
    assert_eq!(
        type_of(&members(sdl, "Query"), list),
        format!("{type_name}Connection!")
    );
    assert_eq!(type_of(&members(sdl, "Doogat"), accessor), type_name);
    type_of(&members(sdl, "Subscription"), &format!("{accessor}Changed"));
}

#[tokio::test]
async fn handshake_type_is_server_capabilities_without_typedefs() {
    let sdl = sdl_of(vec![]);

    assert_handshake_type(&sdl, "ServerCapabilities");
    assert_eq!(declarations(&sdl, "Capabilities"), 0);
    assert_eq!(declarations(&sdl, "ServerCapabilities_"), 0);
}

#[tokio::test]
async fn capabilities_typedef_does_not_replace_the_handshake_type() {
    let schemas = vec![with_columns("capabilities", &["region", "tier"])];
    let sdl = sdl_of(schemas.clone());

    assert_handshake_type(&sdl, "ServerCapabilities");
    assert_eq!(declarations(&sdl, "Capabilities"), 1);
    let own = members(&sdl, "Capabilities");
    type_of(&own, "region");
    type_of(&own, "tier");
    assert!(!has(&own, "version") && !has(&own, "flags"), "got: {own:?}");
    assert_eq!(
        type_of(&members(&sdl, "Query"), "capabilitieses"),
        "CapabilitiesConnection!"
    );

    assert_handshake_executes(schemas).await;
}

#[tokio::test]
async fn capabilities_singleton_does_not_replace_the_handshake_type() {
    let sdl = sdl_of(vec![singleton("capabilities")]);

    assert_handshake_type(&sdl, "ServerCapabilities");
    assert_eq!(
        type_of(&members(&sdl, "Query"), "capabilities_singleton"),
        "Capabilities"
    );
    let own = members(&sdl, "Capabilities");
    type_of(&own, "label");
    assert!(!has(&own, "version") && !has(&own, "flags"), "got: {own:?}");

    assert_handshake_executes(vec![singleton("capabilities")]).await;
}

#[tokio::test]
async fn rows_of_a_capabilities_typedef_resolve_beside_the_handshake() {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = test_actor_and_pool(tmp.path());
    let statements = [
        "CREATE TABLE capabilities (label VARCHAR(50))",
        "INSERT INTO capabilities (label) VALUES ('typed row')",
    ];
    seed(&actor, &pool, &statements).await;
    let schemas = vec![typedef("capabilities")];
    let schema = build_schema(actor, pool, schemas, None).expect("schema should build");

    let data = run(
        &schema,
        "{ capabilities { version flags } capabilitieses { items { label } } }",
    )
    .await;
    assert_eq!(
        data,
        serde_json::json!({
            "capabilities": { "version": version(), "flags": capabilities() },
            "capabilitieses": { "items": [{ "label": "typed row" }] },
        })
    );
}

#[tokio::test]
async fn row_of_a_capabilities_singleton_resolves_beside_the_handshake() {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = test_actor_and_pool(tmp.path());
    let statements = [
        "CREATE TABLE capabilities (label VARCHAR(50))",
        "INSERT INTO capabilities (label) VALUES ('only row')",
    ];
    seed(&actor, &pool, &statements).await;
    let schemas = vec![singleton("capabilities")];
    let schema = build_schema(actor, pool, schemas, None).expect("schema should build");

    let data = run(
        &schema,
        "{ capabilities { version flags } capabilities_singleton { label } }",
    )
    .await;
    assert_eq!(
        data,
        serde_json::json!({
            "capabilities": { "version": version(), "flags": capabilities() },
            "capabilities_singleton": { "label": "only row" },
        })
    );
}

#[tokio::test]
async fn handshake_type_yields_to_a_server_capabilities_typedef() {
    for is_singleton in [false, true] {
        let schemas = vec![TableSchema {
            singleton: is_singleton,
            ..with_columns("server-capabilities", &["region", "tier"])
        }];
        let sdl = sdl_of(schemas.clone());

        assert_handshake_type(&sdl, "ServerCapabilities_");
        assert_eq!(declarations(&sdl, "ServerCapabilities"), 1);
        let own = members(&sdl, "ServerCapabilities");
        type_of(&own, "region");
        type_of(&own, "tier");
        assert!(!has(&own, "version") && !has(&own, "flags"), "got: {own:?}");

        let query = members(&sdl, "Query");
        assert_eq!(
            type_of(&query, "serverCapabilitieses"),
            "ServerCapabilitiesConnection!"
        );
        assert_eq!(
            type_of(&members(&sdl, "Doogat"), "serverCapabilities"),
            "ServerCapabilities"
        );
        type_of(&members(&sdl, "Subscription"), "serverCapabilitiesChanged");

        assert_eq!(has(&query, "server_capabilities"), is_singleton);
        let mutations = members(&sdl, "Mutation");
        for name in ["update_server_capabilities", "upsert_server_capabilities"] {
            assert_eq!(has(&mutations, name), is_singleton, "mutation `{name}`");
        }

        assert_handshake_executes(schemas).await;
    }
}

#[tokio::test]
async fn handshake_type_appends_underscores_until_the_name_is_free() {
    let sdl = sdl_of(vec![typedef("serverCapabilities")]);
    assert_handshake_type(&sdl, "ServerCapabilities_");

    // Only the suffixed name is taken: the plain name is free.
    let sdl = sdl_of(vec![typedef("server-capabilities_")]);
    assert_handshake_type(&sdl, "ServerCapabilities");

    let [one, two, three] = [
        "server-capabilities",
        "server-capabilities_",
        "server-capabilities__",
    ];
    for (names, handshake_type) in [
        (vec![one, two], "ServerCapabilities__"),
        (vec![two, one], "ServerCapabilities__"),
        (vec![one, two, three], "ServerCapabilities___"),
        (vec![three, one, two], "ServerCapabilities___"),
    ] {
        let schemas: Vec<TableSchema> = names.iter().map(|name| typedef(name)).collect();
        let sdl = sdl_of(schemas.clone());

        assert_handshake_type(&sdl, handshake_type);
        for name in &names {
            let type_name = name.replace("server-c", "ServerC");
            assert_eq!(declarations(&sdl, &type_name), 1, "`{name}` in {names:?}");
            type_of(&members(&sdl, &type_name), "label");
        }
        assert_handshake_executes(schemas).await;
    }
}

#[tokio::test]
async fn handshake_type_keeps_its_name_for_similar_typedef_names() {
    for (name, type_name) in [
        ("server_capability", "Server_capability"),
        ("server-capability", "ServerCapability"),
        ("server_capabilities", "Server_capabilities"),
        ("my-server-capabilities", "MyServerCapabilities"),
    ] {
        let sdl = sdl_of(vec![typedef(name)]);

        assert_handshake_type(&sdl, "ServerCapabilities");
        assert_eq!(declarations(&sdl, "ServerCapabilities_"), 0, "`{name}`");
        type_of(&members(&sdl, type_name), "label");
    }
}

/// `BookmarkWhere` filter input of the `target` column, with its input fields.
async fn target_filter(target: &str) -> serde_json::Value {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = test_actor_and_pool(tmp.path());
    let schemas = vec![
        bookmark_referencing(target),
        with_columns(target, &["region"]),
    ];
    let schema = build_schema(actor, pool, schemas, None).expect("schema should build");

    let data = run(
        &schema,
        r#"{ __type(name: "BookmarkWhere") {
            inputFields { name type { name inputFields { name type { name } } } }
        } }"#,
    )
    .await;
    let fields = data["__type"]["inputFields"].as_array().unwrap();
    let field = fields.iter().find(|field| field["name"] == "target");
    field.expect("BookmarkWhere must have `target`")["type"].clone()
}

#[tokio::test]
async fn references_to_server_capabilities_keep_their_relation_filter() {
    let filter = target_filter("server-capabilities").await;
    let fields = filter["inputFields"].as_array().expect("an input object");
    assert!(
        fields.iter().any(|field| field["name"] == "region"),
        "the filter must reach the columns of the target, got: {filter}"
    );

    // Same filter as for a target whose type name collides with nothing.
    let renamed = filter.to_string().replace("ServerCapabilities", "Gizmo");
    assert_eq!(renamed, target_filter("gizmo").await.to_string());
}

#[tokio::test]
async fn duplicate_table_names_keep_only_the_first_typedef() {
    let first = with_columns("bookmark", &["url"]);
    let second = TableSchema {
        singleton: true,
        ..with_columns("bookmark", &["isbn"])
    };
    let third = with_columns("bookmark", &["shelf"]);

    for (order, kept, dropped) in [
        ([&first, &second, &third], "url", ["isbn", "shelf"]),
        ([&second, &first, &third], "isbn", ["url", "shelf"]),
        ([&third, &second, &first], "shelf", ["url", "isbn"]),
    ] {
        let mut schemas: Vec<TableSchema> = order.into_iter().cloned().collect();
        schemas.push(typedef("gizmo"));
        let sdl = sdl_of(schemas);

        assert_eq!(declarations(&sdl, "Bookmark"), 1);
        let own = members(&sdl, "Bookmark");
        type_of(&own, kept);
        for column in dropped {
            assert!(!has(&own, column), "`{column}` must be dropped: {own:?}");
        }

        // The later ones leave no trace, and `gizmo` after them is kept.
        let expected = sdl_of(vec![order[0].clone(), typedef("gizmo")]);
        assert_same_schema(&sdl, &expected, "Gizmo", kept);
    }
}

#[tokio::test]
async fn rows_of_a_duplicated_typedef_resolve_with_the_first_columns() {
    let by_url = with_columns("bookmark", &["url"]);
    let by_isbn = with_columns("bookmark", &["isbn"]);

    for (order, column, stored) in [
        ([&by_url, &by_isbn], "url", "https://a.example"),
        ([&by_isbn, &by_url], "isbn", "978-1"),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let (actor, pool) = test_actor_and_pool(tmp.path());
        let statements = [
            "CREATE TABLE bookmark (url VARCHAR(50), isbn VARCHAR(50))",
            "INSERT INTO bookmark (url, isbn) VALUES ('https://a.example', '978-1')",
        ];
        seed(&actor, &pool, &statements).await;
        let schemas = order.into_iter().cloned().collect();
        let schema = build_schema(actor, pool, schemas, None).expect("schema should build");

        let request = format!(
            r#"{{
                doogats(type: "bookmark") {{ bookmark {{ {column} }} }}
                bookmarks {{ items {{ {column} }} }}
            }}"#
        );
        assert_eq!(
            run(&schema, &request).await,
            serde_json::json!({
                "doogats": [{ "bookmark": { column: stored } }],
                "bookmarks": { "items": [{ column: stored }] },
            })
        );
    }
}

#[tokio::test]
async fn different_table_names_with_one_type_name_keep_the_first_columns() {
    let kebab = with_columns("book-mark", &["url"]);
    let camel = with_columns("bookMark", &["isbn"]);

    for (mut schemas, kept, dropped) in [
        (vec![kebab.clone(), camel.clone()], "url", "isbn"),
        (vec![camel, kebab], "isbn", "url"),
    ] {
        schemas.push(typedef("gizmo"));
        let sdl = sdl_of(schemas);

        assert_eq!(declarations(&sdl, "BookMark"), 1);
        let own = members(&sdl, "BookMark");
        type_of(&own, kept);
        assert!(!has(&own, dropped), "`{dropped}` must be absent: {own:?}");

        // A typedef after the colliding pair is kept.
        assert_typedef_exposed(&sdl, "Gizmo", "label", "gizmos", "gizmo");
    }
}

#[tokio::test]
async fn typedefs_with_a_reserved_type_name_add_nothing_to_the_schema() {
    let fixed = sdl_of(vec![]);

    for (name, type_name) in RESERVED.into_iter().chain(RESERVED_OTHER_SPELLINGS) {
        assert_eq!(declarations(&fixed, type_name), 1, "`{type_name}`");
        for schema in [typedef(name), singleton(name)] {
            let case = format!("`{name}`, singleton: {}", schema.singleton);
            let sdl = sdl_of(vec![schema]);
            assert_same_schema(&sdl, &fixed, type_name, &case);
        }
    }
}

#[tokio::test]
async fn skipped_typedefs_leave_the_other_typedefs_intact() {
    let expected = sdl_of(vec![typedef("bookmark")]);
    let query = members(&expected, "Query");
    assert_eq!(type_of(&query, "bookmarks"), "BookmarkConnection!");
    type_of(&members(&expected, "Bookmark"), "label");

    // All nine at once, around `bookmark`.
    let mut schemas: Vec<TableSchema> = RESERVED.map(|(name, _)| typedef(name)).to_vec();
    schemas.insert(4, typedef("bookmark"));
    assert_same_schema(&sdl_of(schemas), &expected, "Bookmark", "all reserved");
}

#[tokio::test]
async fn references_to_a_skipped_typedef_keep_their_fields() {
    let own_of = |schemas| members(&sdl_of(schemas), "Bookmark");
    let own = own_of(vec![
        bookmark_referencing("suggestion"),
        typedef("suggestion"),
    ]);

    // A reference without a typed target falls back to `Doogat`.
    type_of(&own, "label");
    assert_eq!(type_of(&own, "target"), "Doogat");
    assert_eq!(type_of(&own, "targets"), "[Doogat!]!");
    assert_eq!(type_of(&own, "target_id"), "String");

    // Same members as when the target typedef is not passed at all.
    assert_eq!(own, own_of(vec![bookmark_referencing("suggestion")]));
}

#[tokio::test]
async fn rows_of_a_skipped_typedef_stay_reachable_through_doogats() {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = test_actor_and_pool(tmp.path());
    let statements = [
        "CREATE TABLE suggestion (label TEXT)",
        "CREATE TABLE suggestions (label TEXT)",
        "INSERT INTO suggestion (title, label) VALUES ('first', 'a')",
        "INSERT INTO suggestion (title, label) VALUES ('second', 'b')",
        "INSERT INTO suggestions (title, label) VALUES ('near miss', 'c')",
    ];
    seed(&actor, &pool, &statements).await;

    let schemas = vec![typedef("suggestion"), typedef("suggestions")];
    let schema = build_schema(actor, pool, schemas, None).expect("schema should build");
    let data = run(&schema, r#"{ doogats(type: "suggestion") { type title } }"#).await;

    let mut rows: Vec<(&str, &str)> = data["doogats"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["type"].as_str().unwrap(),
                row["title"].as_str().unwrap(),
            )
        })
        .collect();
    rows.sort_unstable();
    assert_eq!(rows, [("suggestion", "first"), ("suggestion", "second")]);
}

#[tokio::test]
async fn other_type_names_are_not_skipped() {
    let fixed: Members = members(&sdl_of(vec![]), "Suggestion");
    let mut schemas = [
        "suggestions",
        "typedef",
        "tag_entry",
        "checkboxitem",
        "stale_doogat",
    ]
    .map(typedef)
    .to_vec();
    schemas.push(with_columns("link", &["url"]));
    let sdl = sdl_of(schemas);

    for (type_name, column, list, accessor) in [
        ("Suggestions", "label", "suggestionses", "suggestions"),
        ("Typedef", "label", "typedefs", "typedef"),
        ("Tag_entry", "label", "tag_entries", "tag_entry"),
        ("Checkboxitem", "label", "checkboxitems", "checkboxitem"),
        ("Stale_doogat", "label", "stale_doogats", "stale_doogat"),
        ("Link", "url", "links", "link"),
    ] {
        assert_typedef_exposed(&sdl, type_name, column, list, accessor);
    }
    assert_eq!(members(&sdl, "Suggestion"), fixed);
}
