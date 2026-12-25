# Design: 00252 harden unique_together evolution

## Architecture fit

The work stays in the SQL engine adapter (`ddb-core/src/sql_engine/`). It reuses the materializer (`ddb-core/src/indexer/materialize/`) for value extraction and column typing, so that the check and the rebuild cannot disagree. No domain type, transport or response shape changes.

One correction to the PRD premise: `materialize_row` (`rows.rs`) writes with `INSERT OR REPLACE`, and `drop_and_create_materialized_table` creates the unique index before the rows are inserted. So a duplicate does not make the rebuild fail. SQLite deletes the earlier row, and the index silently loses a document that git still holds. The pre-commit check is therefore the only guard. A test that expects a raw SQLite error from the old code will instead see success.

## Module placement

Edits:
- `ddb-core/src/sql_engine/ddl/unique_ops.rs`: new check; delete `live_table_columns` and `live_probe_column`.
- `ddb-core/src/sql_engine/mod.rs`: in `TransactionBuffer`, replace `column_renames` with `unique_adds`.
- `ddb-core/src/sql_engine/ddl/rename.rs`: delete the `column_renames.push` block (no other reader); table and column rename guards.
- `ddb-core/src/sql_engine/ddl/drop.rs`: `DROP TABLE` guard.
- `ddb-core/src/sql_engine/ddl/alter.rs`: `DROP COLUMN` guard; `update_typedef` order inside a transaction.
- `ddb-core/src/sql_engine/transaction.rs`: re-check before the git commit.
- `ddb-core/src/service/sql.rs`: `begin_transaction` refreshes the index; one existing test moves its stale setup.
- `ddb-core/src/sql_engine/tests/unique_constraint.rs`: update where a test or comment names the deleted helpers.
- `ddb-core/src/indexer/materialize/schema_helpers.rs`, `materialize/mod.rs`, `indexer/mod.rs`: widen visibility, extract `sql_column_type`.
- `ddb-core/src/service/mod.rs`: register the test module under `#[cfg(test)]`.
- `tests/e2e/smoke_sql.rs`, `docs/src/technical/schema-apply.md`, `docs/src/technical/sql-engine.md`, `CHANGELOG.md`.

New: `ddb-core/src/service/unique_evolution_tests.rs`.

REST leg: conditional (changed 2026-12-25; the earlier text skipped it). When this design was written, `tests/e2e/conformance/driver_rest.rs` did not exist, because PRD 00175 was stalled in `hold/`. PRD 00175 is back in the backlog and runs before this PRD. Re-check at planning time with `rg --files tests/e2e/conformance/driver_rest.rs`. If the file exists, plan the REST task of the PRD as it is written there: it names each edit (`workflows.rs`, `cross_driver_schema_apply.rs`, and the missing step arms of `driver_rest.rs`), and it needs no design beyond that text. If the file does not exist, those files stay unchanged and the task is reported as skipped.

## Interfaces & contracts

In `materialize/mod.rs`, used by `build_column_definitions` and by the check:

```rust
pub(crate) fn sql_column_type(data_type: &str) -> &'static str
// "INTEGER" | "BOOLEAN" -> "INTEGER", "REAL" -> "REAL", anything else -> "TEXT" (case-insensitive)
```

`extract_column_values` (`schema_helpers.rs`) becomes `pub(crate)` and is re-exported to `sql_engine` through `materialize/mod.rs` and `indexer/mod.rs`. Its signature is unchanged:

```rust
pub(crate) fn extract_column_values(schema: &TableSchema, id: &str, doogat: &ParsedDoogat, updated_at: Option<String>) -> (Vec<String>, Vec<String>, Vec<Option<String>>)
```

The returned names are quoted for non-core columns (`"name"`) and bare for `id`, `title`, `date`, `updated_at`.

In `unique_ops.rs`:

```rust
pub(in crate::sql_engine) fn check_unique_tuple(&self, schema: &TableSchema, columns: &[String]) -> Result<()>
```

- Documents: `SELECT id, path, updated_at FROM doogats WHERE type = ?1 ORDER BY path ASC`, with `?1 = schema.table_name`, then drop rows with `path.starts_with("ddb/_conflicts/")` in Rust. The query deliberately has no `NOT LIKE` clause: `_` is a LIKE wildcard, so `'ddb/_conflicts/%'` also excludes real folders such as `ddb/xconflicts/`. The check must see a superset of every rebuild path. Row errors propagate (`collect::<rusqlite::Result<Vec<_>>>()?`).
- Fresh index: `DoogatService::begin_transaction` (`service/sql.rs`) calls `self.ensure_fresh()?` before `BEGIN` (logging any returned reindex warnings with `tracing::warn!`), as `execute_sql` already does outside a transaction. Without this, a document committed before the transaction and not yet indexed escapes both checks. Refresh stays off inside an open transaction. The existing test `service/sql.rs::execute_sql_inside_open_transaction_does_not_refresh_index` makes the index stale before `begin_transaction()`; move that stale setup to after `begin_transaction()` and keep its assertion. This is an intended behavior change, not a weakened test. Also test a duplicate under a `ddb/xconflicts/` folder. Test: a duplicate committed with raw git before `begin_transaction` fails the add with `UNIQUE_VIOLATION`.
- Content: `self.read_content(path)?` (sees buffered writes and deletes), then `parser::parse(&content, path)?`.
- Values: `extract_column_values`, then pick each tuple column by name (surrounding `"` trimmed, ASCII case-insensitive). A tuple column that the schema does not yield is `DoogatError::SqlEngine("column not found: {col}")`.
- Grouping: `CREATE TEMP TABLE _ddb_unique_probe (c0 <type>, c1 <type>, ...)`, where `<type>` is `sql_column_type` of the schema column (`TEXT` for a core column). This gives the same type affinity as the rebuilt table. Insert each tuple with bound parameters. Count `SELECT COUNT(*) FROM (SELECT 1 FROM _ddb_unique_probe WHERE c0 IS NOT NULL AND ... GROUP BY c0, ... HAVING COUNT(*) > 1)`.
- The temp table is dropped on success and on error (run the body in a closure or helper, then `DROP TABLE`). A drop error propagates when the body succeeded.
- The only identifiers in SQL text are the generated `_ddb_unique_probe` and `c<n>`. No user identifier is formatted into SQL, which satisfies the `escape_sql_ident` rule without a call.
- `count > 0` returns `DoogatError::Structured { code: codes::UNIQUE_VIOLATION, message: "cannot add unique constraint ({cols}) on {table}: {n} duplicate group(s) exist; remove duplicates and retry", context: vec![] }` (message text unchanged).

`handle_add_unique_constraint` keeps its signature. Order: load schema, validate columns, return early if already present, `check_unique_tuple`, push the constraint, `update_typedef`, then if a transaction is open push `(table_name, columns)` to `buf.unique_adds`, then `rematerialize_or_defer`.

`TransactionBuffer`:

```rust
pub unique_adds: Vec<(String, Vec<String>)>, // constraints added in this transaction
```

`handle_commit`, before `commit_batch`: clone `buf.unique_adds`; for each `(table, columns)`:
1. `let schema = self.load_schema(table)?` (no skip: the table cannot vanish or change name, see the guard below); skip when `schema.unique_together` no longer holds that column set (dropped later).
2. `self.check_unique_tuple(&schema, &columns)?`.

Guard for table-level DDL: `handle_rename_table` (`ddl/rename.rs`) and the `DROP TABLE` handler (`ddl/drop.rs`) commit to git immediately, even inside a transaction, so they would publish or orphan a buffered constraint before the re-check. Both return `DoogatError::SqlEngine("cannot rename or drop a table after ADD UNIQUE in the same transaction; commit first")` as their first statement when `self.txn` holds a non-empty `unique_adds`. Add `ddl/drop.rs` and `service/sql.rs` to the edited files, with one test for each statement (HEAD unchanged). The guard applies to any table and lasts until the transaction ends, also after a later `DROP UNIQUE`; document it in `sql-engine.md`.

Guard for a constrained column: `handle_rename_column` returns `DoogatError::SqlEngine("cannot rename a column after ADD UNIQUE on it in the same transaction; commit first")` before any change when a `unique_adds` entry for `table_name` contains `old_name`. Without it, renaming `a` away and `b` to `a` moves the unchecked constraint onto other data. Apply order (`DropUnique`, `Rename`, `AddColumn`, `AddUnique`, `DropColumn`) is unaffected. Test the name reuse.

The same guard covers `DROP COLUMN` (the `DropColumn` arm of `handle_alter_table`, `ddl/alter.rs`): dropping `a` and renaming `b` to `a` would move the constraint too. Both guards apply only while the constraint is still active, so `DROP UNIQUE` first lifts them: they test the entry against `schema.unique_together` of the current typedef, not only `unique_adds`. Message for drop: `cannot drop a column after ADD UNIQUE on it in the same transaction; drop the constraint or commit first`. In apply, `DropColumn` of a column that the same plan constrains now fails at that op, inside `SCHEMA_APPLY_PARTIAL`. Test drop-and-reuse, and DROP UNIQUE then DROP COLUMN.

Failure atomicity in `update_typedef` (`ddl/alter.rs`): inside a transaction, run `self.index.index_doogat(&parsed)?` before pushing the `PendingWrite`, so a failed statement leaves no typedef write in the buffer for a later COMMIT to publish. The non-transaction order stays (commit, then index).

An error returns before any git write and leaves the transaction open, as other pre-commit errors do; the caller can fix the rows or roll back.

`handle_drop_unique_constraint` is unchanged.

## Data flow

1. `ADD UNIQUE` reaches the handler (raw SQL or the apply's rendered SQL).
2. `load_schema` returns the final typedef of the open transaction (buffered write wins).
3. The check reads every document of the type through `read_content`, computes values with the materializer's function, and groups them in a temp table.
4. Violation: error; no typedef write, no commit. Inside apply, the transaction rolls back and the error is wrapped as `SCHEMA_APPLY_PARTIAL`.
5. Success: typedef write (buffered or committed), then rebuild now or at commit.
6. At commit, constraints added in the transaction are checked again, because rows written after the `ADD UNIQUE` are not stopped by the not-yet-rebuilt live table.

Renamed and reused column names need no map: a transaction rename buffers the rewritten documents, and the check reads those.

## Reuse inventory

- `ddb-core/src/indexer/materialize/schema_helpers.rs::extract_column_values`: per-document column values, including zones, booleans, references and core columns.
- `ddb-core/src/indexer/materialize/mod.rs::build_column_definitions`: holds the type mapping; extract it as `sql_column_type`.
- `ddb-core/src/sql_engine/mod.rs::read_content`: buffer-aware document read.
- `ddb-core/src/sql_engine/ddl/mod.rs::load_schema`: buffer-aware typedef.
- `tables.rs::populate_materialized_table`: the document query to copy.
- Existing coverage: `ddb-core/src/sql_engine/tests/unique_constraint.rs` (includes the twice-renamed case).

## Alternatives considered

1. Smallest diff: keep the live-table query, return errors, fix the rename replay. Rejected: the live table never holds frontmatter-only keys (stub 00242), and after a deferred rebuild it is stale.
2. Trial rebuild: run `rematerialize_type` under a savepoint with an overlay `DoogatSource` over the buffer. Rejected: `INSERT OR REPLACE` swallows the duplicate, so it detects nothing without changing the materializer's insert for every caller.
3. Chosen: extract values from documents with the materializer's function and group them in a typed temp table. About the same size as the code it deletes (two probe functions and the rename map).

## Risks & edge cases

- Cost: one read and parse per document of the type, once per add and once more at commit. The rebuild that follows does the same. Record the time for 1,000 documents.
- A column default is not applied by the materializer and `ADD COLUMN` does not write it to documents, so the PRD test (2) premise is expected to fail: the rebuilt rows hold NULL and the add succeeds. The test re-checks and records this.
- Affinity: `"1"` and `"01"` in an INTEGER column are duplicates, as in the real index.
- Out of scope, pre-existing: `INSERT OR REPLACE` in the materializer can drop rows for duplicates that arrive by sync or hand edit. Record it as a deferred finding.
- Out of scope, pre-existing: `RENAME COLUMN` does not rewrite `unique_together`. Inside a transaction that added the constraint, the column guard rejects the rename.
- Likely next changes: check all constraints on row writes inside a transaction (today only constraints added in the transaction are re-checked); make the materializer report conflicts instead of replacing.

## Test strategy outline

`unique_evolution_tests.rs`, through `DoogatService`: the six PRD tests, plus `add_unique_then_duplicate_insert_in_one_transaction_fails_at_commit` (HEAD unchanged). Test (4) covers chained renames in both directions. The old code's failure mode for duplicates is silent success, not a SQLite error. Also a CLI smoke `smoke_add_unique_rejects_duplicates`. Run `cargo test -p ddb-e2e` at the end, since a code path is replaced.

## Review log
- non-blocker: a failed `commit_transaction` (service, apply, FFI) drops the buffer and rolls back; only `execute_sql("COMMIT")` / `execute_batch` leave the transaction open. The commit-time test must state which call it uses.
- non-blocker: a commit-time failure in apply (e.g. `DropColumn` of a constrained column) is not wrapped as `SCHEMA_APPLY_PARTIAL`; HEAD stays unchanged.
- non-blocker: Alternative 1 overstates: a full rebuild does infer frontmatter-only keys into the live table. Test (1) must refresh before the raw git commits and not reindex after them, or the old code passes it.
- non-blocker: the check sees only indexed documents and runs outside the repo write lock (both pre-existing). The docs must not say "never out of sync".
- non-blocker: `CREATE TABLE ... UNIQUE` over existing typeless documents has the same defect; out of scope, record as a deferred item at PRD end.
- non-blocker: the `INSERT OR REPLACE` index row loss for synced or hand-edited duplicates needs a deferred item (batch deferred JSON) and a sentence in `schema-apply.md`.
- non-blocker: delete-then-reinsert of one path in one transaction disagrees between `read_content` and `handle_commit` (pre-existing, very narrow).
- question: run the re-check as the first statement of `handle_commit` (borrow order); decode `updated_at` as `Option<String>`.
dispatch 1 (claude): cardinal-sin 0, blocker 1, non-blocker 7, question 1
- non-blocker: the table-level guard changes raw behavior beyond the PRD; documented and tested (unrelated table, ADD then DROP).
- non-blocker: constraints `(a_b, c)` and `(a, b_c)` produce the same index name, so only one is enforced; pre-existing, record as a deferred item.
- non-blocker: buffered `read_content` lookups are quadratic after a rename; benchmark the 1,000-document chained-rename case.
- question: immediate git writers in the SQL engine are only DROP TABLE and RENAME TO (all other commit calls are behind `txn` checks); the implementer confirms.
- question: merged schemas keep typedef columns' type and zone (`merge_schemas` only appends), so the probe matches; pin with a numeric-looking TEXT case.
dispatch 2 (codex): cardinal-sin 0, blocker 4, non-blocker 3, question 2
- note: codex shell access fails nested on this host, so dispatches 2 and 3 reviewed inlined sources.
- note: the three dispatch 3 blockers (leftover NOT LIKE in the SQL, existing stale-index test, DROP COLUMN bypass) are fixed in the text above; no reviewer re-checked those fixes.
- note: this supersedes the "DropColumn" non-blocker above, which now fails at the op.
dispatch 3 (codex): cardinal-sin 0, blocker 3, non-blocker 0, question 0
- note 2026-12-25, attended session (claude, not a codex dispatch): the three dispatch 3 fixes were read against the code. Each names code that exists and the fixes agree with each other: the rebuild query in `tables.rs:122` has the `NOT LIKE` that the check now avoids; `begin_transaction` (`service/sql.rs:91`) has no refresh today and `execute_sql_inside_open_transaction_does_not_refresh_index` (`service/sql.rs:273`) sets the stale state before it, so the test must move that setup; `DROP TABLE` (`ddl/drop.rs:120`) and `RENAME TO` (`ddl/rename.rs:68`) commit at once, and the `DropColumn` arm is in `handle_alter_table` (`ddl/alter.rs:91`). No new blocker found. The code review of the build is the cross-model check of these fixes.
- note 2026-12-25: the REST leg changed from skipped to conditional (see "Module placement"); the files `ddl/drop.rs`, `ddl/alter.rs`, `service/sql.rs` and `tests/unique_constraint.rs` were added to the edit list, as the text below it already required.
