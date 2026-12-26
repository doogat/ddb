//! `deleteDoogat` returns its broken backlinks as data and its warnings in
//! `extensions.warnings`.

use super::field_name_collisions::{members, type_of};
use super::*;
use crate::events::EventKind;
use crate::test_fixtures::{
    assert_delete_commit, backlink_warning, commit_linked_doogats, commit_poison_doogat, drain,
    git, restricted_doogat, BYSTANDER, DECOY, LINKER_A, LINKER_B, LINKER_C, POISON_PATH, TARGET,
    UNKNOWN,
};
use ddb_core::error::DoogatError;
use serde_json::{json, Value};
use std::path::Path;

/// Actor and pool over a repo that holds the linked doogats.
fn linked_repo(dir: &Path) -> (ActorHandle, ReadPool) {
    let handles = test_actor_and_pool(dir);
    commit_linked_doogats(dir);
    handles
}

/// Run `deleteDoogat(id)` and return the whole response as JSON.
async fn delete(actor: &ActorHandle, pool: &ReadPool, id: &str) -> Value {
    let schema = build_schema(actor.clone(), pool.clone(), vec![], None).expect("schema");
    let query = format!(
        r#"mutation {{ deleteDoogat(id: "{id}") {{ brokenBacklinks {{ sourceId sourcePath }} }} }}"#
    );
    serde_json::to_value(schema.execute(query).await).unwrap()
}

/// Members of a successful delete response, each list sorted by its JSON text.
fn sorted_data_and_warnings(response: &Value) -> (Vec<Value>, Vec<Value>) {
    assert!(response.get("errors").is_none(), "got: {response}");
    let sorted = |list: &Value| {
        let mut items = list
            .as_array()
            .unwrap_or_else(|| panic!("expected a list in: {response}"))
            .clone();
        items.sort_by_key(Value::to_string);
        items
    };
    (
        sorted(&response["data"]["deleteDoogat"]["brokenBacklinks"]),
        sorted(&response["extensions"]["warnings"]),
    )
}

fn backlink(source: &str) -> Value {
    json!({ "sourceId": source, "sourcePath": format!("ddb/{source}.md") })
}

fn owned(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(name, ty)| (name.to_string(), ty.to_string()))
        .collect()
}

#[tokio::test]
async fn sdl_declares_delete_result_with_exact_members() {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = test_actor_and_pool(tmp.path());
    let sdl = build_schema(actor, pool, vec![], None)
        .expect("schema should build")
        .sdl();

    assert_eq!(
        type_of(&members(&sdl, "Mutation"), "deleteDoogat"),
        "DeleteResult!"
    );
    // The argument carries a description, so compare without layout.
    let bare: String = sdl.split("\"\"\"").step_by(2).collect();
    let compact: String = bare.split_whitespace().collect();
    assert!(
        compact.contains("deleteDoogat(id:ID!):DeleteResult!"),
        "deleteDoogat must take exactly one `id: ID!` argument"
    );

    assert_eq!(
        members(&sdl, "DeleteResult"),
        owned(&[("brokenBacklinks", "[BrokenBacklink!]!")])
    );
    let mut backlink_members = members(&sdl, "BrokenBacklink");
    backlink_members.sort();
    assert_eq!(
        backlink_members,
        owned(&[("sourceId", "ID!"), ("sourcePath", "String!")])
    );
}

#[tokio::test]
async fn delete_returns_broken_backlinks_and_warnings_for_every_linker() {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = linked_repo(tmp.path());

    let linkers = [LINKER_A, LINKER_B, LINKER_C];
    let all = delete(&actor, &pool, TARGET).await;
    assert_eq!(
        sorted_data_and_warnings(&all),
        (
            linkers.map(backlink).to_vec(),
            linkers.map(backlink_warning).to_vec()
        )
    );

    let one = delete(&actor, &pool, DECOY).await;
    assert_eq!(
        sorted_data_and_warnings(&one),
        (vec![backlink(BYSTANDER)], vec![backlink_warning(BYSTANDER)])
    );
}

#[tokio::test]
async fn delete_removes_only_the_target_with_one_event_and_one_commit() {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = linked_repo(tmp.path());
    actor.get_doogat(TARGET.into()).await.unwrap();
    let mut rx = actor.event_bus().subscribe();

    let response = delete(&actor, &pool, TARGET).await;

    assert!(response.get("errors").is_none(), "got: {response}");
    assert!(matches!(
        actor.get_doogat(TARGET.into()).await,
        Err(DoogatError::NotFound(_))
    ));
    actor.get_doogat(DECOY.into()).await.unwrap();
    assert_eq!(
        drain(&mut rx),
        vec![(EventKind::Deleted, TARGET.to_string(), None)]
    );
    assert_delete_commit(tmp.path(), TARGET);
}

#[tokio::test]
async fn restricted_delete_reports_references_violation_and_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = test_actor_and_pool(tmp.path());
    let id = restricted_doogat(&actor).await;
    let head = git(tmp.path(), &["rev-parse", "HEAD"]);
    let mut rx = actor.event_bus().subscribe();

    let response = delete(&actor, &pool, &id).await;

    assert_eq!(
        response["errors"][0]["extensions"]["code"], "REFERENCES_VIOLATION",
        "got: {response}"
    );
    assert_eq!(drain(&mut rx), vec![]);
    assert_eq!(git(tmp.path(), &["rev-parse", "HEAD"]), head);
}

#[tokio::test]
async fn clean_delete_returns_empty_list_and_empty_warnings() {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = linked_repo(tmp.path());

    let response = delete(&actor, &pool, BYSTANDER).await;

    assert!(response.get("errors").is_none(), "got: {response}");
    assert_eq!(
        response["data"],
        json!({ "deleteDoogat": { "brokenBacklinks": [] } })
    );
    assert_eq!(
        response["extensions"]["warnings"],
        json!([]),
        "warnings must be present and empty, got: {response}"
    );
}

#[tokio::test]
async fn reindex_warning_reaches_extensions_before_backlink_warning() {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = linked_repo(tmp.path());
    actor.get_doogat(DECOY.into()).await.unwrap();
    commit_poison_doogat(tmp.path());

    let response = delete(&actor, &pool, DECOY).await;

    assert!(response.get("errors").is_none(), "got: {response}");
    let warnings = response["extensions"]["warnings"]
        .as_array()
        .unwrap_or_else(|| panic!("warnings must be a list, got: {response}"));
    assert_eq!(warnings.len(), 2, "got: {warnings:?}");
    assert_eq!(warnings[0]["code"], "REINDEX_SKIPPED_FILES");
    let message = warnings[0]["message"].as_str().expect("message");
    assert!(message.contains(POISON_PATH), "got: {message}");
    assert_eq!(warnings[1], backlink_warning(BYSTANDER));
    assert_eq!(
        response["data"]["deleteDoogat"]["brokenBacklinks"],
        json!([backlink(BYSTANDER)])
    );
}

#[tokio::test]
async fn delete_of_unknown_id_reports_not_found_code() {
    let tmp = tempfile::tempdir().unwrap();
    let (actor, pool) = linked_repo(tmp.path());

    let response = delete(&actor, &pool, UNKNOWN).await;

    assert_eq!(
        response["errors"][0]["extensions"]["code"], "NOT_FOUND",
        "got: {response}"
    );
}
