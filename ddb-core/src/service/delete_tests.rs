use std::sync::{Arc, Mutex};

use super::DoogatService;
use crate::app_contract::{
    AppWarning, BrokenBacklink, DeleteCommand, ReadCommand, BROKEN_BACKLINK, REINDEX_SKIPPED_FILES,
};
use crate::error::{codes, DoogatError, Result};
use crate::sql_engine::SqlResult;
use crate::traits::NoSqlMirrorPort;
use crate::types::ParsedDoogat;

fn fresh() -> (tempfile::TempDir, DoogatService) {
    let tmp = tempfile::tempdir().unwrap();
    let svc = DoogatService::init(tmp.path()).unwrap();
    svc.reindex().unwrap();
    (tmp, svc)
}

fn insert(svc: &mut DoogatService, sql: &str) -> String {
    match svc.execute_sql(sql).unwrap() {
        SqlResult::Ok(id) => id,
        result => panic!("expected an inserted id: {result:?}"),
    }
}

fn pair(svc: &mut DoogatService) -> (String, String) {
    svc.execute_sql("CREATE TABLE parent (name TEXT)").unwrap();
    svc.execute_sql("CREATE TABLE child (name TEXT, parent VARCHAR(255) NOT NULL REFERENCES parent(id) ON DELETE CASCADE)").unwrap();
    let parent = insert(svc, "INSERT INTO parent (name) VALUES ('parent')");
    let child = insert(
        svc,
        &format!("INSERT INTO child (name, parent) VALUES ('child', '{parent}')"),
    );
    (parent, child)
}

fn count(svc: &DoogatService, table: &str) -> i64 {
    svc.index
        .conn
        .query_row(&format!("SELECT COUNT(*) FROM \"{table}\""), [], |r| {
            r.get(0)
        })
        .unwrap()
}

#[test]
fn delete_unregistered_type_without_a_materialized_table_still_succeeds() {
    let (_tmp, svc) = fresh();
    let id = "20260101000000";
    let path = format!("ddb/{id}.md");
    let content = format!("---\nid: {id}\ntitle: Legacy\ntype: legacy\n---\n");
    svc.repo
        .commit_file(&path, &content, "import legacy document")
        .unwrap();
    svc.index
        .index_doogat(&crate::parser::parse(&content, &path).unwrap())
        .unwrap();
    svc.index
        .store_head(&svc.repo.head_oid().unwrap().0)
        .unwrap();
    svc.delete_doogat(id, "delete legacy document").unwrap();
    assert!(svc.repo.read_file(&path).is_err());
    assert!(svc.index.resolve_path(id).is_err());
}

#[test]
fn cascade_delete_deduplicates_two_columns_on_both_paths() {
    for sql_path in [false, true] {
        let (_tmp, mut svc) = fresh();
        let (parent, child) = pair(&mut svc);
        svc.execute_sql("ALTER TABLE child ADD COLUMN other VARCHAR(255) REFERENCES parent(id) ON DELETE CASCADE").unwrap();
        svc.execute_sql(&format!(
            "UPDATE child SET other = '{parent}' WHERE id = '{child}'"
        ))
        .unwrap();
        let child_path = svc.index.resolve_path(&child).unwrap();
        let before = svc.repo.head_oid().unwrap();
        if sql_path {
            assert!(matches!(
                svc.execute_sql(&format!("DELETE FROM parent WHERE id = '{parent}'"))
                    .unwrap(),
                SqlResult::Affected(1)
            ));
        } else {
            svc.delete_doogat(&parent, "delete parent").unwrap();
        }
        assert_eq!(count(&svc, "parent"), 0);
        assert_eq!(count(&svc, "child"), 0);
        assert_eq!(count(&svc, "child_parent"), 0);
        assert_eq!(count(&svc, "child_other"), 0);
        assert!(svc.repo.read_file(&child_path).is_err());
        let head = svc.repo.repo.head().unwrap().peel_to_commit().unwrap();
        assert_eq!(head.parent_id(0).unwrap().to_string(), before.0);
    }
}

#[test]
fn cascade_delete_bulk_deduplicates_shared_descendants() {
    let (_tmp, mut svc) = fresh();
    let (first, child) = pair(&mut svc);
    let second = insert(&mut svc, "INSERT INTO parent (name) VALUES ('second')");
    svc.execute_sql(
        "ALTER TABLE child ADD COLUMN other VARCHAR(255) REFERENCES parent(id) ON DELETE CASCADE",
    )
    .unwrap();
    svc.execute_sql(&format!(
        "UPDATE child SET other = '{second}' WHERE id = '{child}'"
    ))
    .unwrap();
    let first_path = svc.index.resolve_path(&first).unwrap();
    let second_path = svc.index.resolve_path(&second).unwrap();
    let child_path = svc.index.resolve_path(&child).unwrap();
    assert!(matches!(
        svc.execute_sql("DELETE FROM parent").unwrap(),
        SqlResult::Affected(2)
    ));
    for path in [first_path, second_path, child_path] {
        assert!(svc.repo.read_file(&path).is_err());
    }
    assert_eq!(count(&svc, "parent"), 0);
    assert_eq!(count(&svc, "child"), 0);
}

#[test]
fn cascade_delete_restrict_on_a_descendant_keeps_every_row() {
    for sql_path in [false, true] {
        let (_tmp, mut svc) = fresh();
        let (parent, child) = pair(&mut svc);
        svc.execute_sql(
            "CREATE TABLE blocker (name TEXT, child VARCHAR(255) NOT NULL REFERENCES child(id))",
        )
        .unwrap();
        insert(
            &mut svc,
            &format!("INSERT INTO blocker (name, child) VALUES ('blocker', '{child}')"),
        );
        let before = svc.repo.head_oid().unwrap();
        let err = if sql_path {
            svc.execute_sql(&format!("DELETE FROM parent WHERE id = '{parent}'"))
                .unwrap_err()
        } else {
            svc.delete_doogat(&parent, "delete parent").unwrap_err()
        };
        assert!(matches!(
            err,
            DoogatError::Structured {
                code: codes::REFERENCES_VIOLATION,
                ..
            }
        ));
        assert_eq!(svc.repo.head_oid().unwrap(), before);
        for table in [
            "parent",
            "child",
            "blocker",
            "child_parent",
            "blocker_child",
        ] {
            assert_eq!(count(&svc, table), 1, "{table} changed during refusal");
        }
    }
}

#[test]
fn cascade_delete_failure_rolls_back_prior_index_deletions() {
    for sql_path in [false, true] {
        let (_tmp, mut svc) = fresh();
        let (parent, _child) = pair(&mut svc);
        svc.reindex().unwrap();
        svc.index.conn.execute_batch("CREATE TRIGGER reject_child_delete BEFORE DELETE ON child BEGIN SELECT RAISE(ABORT, 'test child failure'); END").unwrap();
        let before = svc.repo.head_oid().unwrap();
        if sql_path {
            svc.execute_sql(&format!("DELETE FROM parent WHERE id = '{parent}'"))
                .unwrap_err();
        } else {
            svc.delete_doogat(&parent, "delete parent").unwrap_err();
        }
        assert_eq!(svc.repo.head_oid().unwrap(), before);
        assert_eq!(count(&svc, "parent"), 1);
        assert_eq!(count(&svc, "child"), 1);
        assert_eq!(count(&svc, "child_parent"), 1);
        assert_eq!(count(&svc, "doogats"), 4);
    }
}

#[test]
fn cascade_delete_sql_rollback_restores_children_and_junctions() {
    let (_tmp, mut svc) = fresh();
    let (parent, child) = pair(&mut svc);
    let child_path = svc.index.resolve_path(&child).unwrap();
    let before = svc.repo.head_oid().unwrap();
    svc.execute_sql("BEGIN").unwrap();
    svc.execute_sql(&format!("DELETE FROM parent WHERE id = '{parent}'"))
        .unwrap();
    assert_eq!(count(&svc, "child"), 0);
    assert_eq!(count(&svc, "child_parent"), 0);
    assert_eq!(svc.repo.head_oid().unwrap(), before);
    assert!(svc.repo.read_file(&child_path).is_ok());
    svc.execute_sql("ROLLBACK").unwrap();
    assert_eq!(count(&svc, "parent"), 1);
    assert_eq!(count(&svc, "child"), 1);
    assert_eq!(count(&svc, "child_parent"), 1);
    assert_eq!(svc.repo.head_oid().unwrap(), before);
}

#[test]
fn cascade_delete_failure_inside_transaction_keeps_prior_write() {
    let (_tmp, mut svc) = fresh();
    let (parent, _child) = pair(&mut svc);
    svc.reindex().unwrap();
    svc.index.conn.execute_batch("CREATE TRIGGER reject_child_delete BEFORE DELETE ON child BEGIN SELECT RAISE(ABORT, 'test child failure'); END").unwrap();
    svc.execute_sql("BEGIN").unwrap();
    let kept = insert(&mut svc, "INSERT INTO parent (name) VALUES ('kept')");
    svc.execute_sql(&format!("DELETE FROM parent WHERE id = '{parent}'"))
        .unwrap_err();
    assert_eq!(count(&svc, "parent"), 2);
    assert_eq!(count(&svc, "child"), 1);
    assert!(svc.txn.as_ref().unwrap().deletes.is_empty());
    svc.execute_sql("COMMIT").unwrap();
    assert!(svc.read_doogat(&kept).is_ok());
    assert!(svc.read_doogat(&parent).is_ok());
}

#[test]
fn cascade_delete_chain_reaches_grandchildren_in_one_commit() {
    for sql_path in [false, true] {
        let (_tmp, mut svc) = fresh();
        let (parent, child) = pair(&mut svc);
        svc.execute_sql("CREATE TABLE grandchild (name TEXT, child VARCHAR(255) REFERENCES child(id) ON DELETE CASCADE)").unwrap();
        let grandchild = insert(
            &mut svc,
            &format!("INSERT INTO grandchild (name, child) VALUES ('grandchild', '{child}')"),
        );
        let path = svc.index.resolve_path(&grandchild).unwrap();
        let before = svc.repo.head_oid().unwrap();
        if sql_path {
            svc.execute_sql(&format!("DELETE FROM parent WHERE id = '{parent}'"))
                .unwrap();
        } else {
            svc.delete_doogat(&parent, "delete parent").unwrap();
        }
        for table in [
            "parent",
            "child",
            "grandchild",
            "child_parent",
            "grandchild_child",
        ] {
            assert_eq!(count(&svc, table), 0);
        }
        assert!(svc.repo.read_file(&path).is_err());
        let head = svc.repo.repo.head().unwrap().peel_to_commit().unwrap();
        assert_eq!(head.parent_id(0).unwrap().to_string(), before.0);
    }
}

#[test]
fn cascade_delete_reads_buffered_typedef_and_child() {
    let (_tmp, mut svc) = fresh();
    svc.execute_sql("CREATE TABLE parent (name TEXT)").unwrap();
    let parent = insert(&mut svc, "INSERT INTO parent (name) VALUES ('parent')");
    let before = svc.repo.head_oid().unwrap();
    svc.execute_sql("BEGIN").unwrap();
    svc.execute_sql("CREATE TABLE child (name TEXT, parent VARCHAR(255) REFERENCES parent(id) ON DELETE CASCADE)").unwrap();
    let child = insert(
        &mut svc,
        &format!("INSERT INTO child (name, parent) VALUES ('child', '{parent}')"),
    );
    svc.execute_sql(&format!("DELETE FROM parent WHERE id = '{parent}'"))
        .unwrap();
    assert_eq!(count(&svc, "child"), 0);
    assert_eq!(svc.repo.head_oid().unwrap(), before);
    svc.execute_sql("COMMIT").unwrap();
    assert!(svc.read_doogat(&parent).is_err());
    assert!(svc.read_doogat(&child).is_err());
    assert_eq!(count(&svc, "child_parent"), 0);
}

#[test]
fn cascade_delete_composes_surviving_references_to_multiple_targets() {
    for sql_path in [false, true] {
        let (_tmp, mut svc) = fresh();
        let (parent, child) = pair(&mut svc);
        svc.execute_sql("CREATE TABLE survivor (name TEXT, parent VARCHAR(255) REFERENCES parent(id), child VARCHAR(255) REFERENCES child(id))").unwrap();
        let survivor = insert(&mut svc, &format!("INSERT INTO survivor (name, parent, child) VALUES ('survivor', '{parent}', '{child}')"));
        let path = svc.index.resolve_path(&survivor).unwrap();
        if sql_path {
            svc.execute_sql(&format!("DELETE FROM parent WHERE id = '{parent}'"))
                .unwrap();
        } else {
            svc.delete_doogat(&parent, "delete parent").unwrap();
        }
        let content = svc.repo.read_file(&path).unwrap();
        assert!(
            !content.contains(&parent),
            "parent reference survived: {content}"
        );
        assert!(
            !content.contains(&child),
            "child reference survived: {content}"
        );
        assert_eq!(count(&svc, "survivor"), 1);
        assert_eq!(count(&svc, "survivor_parent"), 0);
        assert_eq!(count(&svc, "survivor_child"), 0);
    }
}

// ── app-contract `read` / `delete` facades ──────────────────────────────────

const TARGET: &str = "20260101000000";
/// Differs from `TARGET` in the last digit only, so prefix matching fails.
const NEAR_MISS: &str = "20260101000001";
const SOURCE_A: &str = "20260101000002";
const SOURCE_B: &str = "20260101000003";
/// Links to `NEAR_MISS`, never to `TARGET`.
const OTHER: &str = "20260101000004";
/// Never committed. Shares its first 13 digits with every id above.
const MISSING: &str = "20260101000009";

fn doc(id: &str, title: &str, body: &str) -> String {
    format!("---\nid: {id}\ntitle: {title}\n---\n{body}")
}

/// `SOURCE_A` and `SOURCE_B` link to `TARGET`; `OTHER` links to `NEAR_MISS`.
fn linked_service() -> (tempfile::TempDir, DoogatService) {
    let (tmp, svc) = fresh();
    for (id, title, body) in [
        (TARGET, "Target", "Target body".to_string()),
        (NEAR_MISS, "Near Miss", "Near miss body".to_string()),
        (SOURCE_A, "Source A", format!("See [[{TARGET}]]")),
        (SOURCE_B, "Source B", format!("Also [[{TARGET}]]")),
        (OTHER, "Other", format!("See [[{NEAR_MISS}]]")),
    ] {
        svc.repo
            .commit_file(&format!("ddb/{id}.md"), &doc(id, title, &body), "seed")
            .unwrap();
    }
    svc.reindex().unwrap();
    (tmp, svc)
}

fn delete_cmd(id: &str, message: Option<&str>) -> DeleteCommand {
    DeleteCommand {
        id: id.to_string(),
        message: message.map(str::to_string),
    }
}

fn read_cmd(id: &str) -> ReadCommand {
    ReadCommand { id: id.to_string() }
}

/// `(source_id, source_path)` of each entry, sorted: the order is unspecified.
fn sorted_backlinks(backlinks: &[BrokenBacklink]) -> Vec<(&str, &str)> {
    let mut pairs: Vec<_> = backlinks
        .iter()
        .map(|b| (b.source_id.as_str(), b.source_path.as_str()))
        .collect();
    pairs.sort_unstable();
    pairs
}

/// One `BROKEN_BACKLINK` warning per entry, each naming its own entry.
fn assert_backlink_warnings(warnings: &[AppWarning], backlinks: &[BrokenBacklink]) {
    assert_eq!(warnings.len(), backlinks.len(), "got: {warnings:?}");
    for (warning, backlink) in warnings.iter().zip(backlinks) {
        assert_eq!(warning.code, BROKEN_BACKLINK);
        assert_eq!(
            warning.message,
            format!(
                "{} ({}) still references the deleted doogat",
                backlink.source_id, backlink.source_path
            )
        );
    }
}

/// The last commit message without the `HLC:` trailer that the repo appends.
fn last_commit_message(svc: &DoogatService) -> String {
    let commit = svc.repo.repo.head().unwrap().peel_to_commit().unwrap();
    let message = commit.message().unwrap();
    message
        .split_once("\n\nHLC: ")
        .map_or(message, |(text, _)| text)
        .to_string()
}

/// The refusal must be `NotFound` and name the id that the caller asked for.
fn assert_not_found<T>(result: Result<T>, id: &str) {
    match result {
        Err(DoogatError::NotFound(message)) => assert!(message.contains(id), "got: {message}"),
        Err(other) => panic!("expected NotFound for {id}, got: {other:?}"),
        Ok(_) => panic!("expected NotFound for {id}, got Ok"),
    }
}

/// Records the ids that the service removes from the NoSQL mirror.
#[derive(Default)]
struct RecordingMirror {
    removed: Mutex<Vec<String>>,
}

impl NoSqlMirrorPort for RecordingMirror {
    fn mirror_index_doogat(&self, _doogat: &ParsedDoogat) -> Result<()> {
        Ok(())
    }
    fn mirror_remove_doogat(&self, id: &str) -> Result<()> {
        self.removed.lock().unwrap().push(id.to_string());
        Ok(())
    }
}

#[test]
fn delete_warns_once_per_broken_backlink_and_ignores_links_to_other_doogats() {
    let (_tmp, svc) = linked_service();

    let output = svc.delete(delete_cmd(TARGET, None)).unwrap();

    assert_eq!(BROKEN_BACKLINK, "BROKEN_BACKLINK");
    assert_eq!(
        sorted_backlinks(&output.value.broken_backlinks),
        [
            (SOURCE_A, "ddb/20260101000002.md"),
            (SOURCE_B, "ddb/20260101000003.md"),
        ]
    );
    assert_backlink_warnings(&output.warnings, &output.value.broken_backlinks);
    let mut messages: Vec<_> = output.warnings.iter().map(|w| w.message.as_str()).collect();
    messages.sort_unstable();
    assert_eq!(
        messages,
        [
            "20260101000002 (ddb/20260101000002.md) still references the deleted doogat",
            "20260101000003 (ddb/20260101000003.md) still references the deleted doogat",
        ]
    );

    // The dangling links to TARGET must not be blamed on the next delete.
    let next = svc.delete(delete_cmd(NEAR_MISS, None)).unwrap();
    assert_eq!(
        sorted_backlinks(&next.value.broken_backlinks),
        [(OTHER, "ddb/20260101000004.md")]
    );
    assert_backlink_warnings(&next.warnings, &next.value.broken_backlinks);
}

#[test]
fn clean_delete_reports_nothing_and_removes_only_the_named_doogat() {
    let (_tmp, svc) = linked_service();

    // OTHER has an outgoing link but no incoming one.
    let output = svc.delete(delete_cmd(OTHER, None)).unwrap();

    assert!(output.value.broken_backlinks.is_empty());
    assert!(output.warnings.is_empty(), "got: {:?}", output.warnings);
    assert!(svc.repo.read_file("ddb/20260101000004.md").is_err());
    assert!(svc.index.resolve_path(OTHER).is_err());
    assert!(svc.read(read_cmd(OTHER)).is_err());
    for id in [TARGET, NEAR_MISS, SOURCE_A, SOURCE_B] {
        assert!(svc.repo.read_file(&format!("ddb/{id}.md")).is_ok(), "{id}");
        assert!(svc.index.resolve_path(id).is_ok(), "{id}");
    }
}

#[test]
fn delete_cascades_to_children_and_typed_rows_in_one_commit() {
    let (_tmp, mut svc) = fresh();
    let (parent, child) = pair(&mut svc);
    let parent_path = svc.index.resolve_path(&parent).unwrap();
    let child_path = svc.index.resolve_path(&child).unwrap();
    let before = svc.repo.head_oid().unwrap();

    svc.delete(delete_cmd(&parent, None)).unwrap();

    for (id, path) in [(&parent, &parent_path), (&child, &child_path)] {
        assert!(svc.index.resolve_path(id).is_err(), "{path} still indexed");
        assert!(svc.repo.read_file(path).is_err(), "{path} still in git");
    }
    for table in ["parent", "child", "child_parent"] {
        assert_eq!(count(&svc, table), 0, "{table} kept a row");
    }
    let head = svc.repo.repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.parent_id(0).unwrap().to_string(), before.0);
}

#[test]
fn delete_removes_exactly_the_deleted_ids_from_the_mirror() {
    let (tmp, mut svc) = fresh();
    let (parent, child) = pair(&mut svc);
    insert(&mut svc, "INSERT INTO parent (name) VALUES ('survivor')");
    let mirror = Arc::new(RecordingMirror::default());
    let svc = DoogatService::from_parts(
        svc.repo,
        svc.index,
        Box::new(Arc::clone(&mirror)),
        tmp.path().to_path_buf(),
    );

    svc.delete(delete_cmd(&parent, None)).unwrap();

    let mut removed = mirror.removed.lock().unwrap().clone();
    removed.sort_unstable();
    let mut deleted = vec![parent, child];
    deleted.sort_unstable();
    assert_eq!(removed, deleted);
}

#[test]
fn delete_refused_by_a_restricting_reference_changes_nothing() {
    let (_tmp, mut svc) = fresh();
    let (parent, child) = pair(&mut svc);
    svc.execute_sql(
        "CREATE TABLE blocker (name TEXT, child VARCHAR(255) NOT NULL REFERENCES child(id))",
    )
    .unwrap();
    let blocker = insert(
        &mut svc,
        &format!("INSERT INTO blocker (name, child) VALUES ('blocker', '{child}')"),
    );
    let before = svc.repo.head_oid().unwrap();

    // `child` is protected directly, `parent` through the cascade to `child`.
    for refused in [&child, &parent] {
        let result = svc.delete(delete_cmd(refused, Some("must not be committed")));
        assert!(matches!(
            result,
            Err(DoogatError::Structured {
                code: codes::REFERENCES_VIOLATION,
                ..
            })
        ));
        assert_eq!(svc.repo.head_oid().unwrap(), before);
        for id in [&parent, &child, &blocker] {
            let path = svc.index.resolve_path(id).unwrap();
            assert!(svc.repo.read_file(&path).is_ok(), "{path} was removed");
        }
        for table in ["parent", "child", "blocker"] {
            assert_eq!(count(&svc, table), 1, "{table} changed during refusal");
        }
    }
}

#[test]
fn delete_puts_one_reindex_warning_before_the_backlink_warnings() {
    let (_tmp, svc) = linked_service();
    for path in ["ddb/20260102000000.md", "ddb/20260102000001.md"] {
        svc.repo
            .commit_file(
                path,
                "---\ntitle: [unclosed\n---\nbody",
                "import malformed file",
            )
            .unwrap();
    }

    let output = svc.delete(delete_cmd(TARGET, None)).unwrap();

    assert_eq!(output.value.broken_backlinks.len(), 2);
    let (first, rest) = output.warnings.split_first().unwrap();
    assert_eq!(first.code, REINDEX_SKIPPED_FILES);
    assert!(
        ["ddb/20260102000000.md", "ddb/20260102000001.md"]
            .iter()
            .any(|path| first.message.contains(path)),
        "no skipped file is named: {}",
        first.message
    );
    assert_backlink_warnings(rest, &output.value.broken_backlinks);

    // Nothing is stale now, so the next delete has no skipped file to report.
    let next = svc.delete(delete_cmd(OTHER, None)).unwrap();
    assert!(next.warnings.is_empty(), "got: {:?}", next.warnings);
}

#[test]
fn delete_commits_with_the_given_message_or_a_default_that_names_the_id() {
    let (_tmp, svc) = linked_service();

    for (id, message, expected) in [
        (OTHER, None, "delete doogat 20260101000004"),
        (SOURCE_A, Some("retire source a"), "retire source a"),
        (SOURCE_B, None, "delete doogat 20260101000003"),
        (TARGET, Some("drop the old target"), "drop the old target"),
    ] {
        svc.delete(delete_cmd(id, message)).unwrap();
        assert_eq!(last_commit_message(&svc), expected);
    }
}

#[test]
fn delete_with_a_custom_message_still_reports_every_broken_backlink() {
    let (_tmp, svc) = linked_service();

    let output = svc
        .delete(delete_cmd(TARGET, Some("drop the old target")))
        .unwrap();

    assert_eq!(last_commit_message(&svc), "drop the old target");
    assert_eq!(
        sorted_backlinks(&output.value.broken_backlinks),
        [
            (SOURCE_A, "ddb/20260101000002.md"),
            (SOURCE_B, "ddb/20260101000003.md"),
        ]
    );
    assert_backlink_warnings(&output.warnings, &output.value.broken_backlinks);
}

#[test]
fn delete_of_a_missing_id_is_an_error_and_makes_no_commit() {
    let (_tmp, svc) = linked_service();
    let head = svc.repo.head_oid().unwrap().0;

    for message in [None, Some("must not be committed")] {
        assert_not_found(svc.delete(delete_cmd(MISSING, message)), MISSING);
        assert_eq!(svc.repo.head_oid().unwrap().0, head);
    }
}

#[test]
fn read_returns_the_requested_doogat_and_an_error_for_a_missing_id() {
    let (_tmp, svc) = linked_service();

    for (id, title, body) in [
        (TARGET, "Target", "Target body"),
        (NEAR_MISS, "Near Miss", "Near miss body"),
    ] {
        let output = svc.read(read_cmd(id)).unwrap();
        assert_eq!(output.value.raw_content, doc(id, title, body));
        assert_eq!(output.value.doogat.meta.title.as_deref(), Some(title));
        let updated_at = svc.index.lookup_updated_at(id).unwrap();
        assert!(updated_at.is_some(), "{id} has no index timestamp");
        assert_eq!(output.value.doogat.updated_at, updated_at);
        assert!(output.warnings.is_empty(), "got: {:?}", output.warnings);
    }

    assert_not_found(svc.read(read_cmd(MISSING)), MISSING);
}

// ── broken backlinks: only survivors that still link to a removed doogat ────

/// Commits an untyped doogat for each `(id, body)` pair, then reindexes.
fn seed(svc: &DoogatService, docs: &[(&str, String)]) {
    for (id, body) in docs {
        svc.repo
            .commit_file(&format!("ddb/{id}.md"), &doc(id, "Seeded", body), "seed")
            .unwrap();
    }
    svc.reindex().unwrap();
}

/// Deletes `id` and expects exactly `sources`, sorted by id, in entries and warnings.
fn assert_delete_reports(svc: &DoogatService, id: &str, sources: &[&str]) {
    let output = svc.delete(delete_cmd(id, None)).unwrap();
    let paths: Vec<_> = sources.iter().map(|s| format!("ddb/{s}.md")).collect();
    let expected: Vec<_> = sources
        .iter()
        .copied()
        .zip(paths.iter().map(String::as_str))
        .collect();
    assert_eq!(sorted_backlinks(&output.value.broken_backlinks), expected);
    assert_backlink_warnings(&output.warnings, &output.value.broken_backlinks);
}

#[test]
fn delete_does_not_report_a_child_that_the_cascade_removes() {
    let (_tmp, mut svc) = fresh();
    let (parent, _child) = pair(&mut svc);
    seed(&svc, &[(SOURCE_A, format!("See [[{parent}]]"))]);

    assert_delete_reports(&svc, &parent, &[SOURCE_A]);
}

#[test]
fn delete_does_not_report_a_survivor_whose_reference_line_it_strips() {
    let (_tmp, mut svc) = fresh();
    svc.execute_sql("CREATE TABLE parent (name TEXT)").unwrap();
    svc.execute_sql("CREATE TABLE survivor (name TEXT, parent VARCHAR(255) REFERENCES parent(id))")
        .unwrap();
    let parent = insert(&mut svc, "INSERT INTO parent (name) VALUES ('parent')");
    let stripped = insert(
        &mut svc,
        &format!("INSERT INTO survivor (name, parent) VALUES ('survivor', '{parent}')"),
    );
    let path = svc.index.resolve_path(&stripped).unwrap();
    seed(&svc, &[(SOURCE_A, format!("See [[{parent}]]"))]);

    assert_delete_reports(&svc, &parent, &[SOURCE_A]);

    let content = svc.repo.read_file(&path).unwrap();
    assert!(!content.contains(&parent), "link survived: {content}");
}

#[test]
fn delete_reports_survivors_that_link_only_to_a_cascade_deleted_descendant() {
    let (_tmp, mut svc) = fresh();
    let (parent, child) = pair(&mut svc);
    let child_path = svc.index.resolve_path(&child).unwrap();
    seed(
        &svc,
        &[
            (SOURCE_A, format!("See [[{child}]]")),
            (SOURCE_B, format!("See [[{child_path}]]")),
        ],
    );

    let mut broken = svc.delete_doogat(&parent, "delete parent").unwrap();

    broken.sort_unstable();
    let expected = [SOURCE_A, SOURCE_B].map(|s| (s.to_string(), format!("ddb/{s}.md")));
    assert_eq!(broken, expected);
}

#[test]
fn delete_reports_body_links_in_exact_repo_path_form() {
    let (_tmp, svc) = fresh();
    seed(
        &svc,
        &[
            (TARGET, "Target body".to_string()),
            (NEAR_MISS, "Near miss body".to_string()),
            (SOURCE_A, format!("See [[ddb/{TARGET}.md]]")),
            (SOURCE_B, format!("Also [[ddb/{TARGET}.md]]")),
            // Neither of these is the repo path of TARGET.
            (
                OTHER,
                format!("[[ddb/{NEAR_MISS}.md]] [[old/ddb/{TARGET}.md]]"),
            ),
        ],
    );

    assert_delete_reports(&svc, TARGET, &[SOURCE_A, SOURCE_B]);
}

#[test]
fn delete_reports_a_source_once_however_many_links_it_has_to_removed_doogats() {
    let (_tmp, mut svc) = fresh();
    let (parent, child) = pair(&mut svc);
    let parent_path = svc.index.resolve_path(&parent).unwrap();
    let child_path = svc.index.resolve_path(&child).unwrap();
    seed(
        &svc,
        &[
            (SOURCE_A, format!("[[{parent}]] [[{child}]]")),
            (SOURCE_B, format!("[[{parent}]] [[{parent_path}]]")),
            (OTHER, format!("[[{child}]] [[{child_path}]]")),
        ],
    );

    assert_delete_reports(&svc, &parent, &[SOURCE_A, SOURCE_B, OTHER]);
}
