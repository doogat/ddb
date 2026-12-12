use crate::common::{DdbTestRepo, MultiNodeSetup, ServerGuard, TwoNodeSetup};
use predicates::prelude::*;

/// Helper: directly commit a doogat file to a node's repo (bypasses `ddb create`
/// so we can force a specific ID).
fn commit_doogat(node: &std::path::Path, id: &str, title: &str, body: &str) {
    let content = format!("---\nid: {id}\ntitle: {title}\ndate: 2026-01-01\n---\n{body}\n");
    let path = format!("ddb/{id}.md");
    // Use git directly to commit the file
    let full_path = node.join(&path);
    std::fs::create_dir_all(full_path.parent().unwrap()).unwrap();
    std::fs::write(&full_path, &content).unwrap();
    std::process::Command::new("git")
        .current_dir(node)
        .args(["add", &path])
        .output()
        .unwrap();
    std::process::Command::new("git")
        .current_dir(node)
        .args(["commit", "-m", &format!("add doogat {id}")])
        .output()
        .unwrap();
}

/// List all doogat files (excluding _typedef) in a node's ddb directory.
fn list_doogats(node: &std::path::Path) -> Vec<String> {
    let zk_dir = node.join("ddb");
    let mut files: Vec<String> = std::fs::read_dir(&zk_dir)
        .unwrap()
        .filter_map(|e| {
            let e = e.unwrap();
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".md") && !name.starts_with('_') {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    files.sort();
    files
}

/// Read a doogat file directly from disk.
fn read_doogat_raw(node: &std::path::Path, filename: &str) -> String {
    let path = node.join("ddb").join(filename);
    std::fs::read_to_string(path).unwrap()
}

// ── Test: add-add collision — both doogats survive ──────────────────

#[test]
fn add_add_collision_both_doogats_survive() {
    let setup = MultiNodeSetup::new(2);

    let colliding_id = "20260101120000";

    // Node 0 creates a doogat with the colliding ID via direct file commit
    commit_doogat(
        &setup.nodes[0],
        colliding_id,
        "From Node 0",
        "Body from node zero",
    );
    MultiNodeSetup::push(&setup.nodes[0]);

    // Node 1 creates a doogat with the SAME ID (before syncing)
    commit_doogat(
        &setup.nodes[1],
        colliding_id,
        "From Node 1",
        "Body from node one",
    );

    // Node 1 syncs — this should detect the add-add collision
    DdbTestRepo::ddb_at(&setup.nodes[1])
        .arg("sync")
        .assert()
        .success()
        .stdout(predicate::str::contains("collisions reassigned: 1"));

    // After sync, node 1 should have TWO doogat files
    let files = list_doogats(&setup.nodes[1]);
    assert_eq!(
        files.len(),
        2,
        "expected 2 doogats after collision resolution, got: {files:?}"
    );

    // One file should still be at the original ID
    assert!(
        files.contains(&format!("{colliding_id}.md")),
        "winner should keep original path: {files:?}"
    );

    // The other file should have a different ID
    let other_file = files
        .iter()
        .find(|f| *f != &format!("{colliding_id}.md"))
        .expect("should have a second doogat file");
    let new_id = other_file.trim_end_matches(".md");
    assert_ne!(new_id, colliding_id, "loser should have a new ID");

    // Both doogats should preserve their original content
    let winner_content = read_doogat_raw(&setup.nodes[1], &format!("{colliding_id}.md"));
    let loser_content = read_doogat_raw(&setup.nodes[1], other_file);

    // One should contain "node zero" content, the other "node one"
    let has_zero = winner_content.contains("Body from node zero")
        || loser_content.contains("Body from node zero");
    let has_one = winner_content.contains("Body from node one")
        || loser_content.contains("Body from node one");

    assert!(has_zero, "node zero's content should survive");
    assert!(has_one, "node one's content should survive");

    // Both should have distinct IDs in their frontmatter
    let winner_has_id = winner_content.contains(&format!("id: {colliding_id}"));
    let loser_has_new_id = loser_content.contains(&format!("id: {new_id}"));
    assert!(
        winner_has_id,
        "winner frontmatter should have original ID: {winner_content}"
    );
    assert!(
        loser_has_new_id,
        "loser frontmatter should have new ID {new_id}: {loser_content}"
    );

    // Push collision resolution back, sync node 0, verify convergence
    MultiNodeSetup::push(&setup.nodes[1]);
    MultiNodeSetup::sync(&setup.nodes[0]);

    let files_0 = list_doogats(&setup.nodes[0]);
    assert_eq!(
        files_0, files,
        "both nodes should converge to same doogat set"
    );
}

// ── Test: add-add collision — wikilink rewritten ────────────────────

#[test]
fn add_add_collision_link_rewritten() {
    let setup = MultiNodeSetup::new(2);

    let colliding_id = "20260101120000";

    // Node 0 creates the colliding doogat AND a third doogat that links to it
    commit_doogat(
        &setup.nodes[0],
        colliding_id,
        "Target Note",
        "Target body from node zero",
    );

    // Create a linking doogat on node 0 (using a different ID)
    let linker_id = "20260101120100";
    let linker_content = format!(
        "---\nid: {linker_id}\ntitle: Linker Note\ndate: 2026-01-01\n---\nSee [[{colliding_id}]] for details.\n"
    );
    let linker_path = format!("ddb/{linker_id}.md");
    let full_linker = setup.nodes[0].join(&linker_path);
    std::fs::write(&full_linker, &linker_content).unwrap();
    std::process::Command::new("git")
        .current_dir(&setup.nodes[0])
        .args(["add", &linker_path])
        .output()
        .unwrap();
    std::process::Command::new("git")
        .current_dir(&setup.nodes[0])
        .args(["commit", "-m", "add linker doogat"])
        .output()
        .unwrap();

    MultiNodeSetup::push(&setup.nodes[0]);

    // Node 1 creates a doogat with the SAME colliding ID (before syncing)
    commit_doogat(
        &setup.nodes[1],
        colliding_id,
        "Collider Note",
        "Collider body from node one",
    );

    // Node 1 syncs — collision detected, loser reassigned, links rewritten
    DdbTestRepo::ddb_at(&setup.nodes[1])
        .arg("sync")
        .assert()
        .success()
        .stdout(predicate::str::contains("collisions reassigned: 1"));

    // Find the loser's new ID
    let files = list_doogats(&setup.nodes[1]);
    assert_eq!(files.len(), 3, "should have 3 doogats: {files:?}");

    let new_id_file = files
        .iter()
        .find(|f| *f != &format!("{colliding_id}.md") && *f != &format!("{linker_id}.md"))
        .expect("should have a reassigned doogat file");
    let _new_id = new_id_file.trim_end_matches(".md");

    // The linker doogat's wikilink should now point to the new ID
    // (if the loser was "ours"/local, i.e., from node 1, then the linker came
    // from node 0 alongside the winner — the link rewrite only applies when
    // the loser's old ID appeared in other files)
    //
    // Since "theirs" (remote / node 0) wins on tie, the local doogat (node 1)
    // is the loser. The linker from node 0 references the winner's ID, so the
    // linker should remain unchanged — it still references the winning ID.
    //
    // Let's verify the linker still contains a valid link:
    let linker_on_1 = read_doogat_raw(&setup.nodes[1], &format!("{linker_id}.md"));

    // The linker should reference either the original colliding_id (winner) or
    // the new_id (if node 0's doogat was the loser). Since theirs wins on HLC
    // tie, node 0's doogat (theirs/remote) keeps the original ID.
    assert!(
        linker_on_1.contains(&format!("[[{colliding_id}]]")),
        "linker should still reference the winner's ID: {linker_on_1}"
    );

    // Now test the case where the linker references the loser:
    // Create a setup where local doogat links to the colliding ID, and it's the
    // loser — the link should be rewritten.
    let setup2 = MultiNodeSetup::new(2);

    // Node 0 creates a doogat with the colliding ID
    commit_doogat(&setup2.nodes[0], colliding_id, "Remote Note", "Remote body");
    MultiNodeSetup::push(&setup2.nodes[0]);

    // Node 1 creates the same-ID doogat AND a linker to it
    commit_doogat(&setup2.nodes[1], colliding_id, "Local Note", "Local body");
    let local_linker_id = "20260101120200";
    let local_linker_content = format!(
        "---\nid: {local_linker_id}\ntitle: Local Linker\ndate: 2026-01-01\n---\nRef: [[{colliding_id}]] here.\n"
    );
    let local_linker_path = format!("ddb/{local_linker_id}.md");
    let full_local_linker = setup2.nodes[1].join(&local_linker_path);
    std::fs::write(&full_local_linker, &local_linker_content).unwrap();
    std::process::Command::new("git")
        .current_dir(&setup2.nodes[1])
        .args(["add", &local_linker_path])
        .output()
        .unwrap();
    std::process::Command::new("git")
        .current_dir(&setup2.nodes[1])
        .args(["commit", "-m", "add local linker"])
        .output()
        .unwrap();

    // Sync — local doogat is the loser (theirs/remote wins on tie)
    DdbTestRepo::ddb_at(&setup2.nodes[1])
        .arg("sync")
        .assert()
        .success()
        .stdout(predicate::str::contains("collisions reassigned: 1"));

    // Find loser's new ID
    let files2 = list_doogats(&setup2.nodes[1]);
    let new_id_file2 = files2
        .iter()
        .find(|f| *f != &format!("{colliding_id}.md") && *f != &format!("{local_linker_id}.md"))
        .expect("should have reassigned doogat");
    let new_id2 = new_id_file2.trim_end_matches(".md");

    // The local linker's link should be rewritten to point to the new ID
    let linker_content2 = read_doogat_raw(&setup2.nodes[1], &format!("{local_linker_id}.md"));
    assert!(
        linker_content2.contains(&format!("[[{new_id2}]]")),
        "linker should have wikilink rewritten from {colliding_id} to {new_id2}: {linker_content2}"
    );

    // The original colliding_id link should be gone from the linker
    assert!(
        !linker_content2.contains(&format!("[[{colliding_id}]]")),
        "old wikilink should be rewritten: {linker_content2}"
    );
}

// ── Test: add-add collision — resolves in a single merge commit ────

#[test]
fn add_add_collision_resolves_in_single_commit() {
    let setup = MultiNodeSetup::new(2);

    let colliding_id = "20260101120000";

    // Node 0 creates a doogat with the colliding ID via direct file commit
    commit_doogat(
        &setup.nodes[0],
        colliding_id,
        "From Node 0",
        "Body from node zero",
    );
    MultiNodeSetup::push(&setup.nodes[0]);

    // Node 1 creates a doogat with the SAME ID (before syncing)
    commit_doogat(
        &setup.nodes[1],
        colliding_id,
        "From Node 1",
        "Body from node one",
    );

    // Capture node 1's HEAD immediately before it syncs
    let pre_sync_head = String::from_utf8(
        std::process::Command::new("git")
            .current_dir(&setup.nodes[1])
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_string();

    // Node 1 syncs — this should detect the add-add collision
    DdbTestRepo::ddb_at(&setup.nodes[1])
        .arg("sync")
        .assert()
        .success()
        .stdout(predicate::str::contains("collisions reassigned: 1"));

    // Capture node 1's HEAD after sync
    let post_sync_head = String::from_utf8(
        std::process::Command::new("git")
            .current_dir(&setup.nodes[1])
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_string();

    // Exactly 2 commits should land on node 1's own branch: the atomic
    // winner+loser merge commit, plus sync's trailing "update sync state"
    // bookkeeping commit — never separate winner and loser commits.
    // `--first-parent` is required here: a plain `pre..post` range also
    // picks up node 0's fetched doogat commit (the merge's other parent),
    // which isn't part of node 1's own commit chain.
    let commit_count: usize = String::from_utf8(
        std::process::Command::new("git")
            .current_dir(&setup.nodes[1])
            .args([
                "rev-list",
                "--first-parent",
                "--count",
                &format!("{pre_sync_head}..{post_sync_head}"),
            ])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .parse()
    .unwrap();

    assert_eq!(
        commit_count, 2,
        "collision resolution should land in exactly 2 commits on node 1's \
         own branch (one atomic merge commit + one sync-state bookkeeping \
         commit), not separate winner/loser commits"
    );

    // The merge commit is HEAD's parent (the bookkeeping commit is HEAD).
    // Verify it has exactly two parents, proving it's a real merge commit
    // rather than two sequential single-parent commits.
    let merge_commit = String::from_utf8(
        std::process::Command::new("git")
            .current_dir(&setup.nodes[1])
            .args(["rev-parse", "HEAD~1"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_string();

    let parents = String::from_utf8(
        std::process::Command::new("git")
            .current_dir(&setup.nodes[1])
            .args(["log", "-1", "--format=%P", &merge_commit])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let parent_count = parents.split_whitespace().count();

    assert_eq!(
        parent_count, 2,
        "collision resolution must land in a single two-parent merge commit: {parents}"
    );
}

// ── Kept-verbatim losers (frontmatter-less add-add loser) ───────────

const KV_LINE: &str = "collision losers kept verbatim";

/// Helper: commit exact bytes at `path` with raw git (no HLC trailer).
fn commit_raw(node: &std::path::Path, path: &str, content: &str) {
    let full_path = node.join(path);
    std::fs::create_dir_all(full_path.parent().unwrap()).unwrap();
    std::fs::write(&full_path, content).unwrap();
    for args in [
        vec!["add", path],
        vec!["commit", "-m", &format!("add raw {path}")],
    ] {
        let out = std::process::Command::new("git")
            .current_dir(node)
            .args(&args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

fn git_push_master(node: &std::path::Path, set_upstream: bool) {
    let mut args = vec!["push"];
    if set_upstream {
        args.push("-u");
    }
    args.extend(["origin", "master"]);
    let out = std::process::Command::new("git")
        .current_dir(node)
        .args(&args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git push failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Node 2 pushes a frontmatter-less loser (`# ` sorts below `---`) at
/// `ddb/{id}.md`; node 1 commits a frontmatter winner there, unsynced.
fn frontmatterless_collision(id: &str, loser: &str) -> TwoNodeSetup {
    let setup = TwoNodeSetup::new();
    git_push_master(setup.node1.path(), true);
    let node2 = setup.clone_node2();
    commit_raw(&node2, &format!("ddb/{id}.md"), loser);
    git_push_master(&node2, false);
    commit_doogat(setup.node1.path(), id, "Winner", "Winner body");
    setup
}

fn sync_stdout(node: &std::path::Path) -> String {
    let out = DdbTestRepo::ddb_at(node).arg("sync").output().unwrap();
    assert!(
        out.status.success(),
        "ddb sync failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// The `    {old} -> {new}` record lines of a sync report.
fn record_lines(stdout: &str) -> Vec<(String, String)> {
    stdout
        .lines()
        .filter(|l| l.starts_with("    ") && l.contains(" -> "))
        .map(|l| {
            let (old, new) = l.trim().split_once(" -> ").unwrap();
            (old.to_string(), new.to_string())
        })
        .collect()
}

#[test]
fn add_add_collision_with_frontmatterless_loser_converges_in_one_sync() {
    let id = "20260101120000";
    let loser = "# Raw loser heading\n\nNo frontmatter here.\n";
    let setup = frontmatterless_collision(id, loser);
    let node = setup.node1.path();

    let stdout = sync_stdout(node);
    assert!(
        stdout.contains(&format!("  {KV_LINE}: 1\n")),
        "count line missing: {stdout}"
    );
    let records = record_lines(&stdout);
    assert_eq!(records.len(), 1, "exactly one record line: {stdout}");
    let (old_path, new_path) = &records[0];
    assert_eq!(
        old_path,
        &format!("ddb/{id}.md"),
        "old path is the contested path"
    );
    assert_ne!(new_path, old_path, "loser must move to a derived path");
    assert!(
        new_path.starts_with("ddb/") && new_path.ends_with(".md"),
        "derived path shape: {new_path}"
    );

    assert!(node.join(old_path).exists(), "winner file must exist");
    assert!(node.join(new_path).exists(), "loser file must exist");
    assert_eq!(
        std::fs::read(node.join(new_path)).unwrap(),
        loser.as_bytes(),
        "loser bytes at the new path must equal its input"
    );
    assert!(
        read_doogat_raw(node, &format!("{id}.md")).contains("Winner body"),
        "winner keeps the contested path"
    );

    let again = sync_stdout(node);
    assert!(
        !again.contains(KV_LINE) && !again.contains("collisions reassigned"),
        "second sync must be quiet about collisions: {again}"
    );
}

#[test]
fn graphql_sync_reports_the_same_kept_verbatim_record_as_the_cli() {
    let id = "20260101120000";
    let loser = "# Raw loser heading\n\nNo frontmatter here.\n";

    let cli = frontmatterless_collision(id, loser);
    let cli_records = record_lines(&sync_stdout(cli.node1.path()));
    assert_eq!(cli_records.len(), 1, "CLI pair must report one record");

    let gql = frontmatterless_collision(id, loser);
    let server = ServerGuard::start(&gql.node1);
    let resp = server
        .graphql(r#"mutation { sync { collisionLosersKeptVerbatim { oldId oldPath newPath } } }"#);
    assert!(
        resp.get("errors").is_none(),
        "sync mutation errored: {resp}"
    );
    let records = resp["data"]["sync"]["collisionLosersKeptVerbatim"]
        .as_array()
        .unwrap_or_else(|| panic!("record list missing: {resp}"));
    assert_eq!(records.len(), 1, "exactly one record: {resp}");
    assert_eq!(records[0]["oldId"], id, "oldId is the colliding id");
    assert_eq!(records[0]["oldPath"], cli_records[0].0.as_str());
    assert_eq!(records[0]["newPath"], cli_records[0].1.as_str());

    // A sync with nothing kept verbatim returns an empty list, never null or a missing key.
    let again = server
        .graphql(r#"mutation { sync { collisionLosersKeptVerbatim { oldId oldPath newPath } } }"#);
    assert_eq!(
        again["data"]["sync"]["collisionLosersKeptVerbatim"],
        serde_json::json!([]),
        "second sync must report an empty list: {again}"
    );
}
