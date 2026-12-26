//! `DELETE /doogats/{id}` returns 200 with the broken backlinks and warnings.

use super::*;
use crate::events::{EventBus, EventKind};
use crate::test_fixtures::{
    assert_delete_commit, backlink_warning, commit_linked_doogats, commit_poison_doogat, drain,
    git, restricted_doogat, BYSTANDER, DECOY, LINKER_A, LINKER_B, LINKER_C, POISON_PATH, TARGET,
    UNKNOWN,
};
use axum::body::Body;
use axum::http::Request;
use ddb_core::service::DoogatService;
use serde_json::{json, Value};
use std::path::Path as FsPath;
use tower::ServiceExt;

/// Actor and pool over a repo that holds the linked doogats.
fn linked_repo(dir: &FsPath) -> (ActorHandle, ReadPool) {
    let repo = empty_repo(dir);
    commit_linked_doogats(dir);
    repo
}

fn empty_repo(dir: &FsPath) -> (ActorHandle, ReadPool) {
    DoogatService::init(dir).expect("init repo");
    let actor = ActorHandle::spawn(
        dir.to_path_buf(),
        EventBus::new(),
        ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
    )
    .expect("spawn actor");
    let pool = ReadPool::new(dir.to_path_buf(), 1).expect("read pool");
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
    let linkers = [LINKER_A, LINKER_B, LINKER_C];
    assert_eq!(
        body,
        json!({
            "data": { "broken_backlinks": linkers.map(backlink) },
            "warnings": linkers.map(backlink_warning),
        })
    );
    assert_delete_commit(tmp.path(), TARGET);

    let (status, body) = send(&repo, "DELETE", DECOY).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert_eq!(
        body,
        json!({
            "data": { "broken_backlinks": [backlink(BYSTANDER)] },
            "warnings": [backlink_warning(BYSTANDER)],
        })
    );
    assert_delete_commit(tmp.path(), DECOY);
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
async fn restricted_delete_returns_409_and_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = empty_repo(tmp.path());
    let id = restricted_doogat(&repo.0).await;
    let head = git(tmp.path(), &["rev-parse", "HEAD"]);
    let mut rx = repo.0.event_bus().subscribe();

    let (status, body) = send(&repo, "DELETE", &id).await;

    assert_eq!(status, StatusCode::CONFLICT, "got: {body}");
    assert_eq!(body["error"], "REFERENCES_VIOLATION", "got: {body}");
    assert_eq!(drain(&mut rx), vec![]);
    assert_eq!(git(tmp.path(), &["rev-parse", "HEAD"]), head);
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
    let mut rx = repo.0.event_bus().subscribe();

    let (status, body) = send(&repo, "DELETE", TARGET).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");

    assert_eq!(
        drain(&mut rx),
        vec![(EventKind::Deleted, TARGET.to_string(), None)]
    );

    let (after, body) = send(&repo, "GET", TARGET).await;
    assert_eq!(after, StatusCode::NOT_FOUND, "got: {body}");
    assert_eq!(body["error"], "NOT_FOUND", "got: {body}");
    let (neighbour, body) = send(&repo, "GET", DECOY).await;
    assert_eq!(neighbour, StatusCode::OK, "got: {body}");
    assert_eq!(body["data"]["id"], DECOY);
}
