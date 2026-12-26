//! `DELETE /doogats/{id}` returns 200 with the broken backlinks and warnings.

use super::*;
use axum::body::Body;
use axum::http::Request;
use ddb_core::service::DoogatService;
use serde_json::{json, Value};
use std::path::Path as FsPath;
use std::process::Command;
use tower::ServiceExt;

const TARGET: &str = "20250101000001";
/// Differs from `TARGET` in the last digit only.
const DECOY: &str = "20250101000002";
const LINKER_A: &str = "20250101000011";
const LINKER_B: &str = "20250101000012";
/// Links to `DECOY`, never to `TARGET`; nothing links to it.
const BYSTANDER: &str = "20250101000013";
const UNKNOWN: &str = "20250101000003";
const POISON_PATH: &str = "ddb/29990101000000.md";

fn git(dir: &FsPath, args: &[&str]) {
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

fn stage(dir: &FsPath, path: &str, content: &str) {
    std::fs::write(dir.join(path), content).unwrap();
    git(dir, &["add", "--", path]);
}

/// Commit two linkers to `TARGET` and a bystander that links to `DECOY`.
fn commit_linked_doogats(dir: &FsPath) {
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

fn commit_poison_doogat(dir: &FsPath) {
    stage(dir, POISON_PATH, "---\n: invalid yaml [\n---\nbody\n");
    git(dir, &["commit", "-m", "add poison doogat"]);
}

/// Actor and pool over a repo that holds the linked doogats.
fn linked_repo(dir: &FsPath) -> (ActorHandle, ReadPool) {
    DoogatService::init(dir).expect("init repo");
    let actor = ActorHandle::spawn(
        dir.to_path_buf(),
        crate::events::EventBus::new(),
        ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
    )
    .expect("spawn actor");
    let pool = ReadPool::new(dir.to_path_buf(), 1).expect("read pool");
    commit_linked_doogats(dir);
    (actor, pool)
}

async fn send(repo: &(ActorHandle, ReadPool), method: &str, id: &str) -> (StatusCode, Value) {
    let app = router()
        .layer(Extension(repo.0.clone()))
        .layer(Extension(repo.1.clone()));
    let request = Request::builder()
        .method(method)
        .uri(format!("/doogats/{id}"))
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(request).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let json = serde_json::from_slice(&bytes)
        .unwrap_or_else(|e| panic!("{method} {id}: {status}, body is not JSON ({e}): {bytes:?}"));
    (status, json)
}

fn backlink(source: &str) -> Value {
    json!({ "source_id": source, "source_path": format!("ddb/{source}.md") })
}

fn backlink_warning(source: &str) -> Value {
    json!({
        "code": "BROKEN_BACKLINK",
        "message": format!("{source} (ddb/{source}.md) still references the deleted doogat"),
    })
}

/// Sort the list at `pointer`: the order of several backlinks is not specified.
fn sort_list(body: &mut Value, pointer: &str) {
    if let Some(list) = body.pointer_mut(pointer).and_then(Value::as_array_mut) {
        list.sort_by_key(Value::to_string);
    }
}

#[tokio::test]
async fn delete_returns_exact_body_with_every_broken_backlink() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = linked_repo(tmp.path());

    let (status, mut body) = send(&repo, "DELETE", TARGET).await;
    sort_list(&mut body, "/data/broken_backlinks");
    sort_list(&mut body, "/warnings");
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert_eq!(
        body,
        json!({
            "data": { "broken_backlinks": [backlink(LINKER_A), backlink(LINKER_B)] },
            "warnings": [backlink_warning(LINKER_A), backlink_warning(LINKER_B)],
        })
    );

    let (status, body) = send(&repo, "DELETE", DECOY).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert_eq!(
        body,
        json!({
            "data": { "broken_backlinks": [backlink(BYSTANDER)] },
            "warnings": [backlink_warning(BYSTANDER)],
        })
    );
}

#[tokio::test]
async fn clean_delete_returns_empty_lists() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = linked_repo(tmp.path());

    let (status, body) = send(&repo, "DELETE", BYSTANDER).await;

    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert_eq!(
        body,
        json!({ "data": { "broken_backlinks": [] }, "warnings": [] })
    );
}

#[tokio::test]
async fn delete_reports_skipped_malformed_file_before_broken_backlink() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = linked_repo(tmp.path());
    repo.0.get_doogat(DECOY.into()).await.unwrap();
    commit_poison_doogat(tmp.path());

    let (status, body) = send(&repo, "DELETE", DECOY).await;

    assert_eq!(status, StatusCode::OK, "got: {body}");
    // Only the path in the message is specified, so take the message as sent.
    let skipped = body["warnings"][0]["message"].as_str().unwrap_or_default();
    assert!(skipped.contains(POISON_PATH), "got: {body}");
    assert_eq!(
        body,
        json!({
            "data": { "broken_backlinks": [backlink(BYSTANDER)] },
            "warnings": [
                { "code": "REINDEX_SKIPPED_FILES", "message": skipped },
                backlink_warning(BYSTANDER),
            ],
        })
    );
}

#[tokio::test]
async fn delete_of_unknown_id_returns_404_not_found() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = linked_repo(tmp.path());

    let (status, body) = send(&repo, "DELETE", UNKNOWN).await;

    assert_eq!(status, StatusCode::NOT_FOUND, "got: {body}");
    assert_eq!(body["error"], "NOT_FOUND", "got: {body}");
}

#[tokio::test]
async fn deleted_doogat_is_gone_and_its_neighbour_stays() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = linked_repo(tmp.path());
    // The read pool serves the index, which the actor refreshes.
    repo.0.get_doogat(TARGET.into()).await.unwrap();
    let (before, body) = send(&repo, "GET", TARGET).await;
    assert_eq!(before, StatusCode::OK, "got: {body}");

    let (status, body) = send(&repo, "DELETE", TARGET).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");

    let (after, body) = send(&repo, "GET", TARGET).await;
    assert_eq!(after, StatusCode::NOT_FOUND, "got: {body}");
    assert_eq!(body["error"], "NOT_FOUND", "got: {body}");
    let (neighbour, body) = send(&repo, "GET", DECOY).await;
    assert_eq!(neighbour, StatusCode::OK, "got: {body}");
    assert_eq!(body["data"]["id"], DECOY);
}
