//! Tier 1 tests for `DoogatDriver::read_doogat` / `delete_doogat` and their
//! result records `ReadResultRecord` / `DeleteResultRecord` (PRD 00175).

use super::{commit_doogat, fresh_driver, git_stdout, head_at, POISON_DOOGAT_UNCLOSED_BRACKET};
use crate::app_contract::{AppOutput, AppWarning, BrokenBacklink, DeleteResult, ReadResult};
use crate::error::codes::REFERENCES_VIOLATION;
use crate::ffi::records::{
    BrokenBacklinkRecord, DdbError, DeleteResultRecord, ReadResultRecord, SchemaWarningRecord,
};
use crate::ffi::DoogatDriver;

const TARGET_ID: &str = "20260201000001";
/// Shares every digit but the last with `TARGET_ID`.
const NEIGHBOUR_ID: &str = "20260201000002";
const SOURCE_A_ID: &str = "20260202000001";
const SOURCE_B_ID: &str = "20260202000002";
const TYPEDEF_ID: &str = "20260204000001";
const POISON_PATH: &str = "ddb/20260203000001.md";

fn path_of(id: &str) -> String {
    format!("ddb/{id}.md")
}

fn doogat(id: &str, title: &str, body: &str) -> String {
    format!("---\nid: {id}\ntitle: {title}\n---\n{body}\n")
}

fn commit(driver: &DoogatDriver, id: &str, title: &str, body: &str) {
    commit_doogat(driver, &path_of(id), &doogat(id, title, body));
}

fn sorted_paths(driver: &DoogatDriver) -> Vec<String> {
    let mut paths = driver.list_doogats().expect("listing doogats must succeed");
    paths.sort();
    paths
}

fn warning_pairs(warnings: &[SchemaWarningRecord]) -> Vec<(&str, &str)> {
    warnings
        .iter()
        .map(|w| (w.code.as_str(), w.message.as_str()))
        .collect()
}

fn backlink_pairs(backlinks: &[BrokenBacklinkRecord]) -> Vec<(&str, &str)> {
    backlinks
        .iter()
        .map(|b| (b.source_id.as_str(), b.source_path.as_str()))
        .collect()
}

/// `warnings` must hold one BROKEN_BACKLINK entry per backlink, in the same order.
fn assert_warnings_match_backlinks(
    warnings: &[SchemaWarningRecord],
    backlinks: &[BrokenBacklinkRecord],
) {
    let messages: Vec<String> = backlinks
        .iter()
        .map(|b| {
            format!(
                "{} ({}) still references the deleted doogat",
                b.source_id, b.source_path
            )
        })
        .collect();
    let expected: Vec<(&str, &str)> = messages
        .iter()
        .map(|m| ("BROKEN_BACKLINK", m.as_str()))
        .collect();
    assert_eq!(warning_pairs(warnings), expected);
}

/// `TARGET_ID` with two inbound links, plus a neighbour that must not count as
/// one: it links to itself and names the target only in plain text.
fn commit_linked_doogats(driver: &DoogatDriver) {
    commit(driver, TARGET_ID, "Target", "Target body");
    commit(
        driver,
        NEIGHBOUR_ID,
        "Neighbour",
        &format!("Plain {TARGET_ID}, link [[{NEIGHBOUR_ID}]]"),
    );
    commit(
        driver,
        SOURCE_A_ID,
        "Source A",
        &format!("See [[{TARGET_ID}]]"),
    );
    commit(
        driver,
        SOURCE_B_ID,
        "Source B",
        &format!("Also [[{TARGET_ID}]]"),
    );
}

fn assert_both_sources_reported(backlinks: &[BrokenBacklinkRecord]) {
    let (path_a, path_b) = (path_of(SOURCE_A_ID), path_of(SOURCE_B_ID));
    let mut pairs = backlink_pairs(backlinks);
    pairs.sort();
    assert_eq!(
        pairs,
        vec![
            (SOURCE_A_ID, path_a.as_str()),
            (SOURCE_B_ID, path_b.as_str())
        ],
        "exactly the doogats that link to the deleted one must be reported"
    );
}

fn assert_not_found_names(err: &DdbError, id: &str) {
    assert!(
        matches!(err, DdbError::NotFound { msg } if msg.contains(id)),
        "expected NotFound naming {id}, got {err:?}"
    );
}

/// `warnings` must hold only the reindex warning, and it must name `POISON_PATH`.
fn assert_only_the_poison_file_warning(warnings: &[SchemaWarningRecord]) {
    assert_eq!(warnings.len(), 1, "got {warnings:?}");
    assert_eq!(warnings[0].code, "REINDEX_SKIPPED_FILES");
    assert!(
        warnings[0].message.contains(POISON_PATH),
        "the warning must name the skipped file, got {:?}",
        warnings[0].message
    );
}

/// Runs one INSERT and returns the id of the new doogat.
fn insert(driver: &DoogatDriver, sql: &str) -> String {
    driver.execute_sql(sql.to_string()).unwrap().message
}

/// One `parent` row and one row of `table` that references it. `on_delete` is
/// the clause of the reference. Returns the ids of the parent and of the referrer.
fn insert_referenced_parent(
    driver: &DoogatDriver,
    table: &str,
    on_delete: &str,
) -> (String, String) {
    driver.reindex().unwrap();
    driver
        .execute_sql("CREATE TABLE parent (name TEXT)".to_string())
        .unwrap();
    driver
        .execute_sql(format!(
            "CREATE TABLE {table} (name TEXT, \
             parent VARCHAR(255) NOT NULL REFERENCES parent(id){on_delete})"
        ))
        .unwrap();
    let parent_id = insert(driver, "INSERT INTO parent (name) VALUES ('parent')");
    let referrer_id = insert(
        driver,
        &format!("INSERT INTO {table} (name, parent) VALUES ('{table}', '{parent_id}')"),
    );
    (parent_id, referrer_id)
}

// --- from_output conversions ---

fn app_warning(code: &'static str, message: &str) -> AppWarning {
    AppWarning {
        code,
        message: message.into(),
    }
}

fn read_output(raw: &str, warnings: Vec<AppWarning>) -> AppOutput<ReadResult> {
    let parsed_from = doogat(TARGET_ID, "Parsed", "Parsed body");
    AppOutput {
        value: ReadResult {
            doogat: crate::parser::parse(&parsed_from, &path_of(TARGET_ID)).unwrap(),
            raw_content: raw.to_string(),
        },
        warnings,
    }
}

#[test]
fn read_record_copies_raw_content_and_keeps_warning_order() {
    let record = ReadResultRecord::from_output(read_output(
        "raw bytes, not the parsed doogat\r\n\n",
        vec![
            app_warning("Z_FIRST", "zulu"),
            app_warning("A_SECOND", "alpha"),
            app_warning("M_THIRD", "mike"),
        ],
    ));

    assert_eq!(record.content, "raw bytes, not the parsed doogat\r\n\n");
    assert_eq!(
        warning_pairs(&record.warnings),
        vec![
            ("Z_FIRST", "zulu"),
            ("A_SECOND", "alpha"),
            ("M_THIRD", "mike")
        ]
    );
}

#[test]
fn read_record_from_empty_output_has_empty_content_and_no_warnings() {
    let record = ReadResultRecord::from_output(read_output("", vec![]));

    assert_eq!(record.content, "");
    assert!(record.warnings.is_empty(), "got {record:?}");
}

#[test]
fn delete_record_copies_backlinks_and_warnings_in_order() {
    let backlink = |id: &str, path: &str| BrokenBacklink {
        source_id: id.into(),
        source_path: path.into(),
    };
    let record = DeleteResultRecord::from_output(AppOutput {
        value: DeleteResult {
            broken_backlinks: vec![
                backlink("30", "ddb/thirty.md"),
                backlink("10", "ddb/ten.md"),
                backlink("20", "ddb/twenty.md"),
            ],
        },
        warnings: vec![
            app_warning("Z_FIRST", "zulu"),
            app_warning("A_SECOND", "alpha"),
        ],
    });

    assert_eq!(
        backlink_pairs(&record.broken_backlinks),
        vec![
            ("30", "ddb/thirty.md"),
            ("10", "ddb/ten.md"),
            ("20", "ddb/twenty.md")
        ]
    );
    // Copied as given, not derived again from the three backlinks.
    assert_eq!(
        warning_pairs(&record.warnings),
        vec![("Z_FIRST", "zulu"), ("A_SECOND", "alpha")]
    );
}

#[test]
fn delete_record_from_empty_output_has_empty_lists() {
    let record = DeleteResultRecord::from_output(AppOutput {
        value: DeleteResult {
            broken_backlinks: vec![],
        },
        warnings: vec![],
    });

    assert!(record.broken_backlinks.is_empty(), "got {record:?}");
    assert!(record.warnings.is_empty(), "got {record:?}");
}

#[test]
fn delete_record_keeps_a_warning_when_there_are_no_backlinks() {
    let record = DeleteResultRecord::from_output(AppOutput {
        value: DeleteResult {
            broken_backlinks: vec![],
        },
        warnings: vec![app_warning("ONLY_ONE", "solo")],
    });

    assert!(record.broken_backlinks.is_empty(), "got {record:?}");
    assert_eq!(warning_pairs(&record.warnings), vec![("ONLY_ONE", "solo")]);
}

// --- read_doogat ---

#[test]
fn read_returns_the_exact_stored_bytes_of_the_named_doogat() {
    let (_tmp, driver) = fresh_driver();
    // Odd spacing, non-ASCII text and line ends that a re-render would change.
    let first = format!("---\ntitle:   \"Spaced\"\nid: {TARGET_ID}\n---\n\n  Žluťoučký  \n\n\n");
    let second = format!("---\nid: {NEIGHBOUR_ID}\ntitle: Neighbour\n---\nNo final newline");
    commit_doogat(&driver, &path_of(TARGET_ID), &first);
    commit_doogat(&driver, &path_of(NEIGHBOUR_ID), &second);
    // A typedef lives in another directory than a plain doogat.
    let typedef = format!(
        "---\nid: {TYPEDEF_ID}\ntitle: note_kind\ntype: _typedef\ncolumns:\n  \
         - name: theme\n    data_type: TEXT\n    zone: frontmatter\n---\n"
    );
    commit_doogat(&driver, &format!("ddb/_typedef/{TYPEDEF_ID}.md"), &typedef);

    for (id, stored) in [
        (TARGET_ID, &first),
        (NEIGHBOUR_ID, &second),
        (TYPEDEF_ID, &typedef),
    ] {
        let result = driver.read_doogat(id.into()).unwrap();
        assert_eq!(&result.content, stored, "content of {id}");
        assert!(
            result.warnings.is_empty(),
            "a healthy repo must give no warnings, got {:?}",
            result.warnings
        );
    }
}

#[test]
fn read_warns_about_a_malformed_file_committed_since_the_last_index() {
    let (_tmp, driver) = fresh_driver();
    commit(&driver, TARGET_ID, "Target", "Target body");
    driver.reindex().unwrap();
    commit_doogat(&driver, POISON_PATH, POISON_DOOGAT_UNCLOSED_BRACKET);

    let result = driver.read_doogat(TARGET_ID.into()).unwrap();

    assert_eq!(result.content, doogat(TARGET_ID, "Target", "Target body"));
    assert_only_the_poison_file_warning(&result.warnings);
}

#[test]
fn read_of_a_doogat_that_became_malformed_since_the_last_index_is_an_error() {
    let (_tmp, driver) = fresh_driver();
    commit(&driver, TARGET_ID, "Target", "Target body");
    driver.reindex().unwrap();
    let path = path_of(TARGET_ID);
    commit_doogat(&driver, &path, POISON_DOOGAT_UNCLOSED_BRACKET);

    let result = driver.read_doogat(TARGET_ID.into());

    assert!(result.is_err(), "got {result:?}");
}

#[test]
fn read_does_not_warn_about_a_malformed_file_already_seen_by_the_last_index() {
    let (_tmp, driver) = fresh_driver();
    commit(&driver, TARGET_ID, "Target", "Target body");
    commit_doogat(&driver, POISON_PATH, POISON_DOOGAT_UNCLOSED_BRACKET);
    driver.reindex().unwrap();

    let result = driver.read_doogat(TARGET_ID.into()).unwrap();

    assert!(result.warnings.is_empty(), "got {:?}", result.warnings);
}

#[test]
fn read_of_a_missing_id_is_an_error() {
    let (_tmp, driver) = fresh_driver();
    commit(&driver, TARGET_ID, "Target", "Target body");

    let err = driver.read_doogat(NEIGHBOUR_ID.into()).unwrap_err();

    assert_not_found_names(&err, NEIGHBOUR_ID);
    assert!(driver.read_doogat(TARGET_ID.into()).is_ok());
}

// --- delete_doogat ---

#[test]
fn delete_reports_each_doogat_that_still_links_to_the_deleted_one() {
    let (_tmp, driver) = fresh_driver();
    commit_linked_doogats(&driver);
    driver.reindex().unwrap();

    let result = driver
        .delete_doogat(TARGET_ID.into(), "drop target".into())
        .unwrap();

    assert_both_sources_reported(&result.broken_backlinks);
    assert_warnings_match_backlinks(&result.warnings, &result.broken_backlinks);
}

#[test]
fn delete_reports_a_link_committed_since_the_last_index() {
    let (_tmp, driver) = fresh_driver();
    commit(&driver, TARGET_ID, "Target", "Target body");
    driver.reindex().unwrap();
    commit(
        &driver,
        SOURCE_A_ID,
        "Source A",
        &format!("See [[{TARGET_ID}]]"),
    );

    let result = driver
        .delete_doogat(TARGET_ID.into(), "drop target".into())
        .unwrap();

    assert_eq!(
        backlink_pairs(&result.broken_backlinks),
        vec![(SOURCE_A_ID, path_of(SOURCE_A_ID).as_str())]
    );
    assert_warnings_match_backlinks(&result.warnings, &result.broken_backlinks);
}

#[test]
fn delete_of_a_parent_with_a_restricting_child_is_refused_without_a_commit() {
    let (tmp, driver) = fresh_driver();
    // No ON DELETE clause means RESTRICT.
    let (parent_id, _) = insert_referenced_parent(&driver, "blocker", "");
    let head_before = head_at(tmp.path());
    let paths_before = sorted_paths(&driver);

    let err = driver
        .delete_doogat(parent_id, "drop parent".into())
        .unwrap_err();

    match &err {
        DdbError::Validation { code, .. }
        | DdbError::SqlEngine { code, .. }
        | DdbError::Conflict { code, .. } => {
            assert_eq!(code.as_deref(), Some(REFERENCES_VIOLATION), "got {err:?}");
        }
        other => panic!("expected a REFERENCES_VIOLATION refusal, got {other:?}"),
    }
    assert_eq!(
        head_at(tmp.path()),
        head_before,
        "a refused delete must not commit"
    );
    assert_eq!(sorted_paths(&driver), paths_before);
}

#[test]
fn delete_of_a_parent_removes_its_cascading_child_in_the_same_commit() {
    let (tmp, driver) = fresh_driver();
    let (parent_id, child_id) = insert_referenced_parent(&driver, "child", " ON DELETE CASCADE");
    let head_before = head_at(tmp.path());
    let paths_before = sorted_paths(&driver);
    let survivors: Vec<String> = paths_before
        .iter()
        .filter(|p| !p.contains(&parent_id) && !p.contains(&child_id))
        .cloned()
        .collect();
    assert_eq!(
        survivors.len() + 2,
        paths_before.len(),
        "setup invalid: parent and child must both be stored, got {paths_before:?}"
    );

    driver
        .delete_doogat(parent_id, "drop parent".into())
        .unwrap();

    assert_eq!(sorted_paths(&driver), survivors);
    let parent_commit = git_stdout(tmp.path(), &["rev-parse", "HEAD^"]);
    assert_eq!(
        parent_commit.trim(),
        head_before,
        "parent and child must go in one commit"
    );
}

#[test]
fn clean_delete_returns_empty_lists_and_removes_only_the_named_doogat() {
    let (_tmp, driver) = fresh_driver();
    commit(&driver, TARGET_ID, "Target", "Target body");
    commit(&driver, NEIGHBOUR_ID, "Neighbour", "Neighbour body");
    // Links to the neighbour of the deleted doogat, so nothing breaks.
    commit(
        &driver,
        SOURCE_A_ID,
        "Source A",
        &format!("See [[{NEIGHBOUR_ID}]]"),
    );
    driver.reindex().unwrap();

    let result = driver
        .delete_doogat(TARGET_ID.into(), "drop target".into())
        .unwrap();

    assert!(result.broken_backlinks.is_empty(), "got {result:?}");
    assert!(result.warnings.is_empty(), "got {result:?}");
    assert_eq!(
        sorted_paths(&driver),
        vec![path_of(NEIGHBOUR_ID), path_of(SOURCE_A_ID)]
    );
    assert!(driver.read_doogat(TARGET_ID.into()).is_err());
}

#[test]
fn delete_commits_once_with_the_caller_message() {
    let (tmp, driver) = fresh_driver();
    commit(&driver, TARGET_ID, "Target", "Target body");
    commit(&driver, NEIGHBOUR_ID, "Neighbour", "Neighbour body");
    commit(&driver, SOURCE_A_ID, "Source A", "Source body");

    for (id, message) in [
        (TARGET_ID, "retire the target"),
        (NEIGHBOUR_ID, "chore: drop neighbour (obsolete)"),
        (SOURCE_A_ID, "drop target\n\nReason: obsolete"),
    ] {
        let before = head_at(tmp.path());
        driver.delete_doogat(id.into(), message.into()).unwrap();

        let committed = git_stdout(tmp.path(), &["log", "-1", "--format=%B"]);
        assert!(
            committed.starts_with(&format!("{message}\n\nHLC: ")),
            "the commit of {id} must carry {message:?}, got {committed:?}"
        );
        let parent = git_stdout(tmp.path(), &["rev-parse", "HEAD^"]);
        assert_eq!(parent.trim(), before, "a delete must make one commit");
    }
}

#[test]
fn delete_of_a_missing_id_is_an_error_and_makes_no_commit() {
    let (tmp, driver) = fresh_driver();
    commit(&driver, TARGET_ID, "Target", "Target body");
    let before = head_at(tmp.path());

    let err = driver
        .delete_doogat(NEIGHBOUR_ID.into(), "drop nothing".into())
        .unwrap_err();

    assert_not_found_names(&err, NEIGHBOUR_ID);
    assert_eq!(
        head_at(tmp.path()),
        before,
        "a failed delete must not commit"
    );
    assert_eq!(sorted_paths(&driver), vec![path_of(TARGET_ID)]);
}

#[test]
fn delete_keeps_the_reindex_warning_when_no_backlink_breaks() {
    let (_tmp, driver) = fresh_driver();
    commit(&driver, TARGET_ID, "Target", "Target body");
    driver.reindex().unwrap();
    commit_doogat(&driver, POISON_PATH, POISON_DOOGAT_UNCLOSED_BRACKET);

    let result = driver
        .delete_doogat(TARGET_ID.into(), "drop target".into())
        .unwrap();

    assert!(result.broken_backlinks.is_empty(), "got {result:?}");
    assert_only_the_poison_file_warning(&result.warnings);
}

#[test]
fn delete_puts_the_reindex_warning_before_the_backlink_warnings() {
    let (_tmp, driver) = fresh_driver();
    commit_linked_doogats(&driver);
    driver.reindex().unwrap();
    commit_doogat(&driver, POISON_PATH, POISON_DOOGAT_UNCLOSED_BRACKET);

    let result = driver
        .delete_doogat(TARGET_ID.into(), "drop target".into())
        .unwrap();

    assert_both_sources_reported(&result.broken_backlinks);
    let (reindex, backlink_warnings) = result
        .warnings
        .split_first()
        .expect("the delete must surface warnings");
    assert_eq!(reindex.code, "REINDEX_SKIPPED_FILES");
    assert!(
        reindex.message.contains(POISON_PATH),
        "the first warning must name the skipped file, got {:?}",
        reindex.message
    );
    assert_warnings_match_backlinks(backlink_warnings, &result.broken_backlinks);
}
