use super::*;
use crate::traits::SqlBackend;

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
        "DROP TABLE widget CASCADE",
        "DROP TABLE IF EXISTS widget",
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

#[test]
fn failed_sql_commit_keeps_the_table_guard() {
    let (_tmp, mut svc, _) = transaction_after_failed_sql_commits();

    let rename = "ALTER TABLE widget RENAME TO thing";
    assert_refused(&mut svc, rename, TABLE_GUARD);
    assert_refused(&mut svc, "DROP TABLE widget", TABLE_GUARD);
}

/// Asserts that the commit fails with one duplicate group in `cols`, does not
/// move HEAD and rolls back.
fn assert_commit_rejects_duplicate(svc: &mut DoogatService, cols: &str) {
    let before = svc.repo.head_oid().unwrap();
    let err = svc.commit_transaction().expect_err(cols);
    assert_eq!(unique_violation(err), rejected_add(cols, 1));
    assert_eq!(svc.repo.head_oid().unwrap(), before, "{cols}");
    assert!(svc.txn.is_none(), "{cols}");
}

#[test]
fn commit_rejects_an_added_composite_constraint_only_when_all_members_are_equal() {
    let (_tmp, mut svc) = widget_with_raw_rows(
        "a VARCHAR(255), b VARCHAR(255)",
        &["a: a1\nb: b1\n", "a: a2\nb: b2\n"],
    );
    svc.begin_transaction().unwrap();
    add_unique(&mut svc, "a, b").unwrap();
    let both_equal = "UPDATE widget SET a = 'a1', b = 'b1' WHERE a = 'a2'";
    run(&mut svc, both_equal);
    assert_commit_rejects_duplicate(&mut svc, "a, b");
    assert_eq!(unique_together(&mut svc), None);

    svc.begin_transaction().unwrap();
    add_unique(&mut svc, "a, b").unwrap();
    run(&mut svc, "UPDATE widget SET a = 'a1' WHERE a = 'a2'");
    svc.commit_transaction().unwrap();

    let members = vec!["a".to_string(), "b".to_string()];
    assert_eq!(unique_together(&mut svc), Some(vec![members]));
    let rows = select(&mut svc, "SELECT b FROM widget WHERE a = 'a1' ORDER BY b");
    assert_eq!(rows, [["b1"], ["b2"]]);
}

#[test]
fn commit_checks_an_added_constraint_on_an_integer_column() {
    let (_tmp, mut svc) = widget_with_raw_rows("n INTEGER", &["n: 1\n", "n: 2\n"]);
    svc.begin_transaction().unwrap();
    add_unique(&mut svc, "n").unwrap();
    run(&mut svc, "UPDATE widget SET n = 1 WHERE n = 2");

    assert_commit_rejects_duplicate(&mut svc, "n");
}

/// Both add orders: a tracker that drops the first or the last entry with an
/// equal column name is wrong in one of them.
#[test]
fn drop_unique_on_another_table_keeps_the_guard_and_the_commit_check() {
    let (_tmp, mut svc) = widget_with_raw_rows("a VARCHAR(255)", &["a: a1\n", "a: a2\n"]);
    run(&mut svc, "CREATE TABLE gadget (a VARCHAR(255))");

    for order in [["widget", "gadget"], ["gadget", "widget"]] {
        svc.begin_transaction().unwrap();
        for table in order {
            run(&mut svc, &format!("ALTER TABLE {table} ADD UNIQUE (a)"));
        }
        run(&mut svc, "ALTER TABLE gadget DROP UNIQUE (a)");

        let rename = "ALTER TABLE widget RENAME COLUMN a TO z";
        assert_refused(&mut svc, rename, RENAME_COLUMN_GUARD);
        run(&mut svc, "UPDATE widget SET a = 'a1' WHERE a = 'a2'");
        assert_commit_rejects_duplicate(&mut svc, "a");
    }
}

#[test]
fn drop_unique_with_another_column_order_lifts_the_column_guard() {
    let (_tmp, mut svc) = widget_and_gadget();
    svc.begin_transaction().unwrap();
    add_unique(&mut svc, "a, b").unwrap();
    run(&mut svc, "ALTER TABLE widget DROP UNIQUE (b, a)");

    run(&mut svc, "ALTER TABLE widget RENAME COLUMN a TO z");
    svc.commit_transaction().unwrap();

    assert_eq!(unique_together(&mut svc), None);
    run(&mut svc, "SELECT z, b, ab FROM widget");
}

#[test]
fn committed_constraint_that_is_dropped_and_added_again_is_guarded_and_checked() {
    let (_tmp, mut svc) = widget_with_raw_rows("a VARCHAR(255)", &["a: a1\n", "a: a2\n"]);
    add_unique(&mut svc, "a").unwrap();
    svc.begin_transaction().unwrap();
    run(&mut svc, "ALTER TABLE widget DROP UNIQUE (a)");
    add_unique(&mut svc, "a").unwrap();

    let rename = "ALTER TABLE widget RENAME COLUMN a TO z";
    assert_refused(&mut svc, rename, RENAME_COLUMN_GUARD);
    // The index still enforces the committed constraint, so the statement can
    // report an error. Its write is in the buffer all the same: the commit has
    // to refuse it.
    let _ = svc.execute_sql("UPDATE widget SET a = 'a1' WHERE a = 'a2'");
    assert_commit_rejects_duplicate(&mut svc, "a");

    assert_eq!(unique_together(&mut svc), Some(vec![vec!["a".to_string()]]));
}

#[test]
fn column_guards_cover_every_spelling_of_the_statement() {
    let (_tmp, mut svc) = widget_and_gadget();
    svc.begin_transaction().unwrap();
    add_unique(&mut svc, "a").unwrap();

    for (change, message) in [
        ("DROP COLUMN IF EXISTS a", DROP_COLUMN_GUARD),
        ("DROP COLUMN ab, DROP COLUMN a", DROP_COLUMN_GUARD),
        ("DROP COLUMN A", DROP_COLUMN_GUARD),
        ("RENAME COLUMN A TO z", RENAME_COLUMN_GUARD),
    ] {
        assert_refused(&mut svc, &format!("ALTER TABLE widget {change}"), message);
    }

    // A guard that fires after the first change of a list would lose `ab`.
    svc.commit_transaction().unwrap();
    assert_eq!(unique_together(&mut svc), Some(vec![vec!["a".to_string()]]));
    run(&mut svc, "SELECT a, b, ab FROM widget");
}

#[test]
fn add_unique_whose_typedef_index_write_fails_buffers_nothing() {
    let (_tmp, mut svc, _) = widget_with_labels(&["one"]);
    let before = svc.repo.head_oid().unwrap();
    svc.begin_transaction().unwrap();
    let trigger = "CREATE TEMP TRIGGER fail_typedef BEFORE INSERT ON doogats \
         WHEN NEW.type = '_typedef' BEGIN SELECT RAISE(ABORT, 'typedef write'); END";
    svc.index.sql_conn().execute_batch(trigger).unwrap();

    let err = add_unique(&mut svc, "label").expect_err("the trigger raises");
    assert!(err.to_string().contains("typedef write"), "{err}");

    let drop_trigger = "DROP TRIGGER fail_typedef";
    svc.index.sql_conn().execute_batch(drop_trigger).unwrap();
    svc.commit_transaction().unwrap();

    assert_eq!(svc.repo.head_oid().unwrap(), before);
    assert_eq!(unique_together(&mut svc), None);
}

#[test]
fn rejected_add_unique_does_not_arm_the_table_guard() {
    let (_tmp, mut svc) = widget_with_raw_rows("a VARCHAR(255)", &["a: dup\n", "a: dup\n"]);
    run(&mut svc, "CREATE TABLE gadget (a VARCHAR(255))");
    svc.begin_transaction().unwrap();
    let err = add_unique(&mut svc, "a").expect_err("both rows hold a: dup");
    assert_eq!(unique_violation(err), rejected_add("a", 1));

    run(&mut svc, "ALTER TABLE gadget RENAME TO thing");
    svc.commit_transaction().unwrap();

    assert!(type_exists(&mut svc, "thing") && !type_exists(&mut svc, "gadget"));
}
