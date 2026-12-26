//! `deleteDoogat` returns its broken backlinks as data and its warnings in
//! `extensions.warnings`.

use super::field_name_collisions::{members, type_of};
use super::*;
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

const TARGET: &str = "20250101000001";
/// Differs from `TARGET` in the last digit only.
const DECOY: &str = "20250101000002";
const LINKER_A: &str = "20250101000011";
const LINKER_B: &str = "20250101000012";
/// Links to `DECOY`, never to `TARGET`; nothing links to it.
const BYSTANDER: &str = "20250101000013";
const UNKNOWN: &str = "20250101000003";
const POISON_PATH: &str = "ddb/29990101000000.md";

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .expect("git failed to run");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn stage(dir: &Path, path: &str, content: &str) {
    std::fs::write(dir.join(path), content).unwrap();
    git(dir, &["add", "--", path]);
}

/// Commit two linkers to `TARGET` and a bystander that links to `DECOY`.
fn commit_linked_doogats(dir: &Path) {
    for (id, body) in [
        (TARGET, "body".to_string()),
        (DECOY, "body".to_string()),
        (LINKER_A, format!("See [[{TARGET}]].")),
        (LINKER_B, format!("See [[{TARGET}]].")),
        (BYSTANDER, format!("See [[{DECOY}]].")),
    ] {
        let content = format!("---\nid: {id}\ntitle: t{id}\n---\n{body}\n");
        stage(dir, &format!("ddb/{id}.md"), &content);
    }
    git(dir, &["commit", "-m", "add linked doogats"]);
}

fn commit_poison_doogat(dir: &Path) {
    stage(dir, POISON_PATH, "---\n: invalid yaml [\n---\nbody\n");
    git(dir, &["commit", "-m", "add poison doogat"]);
}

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

fn backlink_warning(source: &str) -> Value {
    json!({
        "code": "BROKEN_BACKLINK",
        "message": format!("{source} (ddb/{source}.md) still references the deleted doogat"),
    })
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

    let two = delete(&actor, &pool, TARGET).await;
    assert_eq!(
        sorted_data_and_warnings(&two),
        (
            vec![backlink(LINKER_A), backlink(LINKER_B)],
            vec![backlink_warning(LINKER_A), backlink_warning(LINKER_B)]
        )
    );

    let one = delete(&actor, &pool, DECOY).await;
    assert_eq!(
        sorted_data_and_warnings(&one),
        (vec![backlink(BYSTANDER)], vec![backlink_warning(BYSTANDER)])
    );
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
