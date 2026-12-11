use ddb_core::git_ops::GitRepo;
use ddb_core::indexer::Index;
use ddb_core::sql_engine::{create_table_with_default_seed_commit_msg, SqlEngine};
use ddb_core::sync_manager::{self, SyncManager};

fn setup_two_nodes() -> (
    tempfile::TempDir,
    GitRepo, // Node A
    tempfile::TempDir,
    GitRepo,           // Node B
    tempfile::TempDir, // Bare remote
) {
    // Bare remote
    let bare_dir = tempfile::TempDir::new().unwrap();
    git2::Repository::init_bare(bare_dir.path()).unwrap();

    // Node A
    let dir_a = tempfile::TempDir::new().unwrap();
    let repo_a = GitRepo::init(dir_a.path()).unwrap();
    repo_a
        .add_remote("origin", bare_dir.path().to_str().unwrap())
        .unwrap();
    repo_a
        .push(
            "origin",
            "master",
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .unwrap();
    sync_manager::register_node(&repo_a, "NodeA").unwrap();
    repo_a
        .push(
            "origin",
            "master",
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .unwrap();

    // Node B (clone)
    let dir_b = tempfile::TempDir::new().unwrap();
    git2::Repository::clone(bare_dir.path().to_str().unwrap(), dir_b.path()).unwrap();
    let repo_b = GitRepo::open(dir_b.path()).unwrap();
    sync_manager::register_node(&repo_b, "NodeB").unwrap();
    repo_b
        .push(
            "origin",
            "master",
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .unwrap();

    // Sync A to get B's node file
    repo_a
        .fetch(
            "origin",
            "master",
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .unwrap();
    repo_a.merge_remote("origin", "master").unwrap();

    (dir_a, repo_a, dir_b, repo_b, bare_dir)
}

fn open_index(dir: &tempfile::TempDir) -> Index {
    let db = dir.path().join(".ddb/index.db");
    std::fs::create_dir_all(db.parent().unwrap()).unwrap();
    Index::open(&db).unwrap()
}

fn commit_summaries_since(repo: &GitRepo, since: &ddb_core::types::CommitHash) -> Vec<String> {
    let mut walk = repo.repo.revwalk().unwrap();
    walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::TIME)
        .unwrap();
    walk.push_head().unwrap();
    walk.hide(git2::Oid::from_str(&since.0).unwrap()).unwrap();
    walk.map(|oid| {
        let commit = repo.repo.find_commit(oid.unwrap()).unwrap();
        // git2 0.21: summary() returns Result<Option<&str>, Error> (Err on
        // non-UTF-8, None when absent); collapse both to a plain &str default.
        commit.summary().ok().flatten().unwrap_or("").to_string()
    })
    .collect()
}

fn assert_singleton_default_values_seed_sync_once() {
    let (dir_a, repo_a, dir_b, repo_b, _bare) = setup_two_nodes();
    let index_a = open_index(&dir_a);
    let mut engine_a = SqlEngine::new(&index_a, &repo_a);
    engine_a
        .execute(
            "CREATE TABLE app_config (theme TEXT DEFAULT 'system', \
             schema_version INTEGER DEFAULT 1) SINGLETON DEFAULT VALUES",
        )
        .unwrap();

    let rows_a = index_a
        .query_raw("SELECT id, theme, schema_version FROM app_config")
        .unwrap();
    assert_eq!(rows_a.len(), 1, "A must materialize exactly one seeded row");
    let seed_row = rows_a[0].clone();

    let head_b_before_sync = repo_b.head_oid().unwrap();
    repo_a
        .push(
            "origin",
            "master",
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .unwrap();

    let index_b = open_index(&dir_b);
    let mut mgr_b = SyncManager::open(&repo_b).unwrap();
    let report_b = mgr_b.sync("origin", "master", &index_b).unwrap();

    assert_eq!(report_b.conflicts_resolved, 0);
    assert_eq!(
        report_b.singleton_conflicts_resolved, 0,
        "B must inherit A's seeded row without running singleton sweep"
    );

    let rows_b = index_b
        .query_raw("SELECT id, theme, schema_version FROM app_config")
        .unwrap();
    assert_eq!(rows_b, rows_a, "B must inherit A's exact seeded row");
    assert!(
        repo_b
            .list_doogats()
            .unwrap()
            .into_iter()
            .all(|path| !path.starts_with("ddb/_conflicts/")),
        "B must not create singleton conflict quarantine files"
    );

    let new_commit_summaries = commit_summaries_since(&repo_b, &head_b_before_sync);
    let expected_seed_summary = create_table_with_default_seed_commit_msg("app_config");
    assert_eq!(
        new_commit_summaries
            .iter()
            .filter(|summary| **summary == expected_seed_summary)
            .count(),
        1,
        "B history must contain exactly one seed commit, propagated from A"
    );
    assert!(
        new_commit_summaries
            .iter()
            .any(|summary| summary == "update sync state"),
        "B sync should only add its sync-state commit locally"
    );
    assert_eq!(
        rows_b[0], seed_row,
        "B's inherited row id and defaults must match A exactly"
    );
}

#[test]
fn two_node_sync_no_conflicts() {
    let (_dir_a, repo_a, dir_b, repo_b, _bare) = setup_two_nodes();

    // A creates a doogat
    let content = "---\nid: 20260226120000\ntitle: Note From A\ntags:\n  - test\n---\nBody from A.";
    repo_a
        .commit_file("ddb/20260226120000.md", content, "A creates note")
        .unwrap();
    repo_a
        .push(
            "origin",
            "master",
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .unwrap();

    // B syncs
    let db_b = dir_b.path().join(".ddb/index.db");
    std::fs::create_dir_all(db_b.parent().unwrap()).unwrap();
    let index_b = Index::open(&db_b).unwrap();
    let mut mgr_b = SyncManager::open(&repo_b).unwrap();
    let report = mgr_b.sync("origin", "master", &index_b).unwrap();

    assert_eq!(report.conflicts_resolved, 0);

    // B should see the doogat
    let b_content = repo_b.read_file("ddb/20260226120000.md").unwrap();
    assert!(b_content.contains("Note From A"));

    // Index should have it
    let results = index_b.search("Body").unwrap();
    assert_eq!(results.len(), 1);
}

#[test]
fn two_node_sync_with_conflict_resolution() {
    let (dir_a, repo_a, dir_b, repo_b, _bare) = setup_two_nodes();

    // Both nodes start with same doogat
    let original = "---\nid: 20260226120000\ntitle: Original\ntags:\n  - shared\n---\nOriginal body.\n---\n- source:: Wikipedia";
    repo_a
        .commit_file("ddb/20260226120000.md", original, "add original")
        .unwrap();
    repo_a
        .push(
            "origin",
            "master",
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .unwrap();

    // B gets the original
    let db_b = dir_b.path().join(".ddb/index.db");
    std::fs::create_dir_all(db_b.parent().unwrap()).unwrap();
    let index_b = Index::open(&db_b).unwrap();
    let mut mgr_b = SyncManager::open(&repo_b).unwrap();
    mgr_b.sync("origin", "master", &index_b).unwrap();

    // A pulls B's sync state update, then edits title AND body (same lines)
    repo_a
        .fetch(
            "origin",
            "master",
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .unwrap();
    repo_a.merge_remote("origin", "master").unwrap();

    let a_edit = "---\nid: 20260226120000\ntitle: Title From A\ntags:\n  - shared\n---\nBody edited by A.\n---\n- source:: Wikipedia\n- edited-by:: A";
    repo_a
        .commit_file("ddb/20260226120000.md", a_edit, "A edits")
        .unwrap();
    repo_a
        .push(
            "origin",
            "master",
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .unwrap();

    // B edits: changes same body line AND adds different reference field
    let b_edit = "---\nid: 20260226120000\ntitle: Title From B\ntags:\n  - shared\n---\nBody edited by B.\n---\n- source:: Wikipedia\n- edited-by:: B";
    repo_b
        .commit_file("ddb/20260226120000.md", b_edit, "B edits")
        .unwrap();

    // B syncs — should resolve conflict via CRDT
    let report = mgr_b.sync("origin", "master", &index_b).unwrap();
    assert!(report.conflicts_resolved > 0);

    // The resolved file should parse without error
    let resolved = repo_b.read_file("ddb/20260226120000.md").unwrap();
    let parsed = ddb_core::parser::parse(&resolved, "ddb/20260226120000.md").unwrap();

    // A's title change should be present
    assert!(parsed.meta.title.is_some());

    // B's reference changes should be present
    assert!(resolved.contains("edited-by"));

    // A syncs back — should be clean fast-forward
    let db_a = dir_a.path().join(".ddb/index.db");
    std::fs::create_dir_all(db_a.parent().unwrap()).unwrap();
    let index_a = Index::open(&db_a).unwrap();
    let mut mgr_a = SyncManager::open(&repo_a).unwrap();
    let report_a = mgr_a.sync("origin", "master", &index_a).unwrap();
    assert_eq!(report_a.conflicts_resolved, 0);

    // Both repos should have identical doogat content
    let a_content = repo_a.read_file("ddb/20260226120000.md").unwrap();
    let b_content = repo_b.read_file("ddb/20260226120000.md").unwrap();
    assert_eq!(a_content, b_content);
}

#[test]
fn two_node_singleton_post_sync_resolution() {
    let (dir_a, repo_a, dir_b, repo_b, _bare) = setup_two_nodes();

    let typedef = "\
---
id: 20260510130000
title: app_config
type: _typedef
singleton: true
columns:
  - name: theme
    data_type: TEXT
    zone: frontmatter
---
";
    repo_a
        .commit_file(
            "ddb/_typedef/20260510130000.md",
            typedef,
            "add app_config singleton typedef",
        )
        .unwrap();
    repo_a
        .push(
            "origin",
            "master",
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .unwrap();

    let db_b = dir_b.path().join(".ddb/index.db");
    std::fs::create_dir_all(db_b.parent().unwrap()).unwrap();
    let index_b = Index::open(&db_b).unwrap();
    let mut mgr_b = SyncManager::open(&repo_b).unwrap();
    mgr_b.sync("origin", "master", &index_b).unwrap();

    repo_a
        .fetch(
            "origin",
            "master",
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .unwrap();
    repo_a.merge_remote("origin", "master").unwrap();

    let row_a = "\
---
id: 20260601000000
title: Config A
type: app_config
theme: dark
---
Body from A
";
    repo_a
        .commit_file(
            "ddb/20260601000000.md",
            row_a,
            &ddb_core::hlc::append_hlc_trailer(
                "A creates singleton row",
                &ddb_core::hlc::Hlc {
                    wall_ms: 1000,
                    counter: 0,
                    node: "aaaaaaaa".into(),
                },
            ),
        )
        .unwrap();
    repo_a
        .push(
            "origin",
            "master",
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .unwrap();

    let row_b = "\
---
id: 20260601000010
title: Config B
type: app_config
theme: light
---
Body from B
";
    repo_b
        .commit_file(
            "ddb/20260601000010.md",
            row_b,
            &ddb_core::hlc::append_hlc_trailer(
                "B creates singleton row",
                &ddb_core::hlc::Hlc {
                    wall_ms: 2000,
                    counter: 0,
                    node: "bbbbbbbb".into(),
                },
            ),
        )
        .unwrap();

    let report_b = mgr_b.sync("origin", "master", &index_b).unwrap();
    assert_eq!(report_b.singleton_conflicts_resolved, 1);
    // PRD 00139 cycle-3 #4: assert the per-conflict detail surfaces with the
    // count (winner picked by HLC, loser quarantined). The aggregate count
    // alone never reached the CLI/GraphQL/FFI surfaces; pin the detail
    // shape so downstream consumers can render or audit each resolution.
    assert_eq!(report_b.singleton_conflicts.len(), 1);
    let resolution = &report_b.singleton_conflicts[0];
    assert_eq!(resolution.table, "app_config");
    assert_eq!(resolution.winner, "20260601000010");
    assert_eq!(resolution.losers, vec!["20260601000000".to_string()]);

    let rows_b = index_b.query_raw("SELECT id FROM app_config").unwrap();
    assert_eq!(rows_b, vec![vec!["20260601000010".to_string()]]);
    let loser_b = repo_b
        .read_file("ddb/_conflicts/20260601000000.md")
        .unwrap();
    assert!(loser_b.contains("singleton_conflict_loser: 20260601000010"));
    assert!(loser_b.contains("singleton_conflict_table: app_config"));

    let db_a = dir_a.path().join(".ddb/index.db");
    std::fs::create_dir_all(db_a.parent().unwrap()).unwrap();
    let index_a = Index::open(&db_a).unwrap();
    let mut mgr_a = SyncManager::open(&repo_a).unwrap();
    let report_a = mgr_a.sync("origin", "master", &index_a).unwrap();
    assert_eq!(report_a.singleton_conflicts_resolved, 0);

    let rows_a = index_a.query_raw("SELECT id FROM app_config").unwrap();
    assert_eq!(rows_a, vec![vec!["20260601000010".to_string()]]);
    let loser_a = repo_a
        .read_file("ddb/_conflicts/20260601000000.md")
        .unwrap();
    assert!(loser_a.contains("singleton_conflict_loser: 20260601000010"));
}

#[test]
fn singleton_sweep_idempotent_after_full_resolution() {
    let (_dir_a, repo_a, dir_b, repo_b, _bare) = setup_two_nodes();

    let typedef = "\
---
id: 20260510130000
title: app_config
type: _typedef
singleton: true
columns:
  - name: theme
    data_type: TEXT
    zone: frontmatter
---
";
    repo_a
        .commit_file(
            "ddb/_typedef/20260510130000.md",
            typedef,
            "add app_config singleton typedef",
        )
        .unwrap();
    repo_a
        .commit_file(
            "ddb/20260601000000.md",
            "\
---
id: 20260601000000
title: Config A
type: app_config
theme: dark
---
Body from A
",
            &ddb_core::hlc::append_hlc_trailer(
                "A creates singleton row",
                &ddb_core::hlc::Hlc {
                    wall_ms: 1000,
                    counter: 0,
                    node: "aaaaaaaa".into(),
                },
            ),
        )
        .unwrap();
    repo_a
        .push(
            "origin",
            "master",
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .unwrap();

    let db_b = dir_b.path().join(".ddb/index.db");
    std::fs::create_dir_all(db_b.parent().unwrap()).unwrap();
    let index_b = Index::open(&db_b).unwrap();
    let mut mgr_b = SyncManager::open(&repo_b).unwrap();
    mgr_b.sync("origin", "master", &index_b).unwrap();

    repo_b
        .commit_file(
            "ddb/20260601000010.md",
            "\
---
id: 20260601000010
title: Config B
type: app_config
theme: light
---
Body from B
",
            &ddb_core::hlc::append_hlc_trailer(
                "B creates singleton row",
                &ddb_core::hlc::Hlc {
                    wall_ms: 2000,
                    counter: 0,
                    node: "bbbbbbbb".into(),
                },
            ),
        )
        .unwrap();

    let first = mgr_b.sync("origin", "master", &index_b).unwrap();
    let second = mgr_b.sync("origin", "master", &index_b).unwrap();

    assert_eq!(first.singleton_conflicts_resolved, 1);
    assert_eq!(second.singleton_conflicts_resolved, 0);
    assert_eq!(
        index_b.query_raw("SELECT id FROM app_config").unwrap(),
        vec![vec!["20260601000010".to_string()]]
    );
    assert!(repo_b.read_file("ddb/_conflicts/20260601000000.md").is_ok());
}

#[test]
fn two_node_singleton_default_values_seed_originates_only_on_a_prd_00139() {
    for _ in 0..5 {
        assert_singleton_default_values_seed_sync_once();
    }
}

#[test]
fn two_node_singleton_without_default_values_does_not_seed_on_sync_prd_00139() {
    let (dir_a, repo_a, dir_b, repo_b, _bare) = setup_two_nodes();
    let index_a = open_index(&dir_a);
    let mut engine_a = SqlEngine::new(&index_a, &repo_a);
    engine_a
        .execute("CREATE TABLE app_config (theme TEXT DEFAULT 'system') SINGLETON")
        .unwrap();
    assert_eq!(
        index_a
            .query_raw("SELECT COUNT(*) FROM app_config")
            .unwrap(),
        vec![vec!["0".to_string()]],
        "bare SINGLETON must not auto-seed on A"
    );

    repo_a
        .push(
            "origin",
            "master",
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .unwrap();

    let index_b = open_index(&dir_b);
    let mut mgr_b = SyncManager::open(&repo_b).unwrap();
    let report_b = mgr_b.sync("origin", "master", &index_b).unwrap();

    assert_eq!(report_b.conflicts_resolved, 0);
    assert_eq!(report_b.singleton_conflicts_resolved, 0);
    assert_eq!(
        index_b
            .query_raw("SELECT COUNT(*) FROM app_config")
            .unwrap(),
        vec![vec!["0".to_string()]],
        "bare SINGLETON must not auto-seed on B after sync"
    );
}
