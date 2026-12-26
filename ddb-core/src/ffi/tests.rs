use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::records::{ConflictActionRecord, FieldEntryValue, FieldValue};
use super::*;
use crate::error::DoogatError;
use crate::git_ops::GitRepo;
use crate::service::DoogatService;
use tempfile::TempDir;

mod error_parity_tests;
mod read_delete_tests;
mod records_tests;
mod structured_crud_tests;

fn fresh_driver() -> (TempDir, DoogatDriver) {
    let tmp = TempDir::new().unwrap();
    let driver = DoogatDriver::create_repo(tmp.path().to_str().unwrap().to_string()).unwrap();
    (tmp, driver)
}

fn create_simple(driver: &DoogatDriver, title: &str, body: &str) {
    driver
        .create_structured(
            Some(title.into()),
            vec![],
            None,
            Some(body.into()),
            vec![],
            ConflictActionRecord::Error,
        )
        .unwrap();
}

fn setup_app_config_singleton_typedef(driver: &DoogatDriver) {
    let typedef = "---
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
    let typedef_path = "ddb/_typedef/20260510130000.md";
    let svc = driver.svc.lock().unwrap();
    svc.repo
        .commit_file(typedef_path, typedef, "add app_config singleton typedef")
        .unwrap();
    let parsed = crate::parser::parse(typedef, typedef_path).unwrap();
    svc.index.index_doogat(&parsed).unwrap();
    svc.index.materialize_all_types(&svc.repo).unwrap();
}

#[test]
fn init_creates_repo_and_opens_driver() {
    let (_tmp, driver) = fresh_driver();
    let list = driver.list_doogats().unwrap();
    assert!(list.is_empty(), "fresh repo should have no doogats");
}

#[test]
fn register_node_returns_uuid() {
    let (_tmp, driver) = fresh_driver();
    let uuid = driver.register_node("TestNode".to_string()).unwrap();
    assert!(!uuid.is_empty(), "uuid should not be empty");
    assert_eq!(uuid.len(), 36, "uuid should be 36 chars");
}

// --- SqlEngine-backed execute_sql tests ---

#[test]
fn execute_sql_create_table_creates_typedef_doogat() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();
    let result = driver
        .execute_sql("CREATE TABLE project (name TEXT, status TEXT)".into())
        .unwrap();
    assert!(!result.message.is_empty(), "DDL should return a message");

    // Verify typedef doogat was created on disk (not just in SQLite cache)
    let doogats = driver.list_doogats().unwrap();
    let has_typedef = doogats
        .iter()
        .any(|p| p.contains("_typedef/") && p.contains(".md"));
    assert!(has_typedef, "typedef doogat should exist on disk");
}

#[test]
fn execute_sql_insert_returns_id_and_queryable() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();
    driver
        .execute_sql("CREATE TABLE task (priority TEXT, done TEXT)".into())
        .unwrap();

    let result = driver
        .execute_sql("INSERT INTO task (priority, done) VALUES ('high', 'no')".into())
        .unwrap();
    // INSERT returns SqlResult::Ok(created_ids) — message contains the new doogat ID
    assert!(
        !result.message.is_empty(),
        "INSERT should return created ID"
    );

    // Verify the inserted row is queryable via SqlEngine
    let rows = driver
        .execute_sql("SELECT priority, done FROM task".into())
        .unwrap();
    assert_eq!(rows.rows.len(), 1);
    assert_eq!(rows.rows[0][0], "high");
    assert_eq!(rows.rows[0][1], "no");
}

#[test]
fn execute_sql_select_returns_rows() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();
    driver
        .execute_sql("CREATE TABLE item (name TEXT)".into())
        .unwrap();
    driver
        .execute_sql("INSERT INTO item (name) VALUES ('alpha')".into())
        .unwrap();
    driver
        .execute_sql("INSERT INTO item (name) VALUES ('beta')".into())
        .unwrap();

    let result = driver
        .execute_sql("SELECT name FROM item ORDER BY name".into())
        .unwrap();
    assert_eq!(result.rows.len(), 2);
    assert!(result.columns.contains(&"name".to_string()));
    assert_eq!(result.rows[0][0], "alpha");
    assert_eq!(result.rows[1][0], "beta");
}

#[test]
fn execute_sql_update_modifies_doogat() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();
    driver
        .execute_sql("CREATE TABLE note (body TEXT)".into())
        .unwrap();
    driver
        .execute_sql("INSERT INTO note (body) VALUES ('original')".into())
        .unwrap();

    let result = driver
        .execute_sql("UPDATE note SET body = 'modified'".into())
        .unwrap();
    assert_eq!(result.affected_rows, 1);

    let select = driver.execute_sql("SELECT body FROM note".into()).unwrap();
    assert_eq!(select.rows[0][0], "modified");
}

#[test]
fn execute_sql_delete_removes_doogat() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();
    driver
        .execute_sql("CREATE TABLE widget (label TEXT)".into())
        .unwrap();
    driver
        .execute_sql("INSERT INTO widget (label) VALUES ('remove-me')".into())
        .unwrap();

    // Get the ID to delete by querying
    let before = driver.execute_sql("SELECT id FROM widget".into()).unwrap();
    assert_eq!(before.rows.len(), 1);
    let id = &before.rows[0][0];

    let result = driver
        .execute_sql(format!("DELETE FROM widget WHERE id = '{id}'"))
        .unwrap();
    assert_eq!(result.affected_rows, 1);

    let after = driver.execute_sql("SELECT id FROM widget".into()).unwrap();
    assert_eq!(after.rows.len(), 0);
}

#[test]
fn execute_sql_invalid_syntax_returns_error() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();
    let result = driver.execute_sql("NOT VALID SQL AT ALL".into());
    assert!(result.is_err());
}

#[test]
fn execute_sql_dml_on_nonexistent_type_returns_error() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();
    let result = driver.execute_sql("INSERT INTO nonexistent (x) VALUES ('y')".into());
    assert!(result.is_err());
}

// --- Transaction tests ---

#[test]
fn raw_sql_transactions_preserve_embedded_commit_and_rollback() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();
    driver
        .execute_sql("CREATE TABLE item (name TEXT)".into())
        .unwrap();
    let before = driver.svc.lock().unwrap().repo.head_oid().unwrap();

    driver.execute_sql("BEGIN".into()).unwrap();
    driver
        .execute_sql("INSERT INTO item (name) VALUES ('kept')".into())
        .unwrap();
    assert_eq!(driver.svc.lock().unwrap().repo.head_oid().unwrap(), before);
    driver.execute_sql("COMMIT".into()).unwrap();
    let committed = driver.svc.lock().unwrap().repo.head_oid().unwrap();
    assert_ne!(committed, before);

    driver.execute_sql("BEGIN".into()).unwrap();
    driver
        .execute_sql("INSERT INTO item (name) VALUES ('discarded')".into())
        .unwrap();
    driver.execute_sql("ROLLBACK".into()).unwrap();
    assert_eq!(
        driver.svc.lock().unwrap().repo.head_oid().unwrap(),
        committed
    );
    let result = driver.execute_sql("SELECT name FROM item".into()).unwrap();
    assert_eq!(result.rows, vec![vec!["kept".to_string()]]);
}

#[test]
fn transaction_commit_persists_writes() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();
    driver
        .execute_sql("CREATE TABLE txtest (val TEXT)".into())
        .unwrap();

    driver.begin_transaction().unwrap();
    driver
        .execute_sql("INSERT INTO txtest (val) VALUES ('in-txn')".into())
        .unwrap();
    driver.commit_transaction().unwrap();

    let result = driver.execute_sql("SELECT val FROM txtest".into()).unwrap();
    assert_eq!(result.rows.len(), 1);
    assert_eq!(result.rows[0][0], "in-txn");
}

#[test]
fn transaction_rollback_discards_writes() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();
    driver
        .execute_sql("CREATE TABLE rbtest (val TEXT)".into())
        .unwrap();

    driver.begin_transaction().unwrap();
    driver
        .execute_sql("INSERT INTO rbtest (val) VALUES ('should-vanish')".into())
        .unwrap();
    driver.rollback_transaction().unwrap();

    let result = driver.execute_sql("SELECT val FROM rbtest".into()).unwrap();
    assert_eq!(result.rows.len(), 0, "rolled back insert should not appear");
}

#[test]
fn transaction_multiple_ops_commit_atomically() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();
    driver
        .execute_sql("CREATE TABLE multi (name TEXT)".into())
        .unwrap();

    driver.begin_transaction().unwrap();
    driver
        .execute_sql("INSERT INTO multi (name) VALUES ('one')".into())
        .unwrap();
    driver
        .execute_sql("INSERT INTO multi (name) VALUES ('two')".into())
        .unwrap();
    driver.commit_transaction().unwrap();

    let result = driver
        .execute_sql("SELECT name FROM multi ORDER BY name".into())
        .unwrap();
    assert_eq!(result.rows.len(), 2);
}

#[test]
fn begin_without_commit_or_rollback_errors_on_double_begin() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();
    driver.begin_transaction().unwrap();
    let result = driver.begin_transaction();
    assert!(result.is_err(), "double BEGIN should fail");
    // Clean up: rollback the first transaction
    driver.rollback_transaction().unwrap();
}

#[test]
fn commit_without_begin_errors() {
    let (_tmp, driver) = fresh_driver();
    let result = driver.commit_transaction();
    assert!(result.is_err());
}

#[test]
fn rollback_without_begin_errors() {
    let (_tmp, driver) = fresh_driver();
    let result = driver.rollback_transaction();
    assert!(result.is_err());
}

// --- Type discovery tests ---

#[test]
fn list_type_schemas_empty_on_fresh_repo() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();
    let schemas = driver.list_type_schemas().unwrap();
    assert!(schemas.is_empty());
}

#[test]
fn list_type_schemas_returns_created_type() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();
    driver
        .execute_sql("CREATE TABLE contact (name TEXT, email TEXT)".into())
        .unwrap();

    let schemas = driver.list_type_schemas().unwrap();
    assert_eq!(schemas.len(), 1);
    assert_eq!(schemas[0].table_name, "contact");

    let col_names: Vec<_> = schemas[0].columns.iter().map(|c| c.name.as_str()).collect();
    assert!(col_names.contains(&"name"));
    assert!(col_names.contains(&"email"));
}

// --- Parity test: FFI path produces same results as direct SqlEngine ---

#[test]
fn parity_ffi_and_direct_sqlengine_produce_equivalent_results() {
    // Set up two identical repos: one exercised via DoogatDriver (FFI), one via SqlEngine directly
    let tmp_ffi = TempDir::new().unwrap();
    let driver = DoogatDriver::create_repo(tmp_ffi.path().to_str().unwrap().to_string()).unwrap();
    driver.reindex().unwrap();

    let tmp_direct = TempDir::new().unwrap();
    let direct_repo = crate::git_ops::GitRepo::init(tmp_direct.path()).unwrap();
    let db_path = tmp_direct.path().join(".ddb/index.db");
    std::fs::create_dir_all(tmp_direct.path().join(".ddb")).unwrap();
    let direct_index = crate::indexer::Index::open(&db_path).unwrap();
    direct_index.rebuild(&direct_repo).unwrap();

    // Same DDL on both paths
    let ffi_ddl = driver
        .execute_sql("CREATE TABLE workspace (description TEXT)".into())
        .unwrap();
    let mut engine = crate::sql_engine::SqlEngine::new(&direct_index, &direct_repo);
    let direct_ddl = engine
        .execute("CREATE TABLE workspace (description TEXT)")
        .unwrap();
    let direct_ddl: SqlResultRecord = direct_ddl.into();
    assert_eq!(ffi_ddl.message.is_empty(), direct_ddl.message.is_empty());

    // Same INSERT on both paths
    let ffi_ins = driver
        .execute_sql("INSERT INTO workspace (description) VALUES ('shared model')".into())
        .unwrap();
    let mut engine = crate::sql_engine::SqlEngine::new(&direct_index, &direct_repo);
    let direct_ins = engine
        .execute("INSERT INTO workspace (description) VALUES ('shared model')")
        .unwrap();
    let direct_ins: SqlResultRecord = direct_ins.into();
    // Both return created IDs in message
    assert!(!ffi_ins.message.is_empty());
    assert!(!direct_ins.message.is_empty());

    // Same SELECT on both paths — row count and column names must match
    let ffi_sel = driver
        .execute_sql("SELECT description FROM workspace".into())
        .unwrap();
    let mut engine = crate::sql_engine::SqlEngine::new(&direct_index, &direct_repo);
    let direct_sel = engine.execute("SELECT description FROM workspace").unwrap();
    let direct_sel: SqlResultRecord = direct_sel.into();
    assert_eq!(ffi_sel.columns, direct_sel.columns);
    assert_eq!(ffi_sel.rows.len(), direct_sel.rows.len());
    assert_eq!(ffi_sel.rows[0][0], direct_sel.rows[0][0]);

    // Same UPDATE on both paths
    let ffi_upd = driver
        .execute_sql("UPDATE workspace SET description = 'updated'".into())
        .unwrap();
    let mut engine = crate::sql_engine::SqlEngine::new(&direct_index, &direct_repo);
    let direct_upd = engine
        .execute("UPDATE workspace SET description = 'updated'")
        .unwrap();
    let direct_upd: SqlResultRecord = direct_upd.into();
    assert_eq!(ffi_upd.affected_rows, direct_upd.affected_rows);
}

// --- Delta bundle export tests ---

#[test]
fn export_delta_bundle_targets_node() {
    let (_tmp, driver) = fresh_driver();
    driver.register_node("Local".to_string()).unwrap();

    // Create initial content (before remote's sync point)
    create_simple(&driver, "first", "Body1");

    // Capture head as remote's sync point
    let sync_point = {
        let svc = driver.svc.lock().unwrap();
        svc.head_oid().unwrap().0.clone()
    };

    // Register a remote node with known_heads at sync_point
    let node2_uuid = "remote-node-2";
    let node2_config = format!(
        "uuid = \"{node2_uuid}\"\nname = \"Node2\"\nknown_heads = [\"{sync_point}\"]\n\
             status = \"Active\"\n"
    );
    {
        let svc = driver.svc.lock().unwrap();
        svc.commit_file(
            &format!(".nodes/{node2_uuid}.toml"),
            &node2_config,
            "register node2",
        )
        .unwrap();
    }

    // Add new content after remote's sync point
    create_simple(&driver, "second", "Body2");

    // Export delta bundle targeting node2
    let output = _tmp.path().join("delta.bundle.tar");
    let path = driver
        .export_delta_bundle(node2_uuid.to_string(), output.to_str().unwrap().to_string())
        .unwrap();
    assert!(std::path::Path::new(&path).exists());
}

#[test]
fn export_delta_bundle_unknown_node_errors() {
    let (_tmp, driver) = fresh_driver();
    driver.register_node("Local".to_string()).unwrap();
    create_simple(&driver, "test", "Body");

    let output = _tmp.path().join("delta.bundle.tar");
    let result = driver.export_delta_bundle(
        "nonexistent-uuid".to_string(),
        output.to_str().unwrap().to_string(),
    );
    assert!(result.is_err());
}

#[test]
fn export_delta_bundle_smaller_than_full() {
    let (_tmp, driver) = fresh_driver();
    driver.register_node("Local".to_string()).unwrap();

    // Create initial content
    create_simple(&driver, "first", "Body1");

    // Capture head as remote's sync point
    let sync_point = {
        let svc = driver.svc.lock().unwrap();
        svc.head_oid().unwrap().0.clone()
    };

    // Register remote node with known_heads
    let node2_uuid = "remote-node-2";
    let node2_config = format!(
        "uuid = \"{node2_uuid}\"\nname = \"Node2\"\nknown_heads = [\"{sync_point}\"]\n\
             status = \"Active\"\n"
    );
    {
        let svc = driver.svc.lock().unwrap();
        svc.commit_file(
            &format!(".nodes/{node2_uuid}.toml"),
            &node2_config,
            "register node2",
        )
        .unwrap();
    }

    // Add more content after sync point
    for i in 0..3 {
        create_simple(&driver, &format!("note{i}"), &format!("Content {i}"));
    }

    // Export both bundle types
    let delta_path = _tmp.path().join("delta.bundle.tar");
    driver
        .export_delta_bundle(
            node2_uuid.to_string(),
            delta_path.to_str().unwrap().to_string(),
        )
        .unwrap();

    let full_path = _tmp.path().join("full.bundle.tar");
    driver
        .export_full_bundle(full_path.to_str().unwrap().to_string())
        .unwrap();

    let delta_size = std::fs::metadata(&delta_path).unwrap().len();
    let full_size = std::fs::metadata(&full_path).unwrap().len();
    assert!(
        delta_size < full_size,
        "delta ({delta_size}B) should be smaller than full ({full_size}B)"
    );
}

/// A poisoned service lock should surface as `DdbError` instead of panicking.
#[test]
fn ffi_method_returns_error_on_poisoned_service_lock() {
    let (_tmp, driver) = fresh_driver();
    // A stored doogat, so that only the lock can make read and delete fail.
    let id = "20260201000001";
    commit_doogat(
        &driver,
        &format!("ddb/{id}.md"),
        &format!("---\nid: {id}\ntitle: Stored\n---\nBody\n"),
    );

    let poison_handle = {
        let svc_ref = &driver.svc as *const Mutex<DoogatService> as usize;
        std::thread::spawn(move || {
            // SAFETY: the driver lives for the duration of this test; the raw pointer
            // is valid while the join below keeps us in scope.
            let mutex = unsafe { &*(svc_ref as *const Mutex<DoogatService>) };
            let _guard = mutex.lock().unwrap();
            panic!("intentional panic to poison the mutex");
        })
    };
    assert!(poison_handle.join().is_err(), "thread should have panicked");

    let result = driver.list_doogats();
    assert!(result.is_err(), "expected Err on poisoned lock, got Ok");
    let read = driver.read_doogat(id.into());
    assert!(read.is_err(), "read_doogat on a poisoned lock: {read:?}");
    let deleted = driver.delete_doogat(id.into(), "drop".into());
    assert!(
        deleted.is_err(),
        "delete_doogat on a poisoned lock: {deleted:?}"
    );
}

#[test]
fn ffi_singleton_create_exposes_structured_error_context() {
    let (_tmp, driver) = fresh_driver();
    setup_app_config_singleton_typedef(&driver);

    let first_id = driver
        .create_structured(
            Some("Config".into()),
            vec![],
            Some("app_config".into()),
            None,
            vec![FieldEntryValue {
                key: "theme".into(),
                value: FieldValue::Str("dark".into()),
            }],
            ConflictActionRecord::Error,
        )
        .expect("first singleton create should succeed")
        .id;
    assert!(!first_id.is_empty());

    let err = driver
        .create_structured(
            Some("Config 2".into()),
            vec![],
            Some("app_config".into()),
            None,
            vec![FieldEntryValue {
                key: "theme".into(),
                value: FieldValue::Str("light".into()),
            }],
            ConflictActionRecord::Error,
        )
        .expect_err("second singleton create must reject");

    match err {
        DdbError::Conflict {
            code: Some(code),
            context,
            ..
        } => {
            assert_eq!(code, crate::error::codes::SINGLETON_VIOLATION);
            let table = context
                .iter()
                .find(|entry| entry.key == "table")
                .and_then(|entry| entry.value.as_deref());
            let existing_id = context
                .iter()
                .find(|entry| entry.key == "existing_id")
                .and_then(|entry| entry.value.as_deref());
            assert_eq!(table, Some("app_config"));
            assert_eq!(existing_id, Some(first_id.as_str()));
        }
        other => panic!("expected Conflict with structured code/context, got {other:?}"),
    }
}

// --- apply_schema FFI tests (PRD 00161) ---
//
// `DoogatDriver::apply_schema(schema_doc, dry_run, allow_destructive)` delegates to
// the core `DoogatService::apply_schema` verb: it diffs a desired-schema YAML doc
// against live typedefs and applies the minimal migration atomically (one
// transaction; a mid-plan failure rolls back). It returns a typed
// `SchemaApplyReportRecord` (NOT a JSON string).

const APPLY_WIDGET_ONE_COLUMN: &str = "\
types:
  - name: widget
    columns:
      - name: label
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
";

const APPLY_WIDGET_TWO_COLUMNS: &str = "\
types:
  - name: widget
    columns:
      - name: label
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
      - name: note
        data_type: TEXT
        zone: body
";

const APPLY_GADGET_ONE_COLUMN: &str = "\
types:
  - name: gadget
    columns:
      - name: serial
        data_type: TEXT
        zone: body
";

/// Identical to `APPLY_GADGET_ONE_COLUMN` (same serial/TEXT/body column) but adds a
/// top-level `stale_after_days` on the `gadget` type. A stale_after_days change on an
/// existing type has no DDL path, so the core verb surfaces it as an unsupported
/// change (zero ops) reported in both `report.unsupported` and `report.warnings`.
const APPLY_GADGET_WITH_STALE_AFTER_DAYS: &str = "\
types:
  - name: gadget
    stale_after_days: 30
    columns:
      - name: serial
        data_type: TEXT
        zone: body
";

/// dry_run=true returns the plan and mutates nothing: a brand-new type yields a
/// single `create_type` op, `dry_run==true`, `applied==false`, and the type is
/// NOT created (a second dry-run still shows the same create_type op).
#[test]
fn apply_schema_dry_run_returns_plan_without_mutating() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();

    let report = driver
        .apply_schema(APPLY_WIDGET_ONE_COLUMN.into(), true, false)
        .expect("dry-run apply should succeed");

    assert!(report.dry_run, "dry_run flag must be reflected as true");
    assert!(!report.applied, "dry-run must not apply (applied=false)");
    assert_eq!(report.ops.len(), 1, "new type should plan exactly one op");
    assert_eq!(report.ops[0].kind, "create_type");
    assert_eq!(report.ops[0].table, "widget");

    // The op must carry real plan content, not a blanked stub: the create_type op
    // exposes the generated DDL and a human-readable detail. A cheat that blanks
    // `sql`/`detail` after delegating the mutation is caught here.
    let sql_lower = report.ops[0].sql.to_lowercase();
    assert!(
        !report.ops[0].sql.is_empty(),
        "create_type op must expose non-empty sql, got {:?}",
        report.ops[0].sql
    );
    assert!(
        sql_lower.contains("create table"),
        "create_type sql must contain CREATE TABLE, got {:?}",
        report.ops[0].sql
    );
    assert!(
        sql_lower.contains("widget"),
        "create_type sql must reference the widget table, got {:?}",
        report.ops[0].sql
    );
    assert!(
        !report.ops[0].detail.is_empty(),
        "create_type op must expose a non-empty detail, got {:?}",
        report.ops[0].detail
    );

    // Nothing was created: a second dry-run still plans the create_type op,
    // proving the first dry-run did not materialize the type.
    let report2 = driver
        .apply_schema(APPLY_WIDGET_ONE_COLUMN.into(), true, false)
        .expect("second dry-run apply should succeed");
    assert!(!report2.applied);
    assert_eq!(report2.ops.len(), 1);
    assert_eq!(report2.ops[0].kind, "create_type");
    assert_eq!(report2.ops[0].table, "widget");
}

/// dry_run=false creates the declared type and makes it queryable.
/// Uses the distinctive name `gadget` to defeat any hardcoded widget/label impl.
#[test]
fn apply_schema_creates_declared_type_when_not_dry_run() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();

    let report = driver
        .apply_schema(APPLY_GADGET_ONE_COLUMN.into(), false, false)
        .expect("apply should succeed");

    assert!(!report.dry_run);
    assert!(
        report.applied,
        "non-dry-run create must report applied=true"
    );
    let create = report
        .ops
        .iter()
        .find(|op| op.kind == "create_type" && op.table == "gadget")
        .expect("plan must contain a create_type op for gadget");
    assert_eq!(create.table, "gadget");

    // The type is now real and queryable through the SQL path.
    assert!(
        driver
            .execute_sql("SELECT serial FROM gadget".into())
            .is_ok(),
        "gadget type should be queryable after apply"
    );
}

/// Re-applying a converged doc is an idempotent no-op: the second apply reports
/// applied=false with an empty ops list.
#[test]
fn apply_schema_reapplying_converged_doc_is_noop() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();

    let first = driver
        .apply_schema(APPLY_WIDGET_ONE_COLUMN.into(), false, false)
        .expect("first apply should succeed");
    assert!(first.applied, "first apply should change the schema");

    let second = driver
        .apply_schema(APPLY_WIDGET_ONE_COLUMN.into(), false, false)
        .expect("re-apply should succeed");
    assert!(
        !second.applied,
        "re-applying a converged doc must not change anything"
    );
    assert!(
        second.ops.is_empty(),
        "converged re-apply must plan zero ops, got {:?}",
        second.ops
    );
}

const APPLY_WIDGET_UNIQUE_LABEL: &str = "\
types:
  - name: widget
    columns:
      - name: label
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
    unique_together: [[label]]
";

/// Regression (PRD 00184 task 7, BLAKE): the FFI tests had no case at all
/// exercising `apply_schema` with `unique_together` -- every other
/// transport (CLI, GraphQL via `index_evolution_migration`) had one.
/// Mirrors `schema_apply::tests::apply_adds_unique_together_to_existing_type_and_enforces_it`
/// through the `DoogatDriver` facade: adding a `unique_together` to an
/// existing type migrates the live table, and the constraint is actually
/// enforced afterward -- not just recorded in the typedef.
#[test]
fn apply_schema_adds_unique_together_to_existing_type_and_enforces_it() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();

    driver
        .apply_schema(APPLY_WIDGET_ONE_COLUMN.into(), false, false)
        .expect("creating widget should succeed");
    driver
        .execute_sql("INSERT INTO widget (label) VALUES ('alpha')".into())
        .expect("seeding one row should succeed");

    let report = driver
        .apply_schema(APPLY_WIDGET_UNIQUE_LABEL.into(), false, false)
        .expect("adding a unique_together to an existing type must succeed, not fail mid-plan");
    assert!(report.applied, "adding a unique_together must apply");
    assert!(
        report
            .ops
            .iter()
            .any(|op| op.kind == "add_unique_constraint" && op.table == "widget"),
        "the plan must contain an add_unique_constraint op, got: {:?}",
        report.ops
    );

    // The constraint is enforced on the live materialized table through the
    // FFI facade: a duplicate `label` insert must now be rejected.
    assert!(
        driver
            .execute_sql("INSERT INTO widget (label) VALUES ('alpha')".into())
            .is_err(),
        "the live unique index must reject a duplicate `label` after the migration"
    );
}

/// Adding a column to an existing type is non-destructive and applies WITHOUT
/// allow_destructive: yields an `add_column` op and both columns become present.
#[test]
fn apply_schema_adds_column_without_allow_destructive() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();

    driver
        .apply_schema(APPLY_WIDGET_ONE_COLUMN.into(), false, false)
        .expect("initial 1-column apply should succeed");

    let report = driver
        .apply_schema(APPLY_WIDGET_TWO_COLUMNS.into(), false, false)
        .expect("adding a column should succeed without allow_destructive");

    assert!(report.applied, "adding a column must report applied=true");
    let add = report
        .ops
        .iter()
        .find(|op| op.kind == "add_column" && op.table == "widget")
        .expect("plan must contain an add_column op for widget");
    assert!(!add.destructive, "adding a column is not a destructive op");

    // The add_column op must carry real plan content, not a blanked stub. A cheat
    // that blanks `sql`/`detail` on the add_column op (while only create_type's are
    // checked) is caught here.
    let add_sql_lower = add.sql.to_lowercase();
    assert!(
        !add.sql.is_empty(),
        "add_column op must expose non-empty sql, got {:?}",
        add.sql
    );
    assert!(
        add_sql_lower.contains("alter table"),
        "add_column sql must contain ALTER TABLE, got {:?}",
        add.sql
    );
    assert!(
        add_sql_lower.contains("add column"),
        "add_column sql must contain ADD COLUMN, got {:?}",
        add.sql
    );
    assert!(
        add_sql_lower.contains("note"),
        "add_column sql must reference the note column, got {:?}",
        add.sql
    );
    assert!(
        !add.detail.is_empty(),
        "add_column op must expose a non-empty detail, got {:?}",
        add.detail
    );

    // Both columns are now present and queryable.
    assert!(
        driver
            .execute_sql("SELECT label, note FROM widget".into())
            .is_ok(),
        "both label and note columns should exist after add_column"
    );
}

/// A destructive drop without allow_destructive is blocked and mutates nothing.
/// Live widget has label+note; a desired doc with only label implies dropping note.
/// The call must Err with DdbError::Conflict { code: SCHEMA_DESTRUCTIVE_BLOCKED },
/// and note must remain present afterward.
#[test]
fn apply_schema_destructive_drop_blocked_without_allow_destructive() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();

    // Establish live widget with both label and note.
    driver
        .apply_schema(APPLY_WIDGET_TWO_COLUMNS.into(), false, false)
        .expect("two-column apply should succeed");

    // Desired doc has only `label`, implying a destructive drop of `note`.
    let err = driver
        .apply_schema(APPLY_WIDGET_ONE_COLUMN.into(), false, false)
        .expect_err("dropping a column without allow_destructive must error");

    match err {
        DdbError::Conflict {
            code: Some(code), ..
        } => {
            assert_eq!(code, crate::error::codes::SCHEMA_DESTRUCTIVE_BLOCKED);
        }
        other => panic!("expected Conflict SCHEMA_DESTRUCTIVE_BLOCKED, got {other:?}"),
    }

    // The destructive apply must have mutated nothing: note still queryable.
    assert!(
        driver
            .execute_sql("SELECT label, note FROM widget".into())
            .is_ok(),
        "note column must still be present after a blocked destructive apply"
    );
}

/// allow_destructive=true permits the drop: applied=true and afterward the
/// dropped column is gone.
#[test]
fn apply_schema_allow_destructive_permits_drop() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();

    driver
        .apply_schema(APPLY_WIDGET_TWO_COLUMNS.into(), false, false)
        .expect("two-column apply should succeed");

    let report = driver
        .apply_schema(APPLY_WIDGET_ONE_COLUMN.into(), false, true)
        .expect("destructive drop with allow_destructive should succeed");

    assert!(report.applied, "permitted drop must report applied=true");

    // The plan must mark the column drop as destructive. A cheat that hardcodes
    // every op's `destructive = false` is caught here.
    let drop = report
        .ops
        .iter()
        .find(|op| op.kind == "drop_column" && op.destructive)
        .expect("plan must contain a drop_column op flagged destructive");

    // The drop_column op must carry real plan content, not a blanked stub. A cheat
    // that blanks `sql`/`detail` on the drop_column op (while only create_type's are
    // checked) is caught here.
    let drop_sql_lower = drop.sql.to_lowercase();
    assert!(
        drop_sql_lower.contains("alter table"),
        "drop_column sql must contain ALTER TABLE, got {:?}",
        drop.sql
    );
    assert!(
        drop_sql_lower.contains("drop column"),
        "drop_column sql must contain DROP COLUMN, got {:?}",
        drop.sql
    );
    assert!(
        drop_sql_lower.contains("note"),
        "drop_column sql must reference the note column, got {:?}",
        drop.sql
    );
    assert!(
        !drop.detail.is_empty(),
        "drop_column op must expose a non-empty detail, got {:?}",
        drop.detail
    );

    // `note` is gone: selecting it now errors.
    assert!(
        driver
            .execute_sql("SELECT note FROM widget".into())
            .is_err(),
        "note column should be dropped after an allowed destructive apply"
    );
    // `label` survives.
    assert!(
        driver
            .execute_sql("SELECT label FROM widget".into())
            .is_ok(),
        "label column should remain after dropping note"
    );
}

/// An unsupported change (a `stale_after_days` edit on an existing type, which has no
/// DDL path) must surface in BOTH `report.unsupported: Vec<String>` and
/// `report.warnings: Vec<SchemaWarningRecord>` (warning code
/// `SCHEMA_UNSUPPORTED_CHANGE`). A cheat that blanks `warnings`/`unsupported` after
/// delegating the mutation is caught here. Loose assertions (non-empty + `any(...)`)
/// keep this stable against incidental extra diffs.
#[test]
fn apply_schema_surfaces_unsupported_change_as_warning() {
    let (_tmp, driver) = fresh_driver();
    driver.reindex().unwrap();

    // Establish a live `gadget` type with no stale_after_days.
    driver
        .apply_schema(APPLY_GADGET_ONE_COLUMN.into(), false, false)
        .expect("initial gadget apply should succeed");

    // Dry-run a doc that only adds a stale_after_days: an unsupported change. dry_run
    // keeps this read-only so the assertions describe the plan, not a mutation.
    let report = driver
        .apply_schema(APPLY_GADGET_WITH_STALE_AFTER_DAYS.into(), true, false)
        .expect("dry-run apply with unsupported change should succeed");

    assert!(
        !report.unsupported.is_empty(),
        "unsupported change must populate report.unsupported, got {:?}",
        report.unsupported
    );
    assert!(
        report
            .unsupported
            .iter()
            .any(|entry| entry.contains("stale_after_days")),
        "an unsupported entry must mention stale_after_days, got {:?}",
        report.unsupported
    );

    assert!(
        !report.warnings.is_empty(),
        "unsupported change must populate report.warnings, got {:?}",
        report.warnings
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.code == crate::app_contract::SCHEMA_UNSUPPORTED_CHANGE),
        "a warning must carry code SCHEMA_UNSUPPORTED_CHANGE, got {:?}",
        report.warnings
    );

    // The warning must carry a real message, not a blanked stub. A cheat that checks
    // only `code` and blanks the warning `message` is caught here.
    assert!(
        report.warnings.iter().any(|w| w.code
            == crate::app_contract::SCHEMA_UNSUPPORTED_CHANGE
            && w.message.to_lowercase().contains("stale_after_days")),
        "the SCHEMA_UNSUPPORTED_CHANGE warning must carry a non-empty message mentioning stale_after_days, got {:?}",
        report.warnings
    );
}

// --- reindex() FFI warnings tests ---
//
// `Index::rebuild` already collects per-file parse failures into the core
// `RebuildReport.warnings: Vec<ConsistencyWarning>`. `DoogatDriver::reindex()` must
// surface the FULL per-file list as `RebuildWarningRecord { code, message }` entries
// (unlike the AppOutput facades, which summarize to at most one warning).

const VALID_DOOGAT: &str = "---
title: Valid Doogat
---
Body
";

const POISON_DOOGAT_UNCLOSED_BRACKET: &str = "---
title: [unclosed
---
Body
";

const POISON_DOOGAT_TAB_INDENT: &str = "---
title: broken
\tbad: value
---
Body
";

fn commit_doogat(driver: &DoogatDriver, path: &str, content: &str) {
    let svc = driver.svc.lock().unwrap();
    svc.repo.commit_file(path, content, "add doogat").unwrap();
}

#[test]
fn reindex_clean_repo_yields_empty_warnings() {
    let (_tmp, driver) = fresh_driver();

    let report = driver.reindex().unwrap();

    assert!(
        report.warnings.is_empty(),
        "clean repo should yield an empty warnings list, got {} entries",
        report.warnings.len()
    );
}

#[test]
fn reindex_malformed_yaml_file_reports_stable_code_and_path() {
    let (_tmp, driver) = fresh_driver();
    let poison_path = "ddb/20260101000001.md";
    commit_doogat(&driver, poison_path, POISON_DOOGAT_UNCLOSED_BRACKET);

    let report = driver.reindex().unwrap();

    let warning = report
        .warnings
        .iter()
        .find(|w| w.message.contains(poison_path))
        .expect("a warning naming the poison file path should be present");
    assert_eq!(warning.code, "MALFORMED_YAML");
}

#[test]
fn reindex_two_poison_files_returns_full_per_file_list() {
    let (_tmp, driver) = fresh_driver();
    let poison_path_a = "ddb/20260101000002.md";
    let poison_path_b = "ddb/20260101000003.md";
    commit_doogat(&driver, poison_path_a, POISON_DOOGAT_UNCLOSED_BRACKET);
    commit_doogat(&driver, poison_path_b, POISON_DOOGAT_TAB_INDENT);

    let report = driver.reindex().unwrap();
    let messages: Vec<&str> = report.warnings.iter().map(|w| w.message.as_str()).collect();

    // Not asserted as an exact count: `Index::rebuild` reports each unparseable file
    // from two separate phases (parallel_parse AND collect_consistency_warnings), so
    // two poison files yield four entries today, not two. That duplication is
    // pre-existing core behavior and out of scope here. What this test binds is the
    // FFI-specific contract: the list is the full per-file one (more than the
    // at-most-one entry the summarizing AppOutput path would give), not a summary.
    assert!(
        report.warnings.len() > 1,
        "the FFI warnings list must carry more than the single summarized entry the AppOutput path would give, got {} entries: {messages:?}",
        report.warnings.len()
    );
    assert!(
        messages.iter().any(|m| m.contains(poison_path_a)),
        "warnings must name {poison_path_a}, got {messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains(poison_path_b)),
        "warnings must name {poison_path_b}, got {messages:?}"
    );
    assert!(
        messages.iter().all(|m| !m.contains("more, see ddb doctor")),
        "FFI warnings must not carry the AppOutput summarizing suffix, got {messages:?}"
    );
}

#[test]
fn reindex_succeeds_and_indexes_healthy_doogat_despite_poison_file() {
    let (_tmp, driver) = fresh_driver();
    let poison_path = "ddb/20260101000004.md";
    commit_doogat(&driver, poison_path, POISON_DOOGAT_UNCLOSED_BRACKET);
    commit_doogat(&driver, "ddb/20260101000005.md", VALID_DOOGAT);

    let report = driver
        .reindex()
        .expect("reindex must succeed (Ok) even with a poison file present");

    assert_eq!(
        report.indexed, 1,
        "the healthy doogat must still be indexed, got indexed={}",
        report.indexed
    );
    assert!(
        !report.warnings.is_empty(),
        "the poison file must still be surfaced as a warning, not silently dropped"
    );
}

// --- Bundle import payload ref namespaces (PRD 00203, FT-7) ---
//
// Twin: `tests/e2e/integration_bundle_import_ref_namespace.rs`; keep edits paired.
//
// Golden workflow through `DoogatDriver::import_bundle`, under `fetch.prune`
// false and true: failing A -> local repair -> masterless B -> independent C
// -> repaired retry of A -> no-op reimport. Git, `GitRepo`, `sha2` and `tar`
// only build fixtures and observe results; nothing in `crate::bundle` is used.

const BUNDLE_NS: &str = "refs/remotes/bundle/";
const COLLISION: &str = "ddb/20260302000000.md";
/// A's losing side of the add/add collision: a frontmatter block with invalid
/// YAML, so its id cannot be rewritten and the merge must fail. (A loser with
/// no frontmatter block at all is folded verbatim instead.)
const LOSER: &str = "---\nid: [unclosed\ntitle: Bad\n---\nLoser body.\n";
const A_EXTRA_ID: &str = "20260303000000";
const SIDECAR: &str = "ddb/20260401000000.md";
const C_ID: &str = "20260305000000";

/// Sorted `(refname, oid)` pairs.
type Refs = Vec<(String, String)>;

fn git_stdout(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("git output must be UTF-8")
}

fn path_arg(path: &Path) -> String {
    path.to_str().unwrap().to_string()
}

fn open_driver(dir: &Path) -> DoogatDriver {
    DoogatDriver::new(path_arg(dir)).unwrap()
}

fn import_at(dir: &Path, bundle: &Path) -> Result<(), DdbError> {
    open_driver(dir).import_bundle(path_arg(bundle))
}

fn export_full(dir: &Path, bundle: &Path) {
    open_driver(dir)
        .export_full_bundle(path_arg(bundle))
        .unwrap();
}

fn commit_at(dir: &Path, path: &str, content: &str) {
    GitRepo::open(dir)
        .unwrap()
        .commit_file(path, content, &format!("write {path}"))
        .unwrap();
}

fn head_at(dir: &Path) -> String {
    git_stdout(dir, &["rev-parse", "HEAD"]).trim().to_string()
}

/// HEAD's parent OIDs, sorted.
fn parents_at(dir: &Path) -> Vec<String> {
    let mut parents: Vec<String> = git_stdout(dir, &["rev-parse", "HEAD^@"])
        .lines()
        .map(str::to_string)
        .collect();
    parents.sort();
    parents
}

/// A parentless commit no branch or bundle reaches: a target for foreign refs
/// that a correct import never merges.
fn throwaway_commit(dir: &Path) -> String {
    let args = [
        "-c",
        "user.name=ddb-test",
        "-c",
        "user.email=ddb-test@example.invalid",
        "commit-tree",
        "--no-gpg-sign",
        "-m",
        "test: foreign ref target",
        "HEAD^{tree}",
    ];
    git_stdout(dir, &args).trim().to_string()
}

/// `path` in the committed HEAD tree; `None` only when it is absent.
fn committed_at(dir: &Path, path: &str) -> Option<String> {
    match GitRepo::open(dir).unwrap().read_file(path) {
        Ok(content) => Some(content),
        Err(DoogatError::NotFound(_)) => None,
        Err(e) => panic!("reading {path} from HEAD failed: {e}"),
    }
}

/// Pin the repo's machine-local HLC so its next commits carry this clock.
fn seed_hlc(dir: &Path, wall_ms: u64, node: &str) {
    let hlc = crate::hlc::Hlc {
        wall_ms,
        counter: 0,
        node: node.into(),
    };
    std::fs::write(dir.join(".git/ddb-hlc"), hlc.to_string()).unwrap();
}

/// `--no-local`: a local clone copies the files of the object store, and the
/// `git fetch` of a bundle import starts a detached `git repack -d` that
/// deletes loose objects in `src` during that copy (git 2.54 and later).
fn clone_repo(src: &Path, parent: &Path) -> PathBuf {
    git_stdout(
        parent,
        &["clone", "--no-local", src.to_str().unwrap(), "repo"],
    );
    parent.join("repo")
}

/// Whether `theirs` now merges into HEAD without conflicts (fixture check).
fn mergeable(dir: &Path, theirs: &str) -> bool {
    let repo = GitRepo::open(dir).unwrap();
    let ours = repo.repo.head().unwrap().peel_to_commit().unwrap();
    let theirs = repo.repo.revparse_single(theirs).unwrap();
    let theirs = theirs.peel_to_commit().unwrap();
    !repo
        .repo
        .merge_commits(&ours, &theirs, None)
        .unwrap()
        .has_conflicts()
}

/// Every ref and its OID, sorted. Malformed records fail the test.
fn all_refs(dir: &Path) -> Refs {
    let out = git_stdout(dir, &["for-each-ref", "--format=%(objectname) %(refname)"]);
    let mut refs: Refs = out
        .lines()
        .map(|line| {
            let (oid, name) = line
                .split_once(' ')
                .filter(|(oid, name)| {
                    oid.len() == 40
                        && oid.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                        && !name.is_empty()
                })
                .unwrap_or_else(|| panic!("malformed ref record {line:?}"));
            (name.to_string(), oid.to_string())
        })
        .collect();
    refs.sort();
    refs
}

/// Every ref under `refs/remotes/bundle/`.
fn bundle_refs(dir: &Path) -> Refs {
    all_refs(dir)
        .into_iter()
        .filter(|(name, _)| name.starts_with(BUNDLE_NS))
        .collect()
}

/// The single namespace component under `refs/remotes/bundle/` that `after`
/// has and `before` lacks; it must be a 64-hex payload id.
fn new_namespace(before: &[(String, String)], after: &[(String, String)]) -> String {
    let component = |name: &str| {
        name.strip_prefix(BUNDLE_NS)
            .and_then(|rest| rest.split_once('/'))
            .map(|(ns, _)| ns.to_string())
    };
    let old: Vec<String> = before.iter().filter_map(|(n, _)| component(n)).collect();
    let mut fresh: Vec<String> = after
        .iter()
        .filter_map(|(n, _)| component(n))
        .filter(|ns| !old.contains(ns))
        .collect();
    fresh.sort();
    fresh.dedup();
    assert_eq!(
        fresh.len(),
        1,
        "exactly one new bundle namespace expected, got {fresh:?} in {after:?}"
    );
    let id = fresh.remove(0);
    assert!(
        id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "bundle namespace {id:?} must be a 64-hex payload id"
    );
    id
}

/// Full lowercase-hex SHA-256 of the tar's `objects.bundle` entry.
fn payload_id(bundle: &Path) -> String {
    use sha2::{Digest, Sha256};
    let mut archive = tar::Archive::new(std::fs::File::open(bundle).unwrap());
    for entry in archive.entries().unwrap() {
        let mut entry = entry.unwrap();
        if entry.path().unwrap().as_os_str() == "objects.bundle" {
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
            return format!("{:x}", Sha256::digest(bytes));
        }
    }
    panic!("{} has no objects.bundle entry", bundle.display());
}

struct NsFixture {
    _node1: TempDir,
    scratch: TempDir,
    node2: PathBuf,
    a_bundle: PathBuf,
    a_master: String,
    /// Every bundle ref the failed import A kept.
    a_refs: Refs,
    /// Commit no bundle reaches; the target of every planted foreign ref.
    foreign_target: String,
}

/// Node 1 and its clone node 2 share an ancestor; node 2 sets `fetch.prune`.
fn two_nodes(prune: bool) -> (TempDir, TempDir, PathBuf) {
    let node1 = TempDir::new().unwrap();
    DoogatDriver::create_repo(path_arg(node1.path())).unwrap();
    commit_at(
        node1.path(),
        "ddb/20260301000000.md",
        "---\nid: 20260301000000\ntitle: Ancestor\n---\nShared body\n",
    );
    let scratch = TempDir::new().unwrap();
    let node2 = clone_repo(node1.path(), scratch.path());
    open_driver(node1.path())
        .register_node("Node1".into())
        .unwrap();
    open_driver(&node2).register_node("Node2".into()).unwrap();
    git_stdout(&node2, &["config", "fetch.prune", &prune.to_string()]);
    (node1, scratch, node2)
}

/// Both nodes add `COLLISION`; node 1 (theirs) writes the YAML-invalid
/// loser under the strictly lower HLC and also adds A's extra doogat.
fn diverge_on_collision(node1: &Path, node2: &Path) {
    seed_hlc(node1, u64::MAX / 2, "theirsss");
    commit_at(
        node1,
        &format!("ddb/{A_EXTRA_ID}.md"),
        "---\nid: 20260303000000\ntitle: Imported A\n---\nA body\n",
    );
    commit_at(node1, COLLISION, LOSER);
    seed_hlc(node2, u64::MAX / 2 + 1_000_000, "oursssss");
    commit_at(
        node2,
        COLLISION,
        "---\nid: 20260302000000\ntitle: Winner\n---\nWinner body\n",
    );
}

/// The failed import A kept exactly its delivered `master` under its payload
/// namespace, and nothing else under `refs/remotes/bundle/`.
fn kept_a_refs(dir: &Path, a_bundle: &Path, a_master: &str) -> Refs {
    let a_refs = bundle_refs(dir);
    let expected = vec![(
        format!("{BUNDLE_NS}{}/master", payload_id(a_bundle)),
        a_master.to_string(),
    )];
    assert_eq!(
        a_refs, expected,
        "setup invalid: failed import A must keep exactly its master under its namespace"
    );
    a_refs
}

/// Import A fails on an unresolvable add/add collision; node 2 then repairs
/// the collision locally with A's exact content, without importing A.
fn failed_a_then_repaired(prune: bool) -> NsFixture {
    let (node1, scratch, node2) = two_nodes(prune);
    diverge_on_collision(node1.path(), &node2);

    let a_bundle = scratch.path().join("a.bundle.tar");
    export_full(node1.path(), &a_bundle);
    let a_master = head_at(node1.path());
    let result = import_at(&node2, &a_bundle);
    assert!(
        matches!(&result, Err(DdbError::Io { msg }) if msg.contains("bundle merge failed")),
        "setup invalid: import A must fail as a merge failure, got {result:?}"
    );
    let a_refs = kept_a_refs(&node2, &a_bundle, &a_master);

    commit_at(&node2, COLLISION, LOSER);
    assert!(
        mergeable(&node2, &a_master),
        "setup invalid: A's stale master must now merge cleanly"
    );
    let foreign_target = throwaway_commit(&node2);
    NsFixture {
        _node1: node1,
        scratch,
        node2,
        a_bundle,
        a_master,
        a_refs,
        foreign_target,
    }
}

/// Export a full bundle whose only branch is `sidecar`; returns its head.
fn export_masterless(bundle: &Path) -> String {
    let dir = TempDir::new().unwrap();
    DoogatDriver::create_repo(path_arg(dir.path())).unwrap();
    commit_at(
        dir.path(),
        SIDECAR,
        "---\nid: 20260401000000\ntitle: Sidecar\n---\nSidecar body\n",
    );
    open_driver(dir.path())
        .register_node("Node3".into())
        .unwrap();
    git_stdout(dir.path(), &["branch", "-m", "sidecar"]);
    export_full(dir.path(), bundle);
    head_at(dir.path())
}

/// Committed data after B: the local repair stands, and neither A's stale
/// master nor B's sidecar landed.
fn assert_b_merged_nothing(f: &NsFixture, prune: bool) {
    assert_eq!(
        committed_at(&f.node2, COLLISION).as_deref(),
        Some(LOSER),
        "prune={prune}: repaired local data must be unchanged"
    );
    assert_eq!(
        committed_at(&f.node2, &format!("ddb/{A_EXTRA_ID}.md")),
        None,
        "prune={prune}: B must not merge A's stale master"
    );
    assert_eq!(
        committed_at(&f.node2, SIDECAR),
        None,
        "prune={prune}: B's data must not land without a delivered master"
    );
}

/// Masterless B fails as `DdbError::Io` with the merge-failure prefix naming
/// its payload and branches, merges nothing (A's stale master included), adds
/// exactly its fetched head and leaves every other ref. Returns B's payload id.
fn masterless_b_fails(f: &NsFixture, prune: bool) -> String {
    let b_bundle = f.scratch.path().join("b.bundle.tar");
    let b_head = export_masterless(&b_bundle);
    let refs_before = all_refs(&f.node2);
    let head_before = head_at(&f.node2);

    let msg = match import_at(&f.node2, &b_bundle) {
        Err(DdbError::Io { msg }) => msg,
        other => panic!(
            "prune={prune}: masterless B must fail as DdbError::Io, never merge A's stale \
             master; got {other:?}"
        ),
    };
    assert!(
        msg.starts_with("sync: bundle merge failed:"),
        "prune={prune}: B must report a merge failure, got: {msg}"
    );
    let b_id = payload_id(&b_bundle);
    assert!(
        msg.contains(&b_id) && msg.contains("sidecar"),
        "prune={prune}: the error must name B's payload id {b_id} and delivered branch: {msg}"
    );
    assert_eq!(head_at(&f.node2), head_before, "prune={prune}: HEAD moved");
    assert_b_merged_nothing(f, prune);

    let refs_after = all_refs(&f.node2);
    assert_eq!(new_namespace(&refs_before, &refs_after), b_id);
    let mut expected = refs_before;
    expected.push((format!("{BUNDLE_NS}{b_id}/sidecar"), b_head));
    expected.sort();
    assert_eq!(
        refs_after, expected,
        "prune={prune}: B adds exactly its fetched head; A's kept refs and all others survive"
    );
    b_id
}

/// A's payload namespace id, checked against the refs the failed import kept.
fn a_payload_id(f: &NsFixture) -> String {
    let a_id = payload_id(&f.a_bundle);
    assert_eq!(new_namespace(&[], &f.a_refs), a_id);
    a_id
}

/// Legacy flat ref, sibling-prefix of A's namespace and an unrelated remote
/// ref, all at the fixture's throwaway commit that no bundle reaches.
fn plant_foreign_refs(f: &NsFixture, a_id: &str) -> Vec<String> {
    let names = vec![
        format!("{BUNDLE_NS}master"),
        format!("{BUNDLE_NS}{a_id}x/master"),
        "refs/remotes/elsewhere/feature".to_string(),
    ];
    for name in &names {
        git_stdout(&f.node2, &["update-ref", name, &f.foreign_target]);
    }
    names
}

/// Independent two-branch C, descended from node 2, imports cleanly and
/// removes exactly its own refs.
fn independent_c_succeeds(f: &NsFixture, prune: bool) {
    let dir3 = TempDir::new().unwrap();
    let node3 = clone_repo(&f.node2, dir3.path());
    open_driver(&node3).register_node("Node4".into()).unwrap();
    commit_at(
        &node3,
        &format!("ddb/{C_ID}.md"),
        "---\nid: 20260305000000\ntitle: Imported C\n---\nC body\n",
    );
    git_stdout(&node3, &["branch", "feature"]);
    let c_bundle = dir3.path().join("c.bundle.tar");
    export_full(&node3, &c_bundle);
    let c_master = head_at(&node3);
    let before = all_refs(&f.node2);

    import_at(&f.node2, &c_bundle)
        .unwrap_or_else(|e| panic!("prune={prune}: independent C must import, got {e:?}"));
    assert_eq!(
        head_at(&f.node2),
        c_master,
        "prune={prune}: C must fast-forward"
    );
    assert!(
        open_driver(&f.node2)
            .read_doogat(C_ID.into())
            .unwrap()
            .content
            .contains("title: Imported C"),
        "prune={prune}: C's doogat must be readable"
    );
    let expected: Refs = before
        .into_iter()
        .map(|(name, oid)| {
            let oid = if name == "refs/heads/master" {
                c_master.clone()
            } else {
                oid
            };
            (name, oid)
        })
        .collect();
    assert_eq!(
        all_refs(&f.node2),
        expected,
        "prune={prune}: C removes exactly its own refs; A's, B's, legacy, sibling and \
         unrelated refs survive exactly"
    );
}

/// The repaired retry of A lands as one clean merge of exactly the prior HEAD
/// and A's master: A's and C's doogats are readable, B's data stays out.
fn assert_retry_merges_only_a(f: &NsFixture, prune: bool) {
    let head_before = head_at(&f.node2);
    import_at(&f.node2, &f.a_bundle)
        .unwrap_or_else(|e| panic!("prune={prune}: the repaired retry of A failed: {e:?}"));
    let mut expected = vec![head_before, f.a_master.clone()];
    expected.sort();
    assert_eq!(
        parents_at(&f.node2),
        expected,
        "prune={prune}: the retry must merge exactly A's namespace master"
    );
    assert_eq!(committed_at(&f.node2, COLLISION).as_deref(), Some(LOSER));
    assert_eq!(
        committed_at(&f.node2, SIDECAR),
        None,
        "prune={prune}: A's retry must not merge B's data"
    );
    let driver = open_driver(&f.node2);
    assert!(
        driver
            .read_doogat(A_EXTRA_ID.into())
            .unwrap()
            .content
            .contains("title: Imported A"),
        "prune={prune}: A's imported doogat must be readable"
    );
    assert!(
        driver
            .read_doogat(C_ID.into())
            .unwrap()
            .content
            .contains("title: Imported C"),
        "prune={prune}: C's doogat must survive A's retry"
    );
}

/// Apart from `master`, the retry removed exactly A's namespace from `before`;
/// every `survivors` prefix still has a ref. Returns the refs after the retry.
fn assert_retry_cleans_only_a(
    f: &NsFixture,
    before: &[(String, String)],
    a_id: &str,
    survivors: &[String],
    prune: bool,
) -> Refs {
    let a_ns = format!("{BUNDLE_NS}{a_id}/");
    let without_master = |refs: &[(String, String)]| -> Refs {
        refs.iter()
            .filter(|(name, _)| name != "refs/heads/master")
            .cloned()
            .collect()
    };
    let after = all_refs(&f.node2);
    let expected: Refs = without_master(before)
        .into_iter()
        .filter(|(name, _)| !name.starts_with(&a_ns))
        .collect();
    assert_eq!(
        without_master(after.as_slice()),
        expected,
        "prune={prune}: the retry removes exactly A's namespace"
    );
    for name in survivors {
        assert!(
            after.iter().any(|(n, _)| n.starts_with(name.as_str())),
            "prune={prune}: {name} must survive A's retry, got {after:?}"
        );
    }
    after
}

/// Reimporting A succeeds as the existing no-op: neither HEAD nor refs move.
fn assert_reimport_is_noop(f: &NsFixture, after: &[(String, String)], prune: bool) {
    let head_before = head_at(&f.node2);
    import_at(&f.node2, &f.a_bundle)
        .unwrap_or_else(|e| panic!("prune={prune}: reimporting A failed: {e:?}"));
    assert_eq!(
        head_at(&f.node2),
        head_before,
        "prune={prune}: reimport moved HEAD"
    );
    assert_eq!(
        all_refs(&f.node2),
        after,
        "prune={prune}: reimport changed refs"
    );
}

#[test]
fn bundle_import_ffi_masterless_bundle_never_consumes_failed_bundle_refs() {
    for prune in [false, true] {
        let f = failed_a_then_repaired(prune);
        // The 00168 upgrade leftover: a flat ref at A's stale master.
        git_stdout(
            &f.node2,
            &["update-ref", &format!("{BUNDLE_NS}master"), &f.a_master],
        );
        let b_id = masterless_b_fails(&f, prune);
        assert_ne!(
            a_payload_id(&f),
            b_id,
            "prune={prune}: A and B share a namespace"
        );
    }
}

#[test]
fn bundle_import_ffi_success_preserves_sibling_and_legacy_refs() {
    for prune in [false, true] {
        let f = failed_a_then_repaired(prune);
        masterless_b_fails(&f, prune);
        plant_foreign_refs(&f, &a_payload_id(&f));
        independent_c_succeeds(&f, prune);
    }
}

// --- Contract-routed search FFI tests (PRD 00176, task 4) ---
//
// The FFI `SearchResult` record carries all 10 core fields (`fields` as
// `Vec<FieldEntry>`). `search_filtered` and `search_paginated` both decode
// their page through `PageRequest` and run `search_command`, so an
// out-of-range limit (outside `1..=10_000`) is a hard error, never a silently
// unbounded or clamped page.

/// `(key, value)` pairs of an FFI `fields` list, sorted for order-free compare.
fn field_pairs(fields: &[super::records::FieldEntry]) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = fields
        .iter()
        .map(|f| (f.key.clone(), f.value.clone()))
        .collect();
    pairs.sort();
    pairs
}

fn sorted_hit_ids(hits: &[SearchResult]) -> Vec<String> {
    let mut ids: Vec<String> = hits.iter().map(|h| h.id.clone()).collect();
    ids.sort();
    ids
}

fn owned(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// Three doogats sharing `ffifilterterm`, differing in type and tags. Soup
/// carries a `color: teal` frontmatter extra. Returns (soup, cake, note) ids.
fn seed_ffi_search_fixtures(driver: &DoogatDriver) -> (String, String, String) {
    driver.reindex().unwrap();
    let svc = driver.svc.lock().unwrap();
    let mut extra = std::collections::BTreeMap::new();
    extra.insert(
        "color".to_string(),
        crate::types::Value::String("teal".to_string()),
    );
    let soup = svc
        .create_doogat_with_extra(
            "Soup",
            &owned(&["dinner"]),
            Some("recipe"),
            "ffifilterterm soup",
            extra,
        )
        .expect("create soup")
        .meta
        .id
        .expect("soup has an id")
        .0;
    let cake = svc
        .create_doogat(
            "Cake",
            &owned(&["dinner", "sweet"]),
            Some("dessert"),
            "ffifilterterm cake",
        )
        .expect("create cake");
    let note = svc
        .create_doogat("Note", &[], None, "ffifilterterm note")
        .expect("create note");
    (soup, cake, note)
}

fn assert_ffi_validation_err(result: Result<PaginatedSearchResult, DdbError>, what: &str) {
    match result {
        Err(DdbError::Validation { .. }) => {}
        Err(other) => panic!("{what}: expected DdbError::Validation, got {other:?}"),
        Ok(page) => panic!(
            "{what}: expected an out-of-range limit to be rejected, got Ok with {} hits",
            page.hits.len()
        ),
    }
}

#[test]
fn ffi_search_result_record_carries_all_ten_core_fields() {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert("color".to_string(), "teal".to_string());
    fields.insert("size".to_string(), "large".to_string());
    let core = crate::types::SearchResult {
        id: "20260601000000".to_string(),
        title: "Record Title".to_string(),
        path: "ddb/20260601000000.md".to_string(),
        snippet: "a snippet".to_string(),
        rank: -1.5,
        updated_at: "2026-06-01T00:00:00Z".to_string(),
        tags: owned(&["alpha", "beta"]),
        doogat_type: Some("recipe".to_string()),
        fields: Some(fields),
        created_at: Some("2026-05-31".to_string()),
    };

    let record: SearchResult = core.into();

    assert_eq!(record.id, "20260601000000");
    assert_eq!(record.title, "Record Title");
    assert_eq!(record.path, "ddb/20260601000000.md");
    assert_eq!(record.snippet, "a snippet");
    assert_eq!(record.rank, -1.5);
    assert_eq!(record.updated_at, "2026-06-01T00:00:00Z");
    assert_eq!(record.tags, owned(&["alpha", "beta"]));
    assert_eq!(record.doogat_type.as_deref(), Some("recipe"));
    assert_eq!(
        field_pairs(&record.fields),
        vec![
            ("color".to_string(), "teal".to_string()),
            ("size".to_string(), "large".to_string()),
        ],
        "every core field entry must reach the FFI record as a FieldEntry"
    );
    assert_eq!(record.created_at.as_deref(), Some("2026-05-31"));
}

#[test]
fn ffi_search_filtered_by_type_returns_only_matching_hits_with_full_field_set() {
    let (_tmp, driver) = fresh_driver();
    let (soup, _cake, _note) = seed_ffi_search_fixtures(&driver);

    let page = driver
        .search_filtered(
            "ffifilterterm".into(),
            Some(10),
            Some(0),
            Some(owned(&["recipe"])),
            None,
        )
        .expect("type-filtered search must succeed");

    assert_eq!(sorted_hit_ids(&page.hits), vec![soup.clone()]);
    assert_eq!(page.total_count, 1, "total must respect the types filter");

    let hit = &page.hits[0];
    assert_eq!(hit.title, "Soup");
    assert!(!hit.path.is_empty(), "path must be populated");
    assert!(!hit.snippet.is_empty(), "snippet must be populated");
    assert!(!hit.updated_at.is_empty(), "updated_at must be populated");
    assert_eq!(hit.doogat_type.as_deref(), Some("recipe"));
    assert_eq!(hit.tags, owned(&["dinner"]));
    assert!(
        field_pairs(&hit.fields).contains(&("color".to_string(), "teal".to_string())),
        "frontmatter extra must reach the FFI hit's fields, got {:?}",
        field_pairs(&hit.fields)
    );
    assert!(
        hit.created_at.is_some(),
        "created_at must be populated from the doogat's date"
    );
}

#[test]
fn ffi_search_filtered_by_tag_returns_only_tagged_hits() {
    let (_tmp, driver) = fresh_driver();
    let (_soup, cake, _note) = seed_ffi_search_fixtures(&driver);

    let page = driver
        .search_filtered(
            "ffifilterterm".into(),
            Some(10),
            Some(0),
            None,
            Some("sweet".into()),
        )
        .expect("tag-filtered search must succeed");

    assert_eq!(sorted_hit_ids(&page.hits), vec![cake]);
    assert_eq!(page.total_count, 1, "total must respect the tag filter");
    assert!(
        page.hits
            .iter()
            .all(|h| h.tags.contains(&"sweet".to_string())),
        "every hit must carry the filtered tag"
    );
}

#[test]
fn ffi_search_filtered_without_limit_or_offset_applies_page_request_defaults() {
    let (_tmp, driver) = fresh_driver();
    {
        let svc = driver.svc.lock().unwrap();
        for i in 0..51u32 {
            let id = format!("20260601{:02}{:02}00", i / 60, i % 60);
            let content =
                format!("---\nid: {id}\ntitle: Default {i}\n---\nffidefaultterm body {i}\n");
            svc.repo
                .commit_file(&format!("ddb/{id}.md"), &content, "add default fixture")
                .unwrap();
        }
    }
    driver.reindex().unwrap();

    let page = driver
        .search_filtered("ffidefaultterm".into(), None, None, None, None)
        .expect("search with default page must succeed");

    assert_eq!(page.total_count, 51, "all 51 fixtures must match");
    assert_eq!(
        page.hits.len(),
        50,
        "an absent limit must default to PageRequest::DEFAULT_LIMIT (50)"
    );

    let explicit = driver
        .search_filtered("ffidefaultterm".into(), Some(50), Some(0), None, None)
        .expect("explicit first page must succeed");
    assert_eq!(
        page.hits.iter().map(|h| &h.id).collect::<Vec<_>>(),
        explicit.hits.iter().map(|h| &h.id).collect::<Vec<_>>(),
        "an absent offset must default to 0 (the first page)"
    );
}

#[test]
fn ffi_search_filtered_rejects_out_of_range_limit() {
    let (_tmp, driver) = fresh_driver();
    seed_ffi_search_fixtures(&driver);

    assert_ffi_validation_err(
        driver.search_filtered("ffifilterterm".into(), Some(0), None, None, None),
        "search_filtered limit 0",
    );
    assert_ffi_validation_err(
        driver.search_filtered("ffifilterterm".into(), Some(10_001), None, None, None),
        "search_filtered limit 10_001",
    );
}

#[test]
fn ffi_search_paginated_rejects_out_of_range_limit() {
    let (_tmp, driver) = fresh_driver();
    seed_ffi_search_fixtures(&driver);

    assert_ffi_validation_err(
        driver.search_paginated("ffifilterterm".into(), 0, 0),
        "search_paginated limit 0",
    );
    assert_ffi_validation_err(
        driver.search_paginated("ffifilterterm".into(), 10_001, 0),
        "search_paginated limit 10_001",
    );
}

// --- search_paginated/search_filtered warning-forwarding tests (PRD 00176, task 8) ---
//
// `search_command` already collects per-file reindex-skip warnings into
// `AppOutput::warnings` on the same `rebuild_if_stale` path `reindex()` warns
// through. `search_paginated`/`search_filtered` must surface them on
// `PaginatedSearchResult.warnings` (as `RebuildWarningRecord`-shaped entries,
// same `code`/`message` fields `reindex()` already puts on `RebuildReport.warnings`),
// not discard them.

const VALID_DOOGAT_FFIWARN: &str = "---
title: FfiWarn Doogat
---
ffiwarnterm body
";

#[test]
fn search_paginated_surfaces_reindex_skip_warning_for_poison_file() {
    let (_tmp, driver) = fresh_driver();
    let poison_path = "ddb/20260101000010.md";
    commit_doogat(&driver, poison_path, POISON_DOOGAT_UNCLOSED_BRACKET);
    commit_doogat(&driver, "ddb/20260101000011.md", VALID_DOOGAT_FFIWARN);

    let page = driver
        .search_paginated("ffiwarnterm".into(), 10, 0)
        .expect("search_paginated must succeed despite the poison file");

    let warning = page
        .warnings
        .iter()
        .find(|w| w.message.contains(poison_path))
        .expect("search_paginated should surface a reindex-skip warning naming the poison file");
    assert_eq!(warning.code, "REINDEX_SKIPPED_FILES");
}

#[test]
fn search_filtered_surfaces_reindex_skip_warning_for_poison_file() {
    let (_tmp, driver) = fresh_driver();
    let poison_path = "ddb/20260101000012.md";
    commit_doogat(&driver, poison_path, POISON_DOOGAT_UNCLOSED_BRACKET);
    commit_doogat(&driver, "ddb/20260101000013.md", VALID_DOOGAT_FFIWARN);

    let page = driver
        .search_filtered("ffiwarnterm".into(), None, None, None, None)
        .expect("search_filtered must succeed despite the poison file");

    let warning = page
        .warnings
        .iter()
        .find(|w| w.message.contains(poison_path))
        .expect("search_filtered should surface a reindex-skip warning naming the poison file");
    assert_eq!(warning.code, "REINDEX_SKIPPED_FILES");
}

#[test]
fn bundle_import_ffi_retry_cleans_only_its_payload_namespace() {
    for prune in [false, true] {
        let f = failed_a_then_repaired(prune);
        let b_id = masterless_b_fails(&f, prune);
        let a_id = a_payload_id(&f);
        let mut survivors = plant_foreign_refs(&f, &a_id);
        survivors.push(format!("{BUNDLE_NS}{b_id}/"));
        independent_c_succeeds(&f, prune);

        let before = all_refs(&f.node2);
        assert_retry_merges_only_a(&f, prune);
        let after = assert_retry_cleans_only_a(&f, &before, &a_id, &survivors, prune);
        assert_reimport_is_noop(&f, &after, prune);
    }
}
