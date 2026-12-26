//! `doogat(id)` and the fields that read one more doogat: a singular REFERENCES
//! field and the typed view on `Doogat`.

use super::*;
use crate::test_fixtures::commit_files;
use serde_json::{json, Value};

const TOP_SHELF: &str = "20250101000021";
const LOW_SHELF: &str = "20250101000022";
/// Differs from the shelf ids in the last digit only; no such doogat exists.
const MISSING_SHELF: &str = "20250101000023";
const SOUP_BOOK: &str = "20250101000031";
const CAKE_BOOK: &str = "20250101000032";
const LOST_BOOK: &str = "20250101000033";

fn shelf(id: &str, title: &str, label: &str) -> String {
    format!("---\nid: {id}\ntitle: {title}\ntype: shelf\nlabel: {label}\n---\n{title} body\n")
}

fn book(id: &str, title: &str, label: &str, place: &str) -> String {
    format!(
        "---\nid: {id}\ntitle: {title}\ndate: 2025-01-02\ntype: book\ntags: [{label}, print]\nlabel: {label}\n---\n{title} body, see [[{place}|shelf]]\n\n---\n- place:: [[{place}]]\n"
    )
}

/// A wikilink to `LOW_SHELF`.
fn link(zone: &str, display: Option<&str>) -> Value {
    json!({
        "target": LOW_SHELF,
        "display": display,
        "zone": zone,
        "kind": "wikilink",
        "section": null,
    })
}

/// Data of a request that must succeed without a warning.
async fn clean(schema: &async_graphql::dynamic::Schema, request: String) -> Value {
    let response = serde_json::to_value(schema.execute(&request).await).unwrap();
    assert!(response.get("errors").is_none(), "{request}: {response}");
    assert_eq!(
        response["extensions"]["warnings"],
        json!([]),
        "{request}: warnings must be present and empty, got: {response}"
    );
    response["data"].clone()
}

/// GraphQL schema over two shelves and three books; the last book has a
/// dangling `place`.
async fn library(dir: &std::path::Path) -> async_graphql::dynamic::Schema {
    let (actor, pool) = test_actor_and_pool(dir);
    commit_files(
        dir,
        &[
            (TOP_SHELF, &shelf(TOP_SHELF, "Top", "high")),
            (LOW_SHELF, &shelf(LOW_SHELF, "Low", "floor")),
            (SOUP_BOOK, &book(SOUP_BOOK, "Soup", "hot", TOP_SHELF)),
            (CAKE_BOOK, &book(CAKE_BOOK, "Cake", "sweet", LOW_SHELF)),
            (LOST_BOOK, &book(LOST_BOOK, "Lost", "gone", MISSING_SHELF)),
        ],
    );
    // The read pool serves the index, which the actor refreshes.
    actor.get_doogat(TOP_SHELF.into()).await.unwrap();

    let place = ColumnDef {
        references: Some("shelf".into()),
        zone: Some(Zone::Reference),
        ..simple_column("place")
    };
    let schemas = vec![
        make_table_schema("shelf", vec![simple_column("label")]),
        make_table_schema("book", vec![simple_column("label"), place]),
    ];
    build_schema(actor, pool, schemas, None).expect("schema should build")
}

#[tokio::test]
async fn read_returns_the_requested_doogat_with_empty_warnings() {
    let tmp = tempfile::tempdir().unwrap();
    let schema = library(tmp.path()).await;

    let shelf = json!({
        "id": TOP_SHELF,
        "title": "Top",
        "date": "",
        "type": "shelf",
        "tags": [],
        "body": "Top body",
        "path": format!("ddb/{TOP_SHELF}.md"),
        "fields": [],
        "links": [],
    });
    let book = json!({
        "id": CAKE_BOOK,
        "title": "Cake",
        "date": "2025-01-02",
        "type": "book",
        "tags": ["sweet", "print"],
        "body": format!("Cake body, see [[{LOW_SHELF}|shelf]]\n"),
        "path": format!("ddb/{CAKE_BOOK}.md"),
        "fields": [{ "key": "place", "value": LOW_SHELF, "zone": "reference" }],
        "links": [link("body", Some("shelf")), link("reference", None)],
    });
    for (id, expected) in [(TOP_SHELF, shelf), (CAKE_BOOK, book)] {
        let request = format!(
            r#"{{ doogat(id: "{id}") {{
                id title date type tags body path updated_at
                fields {{ key value zone }}
                links {{ target display zone kind section }}
            }} }}"#
        );
        let mut data = clean(&schema, request).await;

        // The time comes from the index, so only its presence is fixed.
        let updated_at = data["doogat"].as_object_mut().unwrap().remove("updated_at");
        let updated_at = updated_at.unwrap();
        assert!(updated_at.as_str().is_some_and(|t| !t.is_empty()), "{id}");
        assert_eq!(data["doogat"], expected);
    }
}

#[tokio::test]
async fn read_of_unknown_id_reports_not_found_code() {
    let tmp = tempfile::tempdir().unwrap();
    let schema = library(tmp.path()).await;

    let request = format!(r#"{{ doogat(id: "{MISSING_SHELF}") {{ id }} }}"#);
    let response = serde_json::to_value(schema.execute(request).await).unwrap();

    assert_eq!(
        response["errors"][0]["extensions"]["code"], "NOT_FOUND",
        "got: {response}"
    );
}

#[tokio::test]
async fn read_resolves_a_reference_to_its_target_and_a_dangling_one_to_null() {
    let tmp = tempfile::tempdir().unwrap();
    let schema = library(tmp.path()).await;

    for (id, place_id, place) in [
        (
            SOUP_BOOK,
            TOP_SHELF,
            json!({ "id": TOP_SHELF, "title": "Top", "label": "high" }),
        ),
        (
            CAKE_BOOK,
            LOW_SHELF,
            json!({ "id": LOW_SHELF, "title": "Low", "label": "floor" }),
        ),
        (LOST_BOOK, MISSING_SHELF, json!(null)),
    ] {
        let request = format!(
            r#"{{ doogat(id: "{id}") {{ book {{ place_id place {{ id title label }} }} }} }}"#
        );
        assert_eq!(
            clean(&schema, request).await,
            json!({ "doogat": { "book": { "place_id": place_id, "place": place } } })
        );
    }
}

#[tokio::test]
async fn read_gives_the_typed_view_of_the_own_type_only() {
    let tmp = tempfile::tempdir().unwrap();
    let schema = library(tmp.path()).await;

    for (id, shelf, book) in [
        (
            TOP_SHELF,
            json!({ "id": TOP_SHELF, "label": "high" }),
            json!(null),
        ),
        (
            LOW_SHELF,
            json!({ "id": LOW_SHELF, "label": "floor" }),
            json!(null),
        ),
        (
            CAKE_BOOK,
            json!(null),
            json!({ "id": CAKE_BOOK, "label": "sweet" }),
        ),
    ] {
        let request =
            format!(r#"{{ doogat(id: "{id}") {{ shelf {{ id label }} book {{ id label }} }} }}"#);
        assert_eq!(
            clean(&schema, request).await,
            json!({ "doogat": { "shelf": shelf, "book": book } })
        );
    }
}
