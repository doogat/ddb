//! PRD 00252: adding and dropping `unique_together` on a type that has data.

use tempfile::TempDir;

use super::DoogatService;
use crate::app_contract::ApplySchemaCommand;
use crate::error::{codes, DoogatError, Result};
use crate::sql_engine::SqlResult;

const WIDGET: &str = "\
types:
  - name: widget
    columns:
      - { name: label, data_type: VARCHAR(255), zone: frontmatter }
";

const WIDGET_UNIQUE_CODE: &str = "\
types:
  - name: widget
    columns:
      - { name: label, data_type: VARCHAR(255), zone: frontmatter }
      - { name: code, data_type: VARCHAR(255), zone: frontmatter }
    unique_together: [[code]]
";

const WIDGET_UNIQUE_DEFAULTED_CODE: &str = r#"
types:
  - name: widget
    columns:
      - { name: label, data_type: VARCHAR(255), zone: frontmatter }
      - { name: code, data_type: VARCHAR(255), zone: frontmatter, default_value: "'x'" }
    unique_together: [[code]]
"#;

fn apply(svc: &mut DoogatService, doc: &str) -> Result<()> {
    svc.apply_schema(ApplySchemaCommand {
        schema_doc: doc.to_string(),
        dry_run: false,
        allow_destructive: false,
    })
    .map(|_| ())
}

fn insert(svc: &mut DoogatService, sql: &str) -> String {
    match svc.execute_sql(sql).unwrap() {
        SqlResult::Ok(id) => id,
        other => panic!("expected an inserted id, got: {other:?}"),
    }
}

fn select(svc: &mut DoogatService, sql: &str) -> Vec<Vec<String>> {
    match svc.execute_sql(sql).unwrap() {
        SqlResult::Rows { rows, .. } => rows,
        other => panic!("expected Rows from a SELECT, got: {other:?}"),
    }
}

fn unique_together(svc: &mut DoogatService) -> Option<Vec<Vec<String>>> {
    svc.describe_type("widget")
        .unwrap()
        .expect("widget must exist")
        .unique_together
}

/// Type `widget` with one row per label.
fn widget_with_labels(labels: &[&str]) -> (TempDir, DoogatService, Vec<String>) {
    let tmp = TempDir::new().unwrap();
    let mut svc = DoogatService::init(tmp.path()).unwrap();
    svc.reindex().unwrap();
    apply(&mut svc, WIDGET).unwrap();
    let ids = labels
        .iter()
        .map(|label| {
            insert(
                &mut svc,
                &format!("INSERT INTO widget (label) VALUES ('{label}')"),
            )
        })
        .collect();
    (tmp, svc, ids)
}

/// Two widgets whose files carry the same undeclared `code` key. The index is
/// fresh before the raw commits and is not rebuilt after them: a full rebuild
/// would infer the key into the live table and hide the finding.
fn widgets_with_undeclared_duplicate_code() -> (TempDir, DoogatService) {
    let (tmp, svc, ids) = widget_with_labels(&["one", "two"]);
    svc.ensure_fresh().unwrap();
    for id in ids {
        let path = format!("ddb/{id}.md");
        let old = svc.repo.read_file(&path).unwrap();
        let new = old.replacen("type: widget\n", "type: widget\ncode: dup\n", 1);
        assert_ne!(old, new, "the file must have a `type: widget` line: {old}");
        svc.repo.commit_file(&path, &new, "add code").unwrap();
    }
    (tmp, svc)
}

#[test]
#[ignore = "PRD 00252: the duplicate check misses keys held only in frontmatter; enabled by the fix"]
fn add_unique_rejects_duplicates_held_only_in_frontmatter() {
    let (_tmp, mut svc) = widgets_with_undeclared_duplicate_code();

    let err = apply(&mut svc, WIDGET_UNIQUE_CODE)
        .expect_err("expected an error: both files hold code: dup");

    assert!(err.to_string().contains("duplicate"), "{err}");
}

/// Existing rows hold NULL in a new column, not its default, so the apply
/// succeeds. Only later rows that take the default can be duplicates.
#[test]
fn add_unique_over_defaulted_new_column_rejects_duplicates() {
    let (_tmp, mut svc, _) = widget_with_labels(&["one", "two"]);

    apply(&mut svc, WIDGET_UNIQUE_DEFAULTED_CODE).unwrap();

    assert_eq!(
        select(
            &mut svc,
            "SELECT label FROM widget WHERE code IS NULL ORDER BY id"
        ),
        vec![vec!["one".to_string()], vec!["two".to_string()]]
    );
    insert(&mut svc, "INSERT INTO widget (label) VALUES ('three')");
    svc.execute_sql("INSERT INTO widget (label) VALUES ('four')")
        .expect_err("the second row with the default must be rejected");
}

#[test]
#[ignore = "PRD 00252: an add over frontmatter duplicates is committed; enabled by the fix"]
fn failed_add_unique_leaves_head_and_typedef_unchanged() {
    let (_tmp, mut svc) = widgets_with_undeclared_duplicate_code();
    let before = svc.repo.head_oid().unwrap();

    apply(&mut svc, WIDGET_UNIQUE_CODE).expect_err("expected an error: both files hold code: dup");

    assert_eq!(svc.repo.head_oid().unwrap(), before);
    assert_eq!(unique_together(&mut svc), None);
}

/// In one transaction: rename `b` to `c`, rename `a` to `b`, add a constraint
/// on the new `b`. Rows are `(a, b)`. Returns the result of the add: a commit
/// after a successful add must succeed.
fn add_unique_after_renames(rows: [(&str, &str); 2]) -> Result<()> {
    let tmp = TempDir::new().unwrap();
    let mut svc = DoogatService::init(tmp.path()).unwrap();
    svc.reindex().unwrap();
    svc.execute_sql("CREATE TABLE widget (a VARCHAR(255), b VARCHAR(255))")
        .unwrap();
    for (a, b) in rows {
        insert(
            &mut svc,
            &format!("INSERT INTO widget (a, b) VALUES ('{a}', '{b}')"),
        );
    }
    svc.begin_transaction().unwrap();
    svc.execute_sql("ALTER TABLE widget RENAME COLUMN b TO c")
        .unwrap();
    svc.execute_sql("ALTER TABLE widget RENAME COLUMN a TO b")
        .unwrap();
    svc.execute_sql("ALTER TABLE widget ADD UNIQUE (b)")?;
    svc.commit_transaction()
        .expect("the add accepted the data, so the commit must too");
    Ok(())
}

#[test]
#[ignore = "PRD 00252: the duplicate check reads the wrong column after chained renames; enabled by the fix"]
fn add_unique_after_chained_renames_checks_the_renamed_data() {
    let duplicates_in_old_a = add_unique_after_renames([("dup", "1"), ("dup", "2")]);
    let duplicates_in_old_b = add_unique_after_renames([("1", "dup"), ("2", "dup")]);

    let results = format!("old a: {duplicates_in_old_a:?}; old b: {duplicates_in_old_b:?}");
    let err = duplicates_in_old_a.expect_err(&format!("expected an error for old a; {results}"));
    assert!(err.to_string().contains("duplicate"), "{results}");
    assert!(duplicates_in_old_b.is_ok(), "{results}");
}

#[test]
fn raw_add_unique_reports_unique_violation() {
    let (_tmp, mut svc, _) = widget_with_labels(&["dup", "dup"]);

    let err = svc
        .execute_sql("ALTER TABLE widget ADD UNIQUE (label)")
        .expect_err("expected an error: both rows hold label dup");

    match err {
        DoogatError::Structured { code, .. } => assert_eq!(code, codes::UNIQUE_VIOLATION),
        other => panic!("expected Structured UNIQUE_VIOLATION, got: {other:?}"),
    }
}

#[test]
fn raw_drop_unique_lifts_enforcement() {
    let (_tmp, mut svc, _) = widget_with_labels(&["dup"]);
    let duplicate = "INSERT INTO widget (label) VALUES ('dup')";
    svc.execute_sql("ALTER TABLE widget ADD UNIQUE (label)")
        .unwrap();
    svc.execute_sql(duplicate)
        .expect_err("the constraint must reject the duplicate before the drop");

    svc.execute_sql("ALTER TABLE widget DROP UNIQUE (label)")
        .unwrap();

    insert(&mut svc, duplicate);
    assert_eq!(unique_together(&mut svc), None);
    assert_eq!(
        select(&mut svc, "SELECT label FROM widget"),
        vec![vec!["dup".to_string()]; 2]
    );
}

#[test]
#[ignore = "PRD 00252: the commit accepts a buffered duplicate; enabled by the fix"]
fn add_unique_then_duplicate_insert_in_one_transaction_fails_at_commit() {
    let (_tmp, mut svc, _) = widget_with_labels(&["dup"]);
    let before = svc.repo.head_oid().unwrap();
    svc.begin_transaction().unwrap();
    svc.execute_sql("ALTER TABLE widget ADD UNIQUE (label)")
        .unwrap();
    insert(&mut svc, "INSERT INTO widget (label) VALUES ('dup')");

    // `commit_transaction`, not `execute_sql("COMMIT")`: only the first drops
    // the buffer and rolls back when the commit fails.
    let err = svc
        .commit_transaction()
        .expect_err("expected an error: the transaction holds a duplicate label");

    assert!(err.to_string().contains("duplicate"), "{err}");
    assert_eq!(svc.repo.head_oid().unwrap(), before);
    assert_eq!(unique_together(&mut svc), None);
}
