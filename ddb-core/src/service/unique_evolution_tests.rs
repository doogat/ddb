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

const TABLE_GUARD: &str =
    "cannot rename or drop a table after ADD UNIQUE in the same transaction; commit first";
const RENAME_COLUMN_GUARD: &str =
    "cannot rename a column after ADD UNIQUE on it in the same transaction; commit first";
const DROP_COLUMN_GUARD: &str = "cannot drop a column after ADD UNIQUE on it in the same \
     transaction; drop the constraint or commit first";

fn run(svc: &mut DoogatService, sql: &str) {
    let result = svc.execute_sql(sql);
    assert!(result.is_ok(), "{sql}: {result:?}");
}

/// Asserts that `sql` fails with exactly `message`, commits nothing and keeps
/// the transaction open.
fn assert_refused(svc: &mut DoogatService, sql: &str, message: &str) {
    let before = svc.repo.head_oid().unwrap();
    match svc.execute_sql(sql) {
        Err(DoogatError::SqlEngine(actual)) => assert_eq!(actual, message, "{sql}"),
        other => panic!("{sql}: expected the guard error, got: {other:?}"),
    }
    assert_eq!(svc.repo.head_oid().unwrap(), before, "{sql}");
    assert!(svc.txn.is_some(), "{sql}");
}

/// Empty tables `widget (a, b, ab)` and `gadget (a, b)`.
fn widget_and_gadget() -> (TempDir, DoogatService) {
    let (tmp, mut svc) = fresh_service();
    let widget = "CREATE TABLE widget (a INTEGER, b INTEGER, ab INTEGER)";
    run(&mut svc, widget);
    run(&mut svc, "CREATE TABLE gadget (a INTEGER, b INTEGER)");
    (tmp, svc)
}

fn type_exists(svc: &mut DoogatService, name: &str) -> bool {
    svc.describe_type(name).unwrap().is_some()
}

#[test]
fn table_rename_and_drop_are_refused_after_add_unique_in_the_transaction() {
    let (_tmp, mut svc) = widget_and_gadget();
    let table_ddl = [
        "ALTER TABLE widget RENAME TO thing",
        "DROP TABLE widget",
        "ALTER TABLE gadget RENAME TO thing",
        "DROP TABLE gadget",
    ];
    svc.begin_transaction().unwrap();
    add_unique(&mut svc, "a").unwrap();
    for sql in table_ddl {
        assert_refused(&mut svc, sql, TABLE_GUARD);
    }

    run(&mut svc, "ALTER TABLE widget DROP UNIQUE (a)");
    for sql in table_ddl {
        assert_refused(&mut svc, sql, TABLE_GUARD);
    }

    svc.commit_transaction().unwrap();
    assert!(type_exists(&mut svc, "widget") && type_exists(&mut svc, "gadget"));
    assert!(!type_exists(&mut svc, "thing"));
}

#[test]
fn table_guards_end_with_the_transaction() {
    type End = fn(&mut DoogatService);
    let (_tmp, mut svc) = widget_and_gadget();
    let ends: [(&str, End); 4] = [
        ("a", |svc| run(svc, "COMMIT")),
        ("b", |svc| run(svc, "ROLLBACK")),
        ("b", |svc| svc.commit_transaction().unwrap()),
        ("ab", |svc| svc.rollback_transaction().unwrap()),
    ];
    let mut table = "gadget".to_string();
    for (n, (col, end)) in ends.into_iter().enumerate() {
        svc.begin_transaction().unwrap();
        add_unique(&mut svc, col).unwrap();
        end(&mut svc);

        let renamed = format!("thing{n}");
        svc.begin_transaction().unwrap();
        let rename = format!("ALTER TABLE {table} RENAME TO {renamed}");
        run(&mut svc, &rename);
        svc.commit_transaction().unwrap();
        assert!(type_exists(&mut svc, &renamed), "{renamed}");
        table = renamed;
    }
}

#[test]
fn table_rename_and_drop_work_in_a_transaction_without_add_unique() {
    let (_tmp, mut svc) = widget_and_gadget();
    add_unique(&mut svc, "a").unwrap();

    svc.begin_transaction().unwrap();
    run(&mut svc, "ALTER TABLE gadget RENAME TO thing");
    run(&mut svc, "DROP TABLE widget");
    svc.commit_transaction().unwrap();

    assert!(type_exists(&mut svc, "thing"));
    assert!(!type_exists(&mut svc, "gadget") && !type_exists(&mut svc, "widget"));
}

#[test]
fn column_rename_is_refused_only_while_an_added_constraint_holds_the_column() {
    let (_tmp, mut svc) = widget_and_gadget();
    svc.begin_transaction().unwrap();
    add_unique(&mut svc, "a, b").unwrap();
    add_unique(&mut svc, "a").unwrap();
    let rename_a = "ALTER TABLE widget RENAME COLUMN a TO z";
    let rename_b = "ALTER TABLE widget RENAME COLUMN b TO y";
    assert_refused(&mut svc, rename_a, RENAME_COLUMN_GUARD);
    assert_refused(&mut svc, rename_b, RENAME_COLUMN_GUARD);
    run(&mut svc, "ALTER TABLE widget RENAME COLUMN ab TO x");
    run(&mut svc, "ALTER TABLE gadget RENAME COLUMN a TO z");

    run(&mut svc, "ALTER TABLE widget DROP UNIQUE (a, b)");
    assert_refused(&mut svc, rename_a, RENAME_COLUMN_GUARD);
    run(&mut svc, rename_b);
    run(&mut svc, "ALTER TABLE widget DROP UNIQUE (a)");
    run(&mut svc, rename_a);
    svc.commit_transaction().unwrap();

    assert_eq!(unique_together(&mut svc), None);
    run(&mut svc, "SELECT z, y, x FROM widget");
    run(&mut svc, "SELECT z, b FROM gadget");
}

#[test]
fn column_guards_ignore_constraints_from_before_the_transaction() {
    let (_tmp, mut svc) = widget_and_gadget();
    add_unique(&mut svc, "b").unwrap();
    add_unique(&mut svc, "ab").unwrap();

    svc.begin_transaction().unwrap();
    add_unique(&mut svc, "a").unwrap();
    run(&mut svc, "ALTER TABLE widget RENAME COLUMN b TO y");
    run(&mut svc, "ALTER TABLE widget DROP COLUMN ab");
    svc.commit_transaction().unwrap();

    run(&mut svc, "SELECT a, y FROM widget");
    for gone in ["SELECT b FROM widget", "SELECT ab FROM widget"] {
        svc.execute_sql(gone).expect_err(gone);
    }
}

/// Without the guard, `b` could take the name `a` and with it the constraint.
#[test]
fn added_constraint_cannot_move_to_a_column_that_reuses_the_name() {
    let (_tmp, mut svc) = widget_with_raw_rows(
        "a VARCHAR(255), b VARCHAR(255)",
        &["a: one\nb: dup\n", "a: two\nb: dup\n"],
    );
    svc.begin_transaction().unwrap();
    add_unique(&mut svc, "a").unwrap();

    let rename_away = "ALTER TABLE widget RENAME COLUMN a TO z";
    assert_refused(&mut svc, rename_away, RENAME_COLUMN_GUARD);
    svc.commit_transaction().unwrap();

    assert_eq!(unique_together(&mut svc), Some(vec![vec!["a".to_string()]]));
    let rows = select(&mut svc, "SELECT a FROM widget WHERE b='dup' ORDER BY a");
    assert_eq!(rows, [["one"], ["two"]]);
}

#[test]
fn column_drop_is_refused_only_while_an_added_constraint_holds_the_column() {
    let (_tmp, mut svc) = widget_and_gadget();
    svc.begin_transaction().unwrap();
    add_unique(&mut svc, "a, b").unwrap();
    let drop_a = "ALTER TABLE widget DROP COLUMN a";
    assert_refused(&mut svc, drop_a, DROP_COLUMN_GUARD);
    let drop_b = "ALTER TABLE widget DROP COLUMN b";
    assert_refused(&mut svc, drop_b, DROP_COLUMN_GUARD);
    run(&mut svc, "ALTER TABLE widget DROP COLUMN ab");
    run(&mut svc, "ALTER TABLE gadget DROP COLUMN a");

    run(&mut svc, "ALTER TABLE widget DROP UNIQUE (a, b)");
    run(&mut svc, drop_a);
    svc.commit_transaction().unwrap();

    assert_eq!(unique_together(&mut svc), None);
    run(&mut svc, "SELECT b FROM widget");
    run(&mut svc, "SELECT b FROM gadget");
    for gone in ["SELECT a FROM widget", "SELECT ab FROM widget"] {
        svc.execute_sql(gone).expect_err(gone);
    }
}

/// Commits after two adds, on `a` and on `b`, and an update that makes `col`
/// equal in both rows. Returns the error of the commit.
fn commit_error_after_duplicate_update_of(col: &str) -> DoogatError {
    let (_tmp, mut svc) = widget_with_raw_rows(
        "a VARCHAR(255), b VARCHAR(255)",
        &["a: a1\nb: b1\n", "a: a2\nb: b2\n"],
    );
    let before = svc.repo.head_oid().unwrap();
    svc.begin_transaction().unwrap();
    add_unique(&mut svc, "a").unwrap();
    add_unique(&mut svc, "b").unwrap();
    let update = format!("UPDATE widget SET {col} = '{col}1' WHERE {col} = '{col}2'");
    run(&mut svc, &update);
    let err = svc.commit_transaction().expect_err(col);
    assert_eq!(svc.repo.head_oid().unwrap(), before, "{col}");
    assert_eq!(unique_together(&mut svc), None, "{col}");
    err
}

#[test]
fn commit_checks_every_added_constraint_against_buffered_updates() {
    for col in ["a", "b"] {
        let err = commit_error_after_duplicate_update_of(col);
        assert_eq!(unique_violation(err), rejected_add(col, 1));
    }
}

#[test]
fn commit_checks_an_added_constraint_on_its_own_table() {
    let (_tmp, mut svc, _) = widget_with_labels(&["dup"]);
    run(&mut svc, "CREATE TABLE gadget (label VARCHAR(255))");
    let duplicate = "INSERT INTO gadget (label) VALUES ('dup')";
    insert(&mut svc, duplicate);
    svc.begin_transaction().unwrap();
    add_unique(&mut svc, "label").unwrap();
    run(&mut svc, "ALTER TABLE gadget ADD UNIQUE (label)");
    insert(&mut svc, duplicate);

    let err = svc.commit_transaction().expect_err("duplicate gadget");

    let expected = rejected_add("label", 1).replace("on widget", "on gadget");
    assert_eq!(unique_violation(err), expected);
}

#[test]
fn commit_ignores_a_constraint_that_the_transaction_dropped_again() {
    let (_tmp, mut svc, _) = widget_with_labels(&["dup"]);
    svc.begin_transaction().unwrap();
    add_unique(&mut svc, "label").unwrap();
    run(&mut svc, "ALTER TABLE widget DROP UNIQUE (label)");
    insert(&mut svc, "INSERT INTO widget (label) VALUES ('dup')");

    svc.commit_transaction().unwrap();

    assert_eq!(unique_together(&mut svc), None);
    assert_eq!(select(&mut svc, "SELECT id FROM widget").len(), 2);
}

/// An open transaction in which `COMMIT` failed twice because of a duplicate
/// label. Returns the id of the duplicate.
fn transaction_after_failed_sql_commits() -> (TempDir, DoogatService, String) {
    let (tmp, mut svc, _) = widget_with_labels(&["dup"]);
    let before = svc.repo.head_oid().unwrap();
    svc.begin_transaction().unwrap();
    add_unique(&mut svc, "label").unwrap();
    let id = insert(&mut svc, "INSERT INTO widget (label) VALUES ('dup')");
    for attempt in ["first COMMIT", "second COMMIT"] {
        let err = svc.execute_sql("COMMIT").expect_err(attempt);
        assert_eq!(unique_violation(err), rejected_add("label", 1), "{attempt}");
        assert_eq!(svc.repo.head_oid().unwrap(), before, "{attempt}");
        assert!(svc.txn.is_some(), "{attempt}");
    }
    (tmp, svc, id)
}

#[test]
fn failed_sql_commit_succeeds_after_the_duplicate_is_deleted() {
    let (_tmp, mut svc, id) = transaction_after_failed_sql_commits();

    run(&mut svc, &format!("DELETE FROM widget WHERE id = '{id}'"));
    run(&mut svc, "COMMIT");

    assert!(svc.txn.is_none());
    let label = vec!["label".to_string()];
    assert_eq!(unique_together(&mut svc), Some(vec![label]));
    assert_eq!(select(&mut svc, "SELECT id FROM widget").len(), 1);
}

#[test]
fn failed_sql_commit_can_be_rolled_back() {
    let (_tmp, mut svc, _) = transaction_after_failed_sql_commits();

    run(&mut svc, "ROLLBACK");

    assert!(svc.txn.is_none());
    assert_eq!(unique_together(&mut svc), None);
    assert_eq!(select(&mut svc, "SELECT id FROM widget").len(), 1);
}
