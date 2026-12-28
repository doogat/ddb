//! A title that YAML only reads back when quoted survives a SQL write and a
//! sync that has to merge the frontmatter.

use std::path::Path;

use crate::common::{DdbTestRepo, TwoNodeSetup};
use predicates::prelude::*;

#[test]
fn integration_title_that_needs_quotes_survives_edit_and_sync() {
    let repo = DdbTestRepo::init();
    repo.ddb()
        .args(["query", "CREATE TABLE memo (note TEXT)"])
        .assert()
        .success();
    repo.ddb()
        .args([
            "query",
            "INSERT INTO memo (title, note) VALUES ('plain', 'x')",
        ])
        .assert()
        .success();

    repo.ddb()
        .args([
            "query",
            r#"UPDATE memo SET title = '"quoted" start' WHERE note = 'x'"#,
        ])
        .assert()
        .success();
    repo.ddb().arg("reindex").assert().success();

    repo.ddb()
        .args(["query", "SELECT title FROM memo"])
        .assert()
        .success()
        .stdout(predicate::str::contains(r#""quoted" start"#));
}

const ID: &str = "20260101000000";

/// Write the document by hand and commit it with plain git, so the edit does
/// not depend on the writer under test.
fn commit_doc(node: &Path, status: &str, alpha: &str, beta: &str) {
    let dir = node.join("ddb");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{ID}.md")),
        format!(
            "---\nid: {ID}\ntitle: \"- minus\"\nstatus: {status}\nalpha: {alpha}\nbeta: {beta}\n---\n\nbody\n"
        ),
    )
    .unwrap();
    for args in [&["add", "ddb"][..], &["commit", "-m", status][..]] {
        let exit = std::process::Command::new("git")
            .current_dir(node)
            .args(args)
            .status()
            .unwrap();
        assert!(exit.success(), "git {args:?} failed");
    }
}

#[test]
fn integration_title_that_needs_quotes_survives_edit_and_sync_between_nodes() {
    let setup = TwoNodeSetup::new();
    commit_doc(setup.node1.path(), "open", "old", "old");
    let pushed = std::process::Command::new("git")
        .current_dir(setup.node1.path())
        .args(["push", "-u", "origin", "master"])
        .status()
        .unwrap();
    assert!(pushed.success(), "git push failed");
    let node2 = setup.clone_node2();
    DdbTestRepo::ddb_at(&node2).arg("sync").assert().success();

    // Both nodes change `status`; each also changes a field of its own.
    commit_doc(setup.node1.path(), "done", "new", "old");
    commit_doc(&node2, "blocked", "old", "new");
    setup.node1.ddb().arg("sync").assert().success();
    DdbTestRepo::ddb_at(&node2).arg("sync").assert().success();

    DdbTestRepo::ddb_at(&node2)
        .args(["read", ID])
        .assert()
        .success()
        .stdout(predicate::str::contains("- minus"))
        .stdout(predicate::str::contains("alpha: new"))
        .stdout(predicate::str::contains("beta: new"));
}
