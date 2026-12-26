//! `doogat(id)` and the fields that read one more doogat: a singular REFERENCES
//! field and the typed view on `Doogat`.

use super::field_name_collisions::run;
use super::*;
use crate::test_fixtures::commit_files;
use serde_json::json;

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
        "---\nid: {id}\ntitle: {title}\ntype: book\nlabel: {label}\n---\n{title} body\n\n---\n- place:: [[{place}]]\n"
    )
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

    for (id, title, doogat_type, body) in [
        (TOP_SHELF, "Top", "shelf", "Top body"),
        (CAKE_BOOK, "Cake", "book", "Cake body\n"),
    ] {
        let request = format!(r#"{{ doogat(id: "{id}") {{ id title type body }} }}"#);
        let response = serde_json::to_value(schema.execute(request).await).unwrap();

        assert!(response.get("errors").is_none(), "got: {response}");
        assert_eq!(
            response["data"]["doogat"],
            json!({ "id": id, "title": title, "type": doogat_type, "body": body })
        );
        assert_eq!(
            response["extensions"]["warnings"],
            json!([]),
            "warnings must be present and empty, got: {response}"
        );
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
            run(&schema, &request).await,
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
            run(&schema, &request).await,
            json!({ "doogat": { "shelf": shelf, "book": book } })
        );
    }
}
