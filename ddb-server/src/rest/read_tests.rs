//! `GET /doogats/{id}` returns the doogat in the `data` / `warnings` envelope.

use super::*;
use crate::events::EventBus;
use crate::test_fixtures::{commit_files, DECOY, TARGET, UNKNOWN};
use axum::body::Body;
use axum::http::Request;
use ddb_core::service::DoogatService;
use serde_json::{json, Value};
use std::path::Path as FsPath;
use tower::ServiceExt;

/// Actor and pool over a repo that holds `TARGET` and `DECOY`, both indexed.
async fn repo_with_two_doogats(dir: &FsPath) -> (ActorHandle, ReadPool) {
    DoogatService::init(dir).expect("init repo");
    let actor = ActorHandle::spawn(
        dir.to_path_buf(),
        EventBus::new(),
        ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
    )
    .expect("spawn actor");
    let pool = ReadPool::new(dir.to_path_buf(), 1).expect("read pool");
    let target = format!(
        "---\nid: {TARGET}\ntitle: Soup\ntype: recipe\ntags: [dinner, hot]\nservings: 4\n---\nBoil.\n\nServe.\n\n---\n- origin:: [[{DECOY}]]\n"
    );
    let decoy = format!("---\nid: {DECOY}\ntitle: Caf\u{e9}\ntype: place\n---\nOpen late.\n");
    commit_files(dir, &[(TARGET, &target), (DECOY, &decoy)]);
    // The read pool serves the index, which the actor refreshes.
    actor.get_doogat(TARGET.into()).await.unwrap();
    (actor, pool)
}

async fn get(repo: &(ActorHandle, ReadPool), id: &str) -> (StatusCode, Value) {
    let app = router()
        .layer(Extension(repo.0.clone()))
        .layer(Extension(repo.1.clone()));
    let request = Request::builder()
        .uri(format!("/doogats/{id}"))
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(request).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let json = serde_json::from_slice(&bytes)
        .unwrap_or_else(|e| panic!("GET {id}: {status}, body is not JSON ({e}): {bytes:?}"));
    (status, json)
}

#[tokio::test]
async fn read_returns_the_requested_doogat_with_empty_warnings() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = repo_with_two_doogats(tmp.path()).await;

    let soup = json!({
        "id": TARGET,
        "title": "Soup",
        "type": "recipe",
        "tags": ["dinner", "hot"],
        "body": "Boil.\n\nServe.\n",
        "frontmatter": { "servings": 4.0 },
        "references": { "origin": [DECOY] },
        "reference_section": format!("- origin:: [[{DECOY}]]"),
    });
    // Empty `frontmatter` and `references` maps are left out of the body.
    let cafe = json!({
        "id": DECOY,
        "title": "Caf\u{e9}",
        "type": "place",
        "tags": [],
        "body": "Open late.",
        "reference_section": "",
    });
    for (id, data) in [(TARGET, soup), (DECOY, cafe)] {
        let (status, body) = get(&repo, id).await;

        assert_eq!(status, StatusCode::OK, "got: {body}");
        assert_eq!(body, json!({ "data": data, "warnings": [] }));
    }
}

#[tokio::test]
async fn read_of_unknown_id_returns_404_not_found() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = repo_with_two_doogats(tmp.path()).await;

    let (status, body) = get(&repo, UNKNOWN).await;

    assert_eq!(status, StatusCode::NOT_FOUND, "got: {body}");
    assert_eq!(body["error"], "NOT_FOUND", "got: {body}");
}
