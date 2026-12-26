//! PRD 00252: adding and dropping `unique_together` on a type that has data.

mod transaction;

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

/// Id for a document that a test copies with raw git: minting one costs a second.
const COPY_ID: &str = "20200101000000";

fn fresh_service() -> (TempDir, DoogatService) {
    let tmp = TempDir::new().unwrap();
    let svc = DoogatService::init(tmp.path()).unwrap();
    svc.reindex().unwrap();
    (tmp, svc)
}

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

/// Asserts that `err` is a structured `UNIQUE_VIOLATION`. Returns its message.
fn unique_violation(err: DoogatError) -> String {
    match err {
        DoogatError::Structured { code, message, .. } => {
            assert_eq!(code, codes::UNIQUE_VIOLATION, "{message}");
            message
        }
        other => panic!("expected Structured UNIQUE_VIOLATION, got: {other:?}"),
    }
}

fn rejected_add(cols: &str, groups: usize) -> String {
    format!(
        "cannot add unique constraint ({cols}) on widget: {groups} duplicate group(s) exist; \
         remove duplicates and retry"
    )
}

fn read_doc(svc: &DoogatService, id: &str) -> String {
    svc.repo.read_file(&format!("ddb/{id}.md")).unwrap()
}

/// Commits widget file `text` to `path` with raw git, with the frontmatter
/// lines `keys` added. The index does not see the commit.
fn commit_doc(svc: &DoogatService, path: &str, text: &str, keys: &str) {
    let type_line = "type: widget\n";
    assert!(text.contains(type_line), "no `type: widget` line: {text}");
    let new = text.replacen(type_line, &format!("{type_line}{keys}"), 1);
    svc.repo.commit_file(path, &new, "raw commit").unwrap();
}

/// Type `widget` with one row per label.
fn widget_with_labels(labels: &[&str]) -> (TempDir, DoogatService, Vec<String>) {
    let (tmp, mut svc) = fresh_service();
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
        let text = read_doc(&svc, &id);
        commit_doc(&svc, &format!("ddb/{id}.md"), &text, "code: dup\n");
    }
    (tmp, svc)
}

/// Type `widget` with `columns` and one raw file per entry of `rows` (its
/// frontmatter lines). The one inserted row is the template: it holds NULL in
/// all of `columns`.
fn widget_with_raw_rows(columns: &str, rows: &[&str]) -> (TempDir, DoogatService) {
    let (tmp, mut svc) = fresh_service();
    svc.execute_sql(&format!(
        "CREATE TABLE widget (label VARCHAR(255), {columns})"
    ))
    .unwrap();
    let id = insert(&mut svc, "INSERT INTO widget (label) VALUES ('template')");
    let text = read_doc(&svc, &id);
    for (n, keys) in rows.iter().enumerate() {
        let copy_id = format!("202001010000{n:02}");
        let path = format!("ddb/{copy_id}.md");
        commit_doc(&svc, &path, &text.replace(&id, &copy_id), keys);
    }
    (tmp, svc)
}

fn add_unique(svc: &mut DoogatService, cols: &str) -> Result<SqlResult> {
    svc.execute_sql(&format!("ALTER TABLE widget ADD UNIQUE ({cols})"))
}

/// Asserts that the add succeeds and that all `rows` widgets are still there.
fn assert_add_accepted(svc: &mut DoogatService, cols: &str, rows: usize) {
    let result = add_unique(svc, cols);
    assert!(result.is_ok(), "{cols}: {result:?}");
    assert_eq!(select(svc, "SELECT id FROM widget").len(), rows, "{cols}");
}

#[test]
fn add_unique_rejects_duplicates_held_only_in_frontmatter() {
    let (_tmp, mut svc) = widgets_with_undeclared_duplicate_code();

    let err = apply(&mut svc, WIDGET_UNIQUE_CODE)
        .expect_err("expected an error: both files hold code: dup");

    // `apply_schema` wraps the error of the failed statement in its own.
    assert!(err.to_string().contains(&rejected_add("code", 1)), "{err}");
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
    let err = svc
        .execute_sql("INSERT INTO widget (label) VALUES ('four')")
        .expect_err("the second row with the default must be rejected");
    unique_violation(err);
}

#[test]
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
    let (_tmp, mut svc) = fresh_service();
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
fn add_unique_after_chained_renames_checks_the_renamed_data() {
    let duplicates_in_old_a = add_unique_after_renames([("dup", "1"), ("dup", "2")]);
    let duplicates_in_old_b = add_unique_after_renames([("1", "dup"), ("2", "dup")]);

    let results = format!("old a: {duplicates_in_old_a:?}; old b: {duplicates_in_old_b:?}");
    let err = duplicates_in_old_a.expect_err(&format!("expected an error for old a; {results}"));
    assert_eq!(unique_violation(err), rejected_add("b", 1), "{results}");
    assert!(duplicates_in_old_b.is_ok(), "{results}");
}

#[test]
fn raw_add_unique_reports_unique_violation() {
    let (_tmp, mut svc, _) = widget_with_labels(&["dup", "dup"]);

    let err = svc
        .execute_sql("ALTER TABLE widget ADD UNIQUE (label)")
        .expect_err("expected an error: both rows hold label dup");

    assert_eq!(unique_violation(err), rejected_add("label", 1));
}

#[test]
fn add_unique_ignores_equal_values_in_documents_of_another_type() {
    let (_tmp, mut svc, _) = widget_with_labels(&["dup"]);
    svc.execute_sql("CREATE TABLE gadget (label VARCHAR(255))")
        .unwrap();
    insert(&mut svc, "INSERT INTO gadget (label) VALUES ('dup')");

    assert_add_accepted(&mut svc, "label", 1);
}

#[test]
fn raw_drop_unique_lifts_enforcement() {
    let (_tmp, mut svc, _) = widget_with_labels(&["dup"]);
    let duplicate = "INSERT INTO widget (label) VALUES ('dup')";
    svc.execute_sql("ALTER TABLE widget ADD UNIQUE (label)")
        .unwrap();
    let err = svc
        .execute_sql(duplicate)
        .expect_err("the constraint must reject the duplicate before the drop");
    unique_violation(err);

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
fn renaming_a_unique_column_keeps_all_rows_and_the_constraint() {
    let (_tmp, mut svc) = widget_with_raw_rows(
        "code VARCHAR(255), UNIQUE(code)",
        &["code: a\n", "code: b\n", "code: c\n"],
    );

    svc.execute_sql("ALTER TABLE widget RENAME COLUMN code TO sku")
        .unwrap();
    svc.reindex().unwrap();

    assert_eq!(
        select(
            &mut svc,
            "SELECT sku FROM widget WHERE sku IS NOT NULL ORDER BY sku"
        ),
        vec![vec!["a"], vec!["b"], vec!["c"]]
    );
    assert_eq!(
        unique_together(&mut svc),
        Some(vec![vec!["sku".to_string()]])
    );
    let err = svc
        .execute_sql("INSERT INTO widget (sku) VALUES ('a')")
        .expect_err("the constraint must hold under the new name");
    unique_violation(err);
}

#[test]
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

    assert_eq!(unique_violation(err), rejected_add("label", 1));
    assert!(svc.txn.is_none(), "the failed commit must roll back");
    assert_eq!(svc.repo.head_oid().unwrap(), before);
    assert_eq!(unique_together(&mut svc), None);
}

#[test]
fn begin_transaction_makes_a_raw_commit_visible_to_add_unique() {
    let (_tmp, mut svc, ids) = widget_with_labels(&["dup"]);
    svc.ensure_fresh().unwrap();
    let copy = read_doc(&svc, &ids[0]).replace(&ids[0], COPY_ID);
    commit_doc(&svc, &format!("ddb/{COPY_ID}.md"), &copy, "");
    let before = svc.repo.head_oid().unwrap();

    svc.begin_transaction().unwrap();
    let err = svc
        .execute_sql("ALTER TABLE widget ADD UNIQUE (label)")
        .expect_err("expected an error: the raw commit holds a second label dup");

    assert_eq!(unique_violation(err), rejected_add("label", 1));
    assert!(
        svc.txn.is_some(),
        "a failed add must not close the transaction"
    );
    svc.rollback_transaction().unwrap();
    assert_eq!(svc.repo.head_oid().unwrap(), before);
    assert_eq!(unique_together(&mut svc), None);
}

/// Adds a constraint on `label` while a copy of the only widget is in `folder`.
fn add_unique_with_copy_in(folder: &str) -> Result<SqlResult> {
    let (_tmp, mut svc, ids) = widget_with_labels(&["dup"]);
    let copy = read_doc(&svc, &ids[0]).replace(&ids[0], COPY_ID);
    commit_doc(&svc, &format!("ddb/{folder}/{COPY_ID}.md"), &copy, "");
    svc.execute_sql("ALTER TABLE widget ADD UNIQUE (label)")
}

#[test]
fn add_unique_ignores_only_the_conflicts_folder() {
    add_unique_with_copy_in("_conflicts").expect("a conflict copy must not count");

    let err = add_unique_with_copy_in("xconflicts")
        .expect_err("expected an error: ddb/xconflicts/ is a real folder");
    assert_eq!(unique_violation(err), rejected_add("label", 1));
}

#[test]
fn add_unique_exempts_tuples_with_a_null_member() {
    let (_tmp, mut svc) = widget_with_raw_rows(
        "a VARCHAR(255), b VARCHAR(255), empty VARCHAR(255), other VARCHAR(255)",
        &["a: x\nb: y\nother: one\n", "a: x\nb: y\nother: two\n"],
    );

    assert_add_accepted(&mut svc, "a, empty", 3);
    assert_add_accepted(&mut svc, "empty, a", 3);
    assert_add_accepted(&mut svc, "a, other", 3);

    let err = add_unique(&mut svc, "a, b")
        .expect_err("expected an error: the rows are equal in both columns");
    assert_eq!(unique_violation(err), rejected_add("a, b", 1));
}

#[test]
fn add_unique_compares_every_member_of_a_tuple_separately() {
    let (_tmp, mut svc) = widget_with_raw_rows(
        "a VARCHAR(255), b VARCHAR(255), other VARCHAR(255), p VARCHAR(255), q VARCHAR(255)",
        &[
            "a: x\nb: y\nother: one\np: \"x,y\"\nq: \"z\"\n",
            "a: x\nb: y\nother: two\np: \"x\"\nq: \"y,z\"\n",
        ],
    );

    assert_add_accepted(&mut svc, "a, b, other", 3);
    assert_add_accepted(&mut svc, "p, q", 3);

    let err = add_unique(&mut svc, "a, b")
        .expect_err("expected an error: the rows are equal in both columns");
    assert_eq!(unique_violation(err), rejected_add("a, b", 1));
}

/// `title` is a core field, `note` is a body section, `owner` is a reference.
#[test]
fn add_unique_rejects_duplicates_in_title_body_and_reference_columns() {
    let (_tmp, mut svc) = fresh_service();
    svc.execute_sql("CREATE TABLE gadget (label VARCHAR(255))")
        .unwrap();
    let owner = insert(&mut svc, "INSERT INTO gadget (label) VALUES ('owner')");
    svc.execute_sql(
        "CREATE TABLE widget (title VARCHAR(255), note TEXT, \
         owner VARCHAR(255) REFERENCES gadget(id))",
    )
    .unwrap();
    for _ in 0..2 {
        let id = insert(
            &mut svc,
            &format!("INSERT INTO widget (title, note, owner) VALUES ('T', 'N', '{owner}')"),
        );
        let text = read_doc(&svc, &id);
        assert!(text.contains("## note\n\nN\n"), "{text}");
        assert!(text.contains(&format!("- owner:: [[{owner}]]")), "{text}");
    }

    for col in ["title", "note", "owner"] {
        let err = add_unique(&mut svc, col).expect_err(&format!("{col} must hold duplicates"));
        assert_eq!(unique_violation(err), rejected_add(col, 1));
    }
}

#[test]
fn add_unique_compares_values_with_the_column_type() {
    let (_tmp, mut svc) = widget_with_raw_rows(
        "int_same INTEGER, int_diff INTEGER, real_same REAL, real_diff REAL, \
         bool_same BOOLEAN, bool_diff BOOLEAN, text_same VARCHAR(255), text_diff VARCHAR(255), \
         int_word INTEGER, text_case VARCHAR(255)",
        &[
            "int_same: \"1\"\nint_diff: \"1\"\nreal_same: \"1.5\"\nreal_diff: \"1.5\"\n\
             bool_same: true\nbool_diff: true\ntext_same: \"01\"\ntext_diff: \"1\"\n\
             int_word: abc\ntext_case: Dup\n",
            "int_same: \"01\"\nint_diff: \"10\"\nreal_same: \"1.50\"\nreal_diff: \"1.7\"\n\
             bool_same: true\nbool_diff: false\ntext_same: \"01\"\ntext_diff: \"01\"\n\
             int_word: abc\ntext_case: dup\n",
        ],
    );

    for col in [
        "int_same",
        "real_same",
        "bool_same",
        "text_same",
        "int_word",
    ] {
        let err = add_unique(&mut svc, col).expect_err(&format!("{col} must hold duplicates"));
        assert_eq!(unique_violation(err), rejected_add(col, 1));
    }
    for col in [
        "int_diff",
        "real_diff",
        "bool_diff",
        "text_diff",
        "text_case",
    ] {
        assert_add_accepted(&mut svc, col, 3);
    }
}

#[test]
fn add_unique_message_counts_duplicate_groups_not_rows() {
    let rows = ["r", "r", "r", "s", "s", "t"].map(|value| format!("code: {value}\n"));
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let (_tmp, mut svc) = widget_with_raw_rows("code VARCHAR(255)", &rows);

    let err = add_unique(&mut svc, "code").expect_err("expected an error: r and s are duplicated");

    assert!(
        matches!(&err, DoogatError::Structured { context, .. } if context.is_empty()),
        "{err:?}"
    );
    assert_eq!(
        unique_violation(err),
        "cannot add unique constraint (code) on widget: 2 duplicate group(s) exist; \
         remove duplicates and retry"
    );
}

#[test]
fn add_unique_accepts_data_after_a_buffered_delete_of_the_duplicate() {
    let (_tmp, mut svc, ids) = widget_with_labels(&["dup", "dup"]);
    svc.begin_transaction().unwrap();
    svc.execute_sql(&format!("DELETE FROM widget WHERE id = '{}'", ids[0]))
        .unwrap();

    svc.execute_sql("ALTER TABLE widget ADD UNIQUE (label)")
        .expect("the transaction removed the duplicate");
    svc.commit_transaction().unwrap();

    assert_eq!(
        unique_together(&mut svc),
        Some(vec![vec!["label".to_string()]])
    );
    assert_eq!(
        select(&mut svc, "SELECT id FROM widget"),
        vec![vec![ids[1].clone()]]
    );
    let err = svc
        .execute_sql("INSERT INTO widget (label) VALUES ('dup')")
        .expect_err("the committed constraint must reject a second label dup");
    unique_violation(err);
}

#[test]
fn add_unique_rejects_a_buffered_duplicate_and_keeps_the_transaction_open() {
    let (_tmp, mut svc, _) = widget_with_labels(&["dup"]);
    svc.begin_transaction().unwrap();
    insert(&mut svc, "INSERT INTO widget (label) VALUES ('dup')");

    let err = svc
        .execute_sql("ALTER TABLE widget ADD UNIQUE (label)")
        .expect_err("expected an error: the transaction holds a second label dup");

    assert_eq!(unique_violation(err), rejected_add("label", 1));
    assert!(
        svc.txn.is_some(),
        "a failed add must not close the transaction"
    );
    svc.commit_transaction().unwrap();
    assert_eq!(unique_together(&mut svc), None);
    assert_eq!(
        select(&mut svc, "SELECT label FROM widget"),
        vec![vec!["dup".to_string()]; 2]
    );
}
