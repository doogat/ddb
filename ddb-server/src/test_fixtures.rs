//! Git fixtures and helpers shared by the server's test modules.

use crate::actor::ActorHandle;
use crate::events::{DoogatEvent, EventKind};
use ddb_core::hlc::{append_hlc_trailer, extract_hlc};
use ddb_core::sql_engine::SqlResult;
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;
use tokio::sync::broadcast::Receiver;

pub(crate) const TARGET: &str = "20250101000001";
/// Differs from `TARGET` in the last digit only.
pub(crate) const DECOY: &str = "20250101000002";
pub(crate) const LINKER_A: &str = "20250101000011";
pub(crate) const LINKER_B: &str = "20250101000012";
pub(crate) const LINKER_C: &str = "20250101000014";
/// Links to `DECOY`, never to `TARGET`; nothing links to it.
pub(crate) const BYSTANDER: &str = "20250101000013";
pub(crate) const UNKNOWN: &str = "20250101000003";
pub(crate) const POISON_PATH: &str = "ddb/29990101000000.md";

/// Run git in `dir` and return its trimmed stdout.
pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Write and stage `content` byte for byte: Git for Windows sets
/// `core.autocrlf`, which would turn CRLF into LF on `add`.
pub(crate) fn stage(dir: &Path, path: &str, content: &str) {
    std::fs::write(dir.join(path), content).unwrap();
    git(dir, &["-c", "core.autocrlf=false", "add", "--", path]);
}

/// Commit each `(id, content)` as `ddb/<id>.md`, all in one commit.
pub(crate) fn commit_files(dir: &Path, files: &[(&str, &str)]) {
    for (id, content) in files {
        stage(dir, &format!("ddb/{id}.md"), content);
    }
    git(dir, &["commit", "-m", "add doogats"]);
}

/// Commit three linkers to `TARGET` and a bystander that links to `DECOY`.
pub(crate) fn commit_linked_doogats(dir: &Path) {
    for (id, body) in [
        (TARGET, "body".to_string()),
        (DECOY, "body".to_string()),
        (LINKER_A, format!("See [[{TARGET}]].")),
        (LINKER_B, format!("See [[{TARGET}]].")),
        (LINKER_C, format!("See [[{TARGET}]].")),
        (BYSTANDER, format!("See [[{DECOY}]].")),
    ] {
        let content = format!("---\nid: {id}\ntitle: t{id}\n---\n{body}\n");
        stage(dir, &format!("ddb/{id}.md"), &content);
    }
    git(dir, &["commit", "-m", "add linked doogats"]);
}

pub(crate) fn commit_poison_doogat(dir: &Path) {
    stage(dir, POISON_PATH, "---\n: invalid yaml [\n---\nbody\n");
    git(dir, &["commit", "-m", "add poison doogat"]);
}

/// The last commit is the delete of `id`: exact subject, HLC trailer, no more.
pub(crate) fn assert_delete_commit(dir: &Path, id: &str) {
    let message = git(dir, &["log", "-1", "--format=%B"]);
    let hlc = extract_hlc(&message).unwrap_or_else(|| panic!("no HLC trailer in: {message}"));
    assert_eq!(
        message,
        append_hlc_trailer(&format!("delete doogat {id}"), &hlc)
    );
}

/// A doogat that a `NOT NULL REFERENCES` row blocks from deletion.
pub(crate) async fn restricted_doogat(actor: &ActorHandle) -> String {
    for sql in [
        "CREATE TABLE parent (name VARCHAR(255) NOT NULL)",
        "CREATE TABLE blocker (parent_id VARCHAR(255) NOT NULL REFERENCES parent(id))",
        "INSERT INTO parent (name) VALUES ('kept')",
    ] {
        actor.execute_sql(sql.into()).await.unwrap();
    }
    let selected = actor.execute_sql("SELECT id FROM parent".into()).await;
    let Ok(SqlResult::Rows { rows, .. }) = selected else {
        panic!("the parent row must be selectable");
    };
    let id = rows[0][0].clone();
    let insert = format!("INSERT INTO blocker (parent_id) VALUES ('{id}')");
    actor.execute_sql(insert).await.unwrap();
    id
}

/// `(kind, doogat_id, doogat_type)` of every event received so far.
pub(crate) fn drain(rx: &mut Receiver<DoogatEvent>) -> Vec<(EventKind, String, Option<String>)> {
    std::iter::from_fn(|| rx.try_recv().ok())
        .map(|e| (e.kind, e.doogat_id, e.doogat_type))
        .collect()
}

pub(crate) fn backlink_warning(source: &str) -> Value {
    json!({
        "code": "BROKEN_BACKLINK",
        "message": format!("{source} (ddb/{source}.md) still references the deleted doogat"),
    })
}
