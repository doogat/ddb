---
catchup: force
design: run
default_model: opus
model_tier_rationale: the pre-commit duplicate check is a new predicate over document values, on a path where a wrong answer leaves git and the index in disagreement; catchup forced because 00250 and 00251 change the schema-apply docs and ddb-core/src/sql_engine/mod.rs just before
---

# Harden unique_together Evolution Before Release

Source: hold stubs 00237-00243 (review findings against PRD 00184, parked at the review cap on 2026-10-20), triaged 2026-12-12.

**Design:** a reviewed design exists at `docs/dev/project-management/designs/00252-harden-unique-together-evolution-v1-design.md` (2026-12-25). It is binding for the mechanism, the guards and the test notes. Where it differs from this PRD, the design wins, except for the REST leg: re-check that premise at planning time.

**Resume note (2026-12-25):** the plan gate stopped this PRD (rule: module drift), because the file tree below omitted files that the design must change. The tree is now complete against the plan of 2026-12-25 (`docs/dev/project-management/autopilot/split-notes/00252-harden-unique-together-evolution-v1.md`). One premise of the Problem Statement was wrong and is corrected in place (first bullet).

## Overview

### Problem Statement
PRD 00184 shipped `unique_together` evolution on existing types. The code is on `master` and in the CHANGELOG `[Unreleased]` section, with five high review findings open. Each one was checked against the code on 2026-12-12 and is still present:

- **Git can declare a constraint the index cannot build (stub 00240).** `handle_add_unique_constraint` skips the duplicate check when any column of the tuple is not on the live table (`ddb-core/src/sql_engine/ddl/unique_ops.rs:70-112`). `handle_commit` then writes the typedef to git before it rebuilds the table (`ddb-core/src/sql_engine/transaction.rs:31-72`).
  - Corrected 2026-12-25: the rebuild does not fail on a duplicate. It calls `create_unique_indexes` before it inserts the rows (`ddb-core/src/indexer/materialize/tables.rs:43`). It writes each row with `INSERT OR REPLACE`, built right after `extract_column_values` (`ddb-core/src/indexer/materialize/rows.rs:135-138`), so SQLite deletes the earlier row. The statement succeeds, git holds the constraint and both documents, and the index silently holds only one of them. The caller gets no error at all.
- **A column absent from SQLite is not empty (stub 00242).** Documents can carry a frontmatter key before the column is declared. The duplicate check reads only the live table (`ddb-core/src/sql_engine/ddl/unique_ops.rs:122-128`), so it never sees those values.
- **A failed query looks like "all columns are new" (stub 00241).** `live_table_columns` turns a failed `PRAGMA` into an empty list and drops row errors (`ddb-core/src/sql_engine/ddl/unique_ops.rs:21-30`). The check is then skipped without a trace.
- **A reused column name probes the wrong data (stub 00243).** `live_probe_column` tests the live name before it replays the renames (`ddb-core/src/sql_engine/ddl/unique_ops.rs:42-68`). After `b` is renamed to `c` and `a` is renamed to `b`, a constraint on `b` checks the old `b` data, not the old `a` data.
- **The raw grammar is undocumented (stub 00238).** The apply path renders the ops as `ALTER TABLE ... ADD UNIQUE (...)` and `ALTER TABLE ... DROP UNIQUE (...)`, and `try_custom_ddl` accepts both from any SQL caller (the `re_add_unique` and `re_drop_unique` arms, `ddb-core/src/sql_engine/mod.rs:247-268`). The docs describe them only as apply output. A raw drop does not pass the destructive gate (`allow_destructive`), which only `apply_schema` has (`ddb-core/src/service/schema_apply.rs:84-92`).
- **REST has no conformance leg (stub 00239).** Both index-evolution fixtures run on CLI and GraphQL only (`tests/e2e/conformance/workflows.rs:349` and `tests/e2e/conformance/workflows.rs:433`), while PRD 00184 marks REST Guaranteed.

`docs/src/technical/schema-apply.md:121-125` says the typedef is never left out of sync with the materialized table. The first two findings show cases where it is.

### Target Users
Downstream apps that manage schemas declaratively. jink PRD 00033 (declarative schema apply) uses `unique_together` and must not ship on a path that can leave git and the index in disagreement. Maintainers, who must clear these findings before the 00184 work is released.

### Success Metrics
- An add-unique op never reaches git when the documents violate the constraint. The six named tests in Phase 1 pass.
- The error for such an op carries `UNIQUE_VIOLATION` (inside `SCHEMA_APPLY_PARTIAL` on the apply path), never a raw SQLite message.
- `ALTER TABLE ... ADD UNIQUE` and `ALTER TABLE ... DROP UNIQUE` are documented as SQL statements.
- Stubs 00237-00243 each name this PRD as their owner (done at triage) and close when it ships.

## Functional Decomposition

### Capability: Pre-commit uniqueness validation
The duplicate check must use the same values the rebuilt table will hold, and it must run before anything reaches git.

#### Feature: Validate against effective document values
- **Description**: The duplicate check for an added constraint reads each document's effective tuple, not the live SQLite table.
- **Inputs**: the type name, the tuple's column names, the final typedef of the open transaction, and every document of the type, with buffered writes and deletes applied.
- **Outputs**: `Ok`, or a `UNIQUE_VIOLATION` error that names the constraint and the number of duplicate groups.
- **Behavior**: For each document, compute the value of each tuple column the way `rematerialize_type` will (`ddb-core/src/indexer/materialize/tables.rs:148`), under the final typedef. A tuple with a NULL member is exempt, as it is in a SQLite unique index. Two documents with the same non-NULL tuple fail the op. The design phase picks the mechanism and records it. It must hold for a new column, a renamed column, a reused column name, and a key that exists only in frontmatter. `live_table_columns` and `live_probe_column` may be deleted if the new check does not need them. If either stays, it returns a `Result` and propagates every error.

#### Feature: Keep git and the index in agreement
- **Description**: A failed add-unique op leaves `HEAD` and the typedef unchanged.
- **Inputs**: an apply or a raw statement whose constraint the documents violate.
- **Outputs**: an error; no commit; no `unique_together` entry in the typedef.
- **Behavior**: The check above runs inside the handler, before `update_typedef`. The design adds what the handler check alone cannot give: a second check at commit for each constraint that the transaction added (rows written after the `ADD UNIQUE` are not stopped by the table that is not yet rebuilt), guards that reject `RENAME TO`, `DROP TABLE`, and a rename or drop of a constrained column after an `ADD UNIQUE` in the same transaction, and an index refresh in `begin_transaction`. Without them a transaction can publish a violated constraint.

### Capability: Raw unique DDL as a documented surface
Decided at triage, 2026-12-12, and confirmed by the maintainer on 2026-12-13: the two statements are imperative DDL, like `ALTER TABLE ... SET SINGLETON` and `ALTER TABLE ... DROP COLUMN`. The destructive gate belongs to the declarative apply and does not apply to raw SQL. Rejected: hiding the grammar (the apply path executes rendered SQL, so this needs a second execution route) and gating a raw drop (raw SQL has no flag to carry the consent, and a raw `DROP COLUMN` is not gated).

#### Feature: Document and pin the raw statements
- **Description**: The docs list both statements, and tests pin their behavior for a raw SQL caller.
- **Inputs**: `ALTER TABLE t ADD UNIQUE (a, b)` and `ALTER TABLE t DROP UNIQUE (a, b)` through `execute_sql`.
- **Outputs**: add: the constraint is enforced, or a `UNIQUE_VIOLATION` error. Drop: the constraint is gone and a duplicate insert succeeds.
- **Behavior**: No behavior change beyond the validation above. Every identifier that `ddb-core/src/sql_engine/ddl/unique_ops.rs` puts into SQL text goes through `escape_sql_ident` (`ddb-core/src/indexer/filter.rs:7`).

### Capability: REST conformance
#### Feature: Run the index-evolution fixtures on REST
- **Description**: The two index-evolution fixtures include the REST driver.
- **Inputs**: the REST conformance driver that backlog PRD 00175 builds.
- **Outputs**: `InterfaceId::Rest` in each fixture's `interfaces`, and REST assertions beside the CLI and GraphQL ones.
- **Behavior**: Premise: `tests/e2e/conformance/driver_rest.rs` exists. If it does not exist at execution time, skip this feature and report it. Do not build the driver here; add to it only the `StepOp::SchemaApply` and `StepOp::CreateDoogat` arms that the two fixtures need, if it lacks them. REST has no SQL route (grounded 2026-12-13: the REST router in `ddb-server/src/rest.rs` serves the doogat routes and the schema apply route only). So the three `StepOp::ExecuteSql` insert steps of `index_evolution_duplicate_enforcement_and_drop` change to `StepOp::CreateDoogat` on the same type and field. The fixture keeps its meaning: the typed create path rejects a duplicate with `unique_violation` (`ddb-core/src/service/create.rs`).

## Structural Decomposition

### Repository Structure

```
ddb-core/src/sql_engine/ddl/unique_ops.rs        # Maps to: Validate against effective document values; Keep git and the index in agreement
ddb-core/src/sql_engine/ddl/rename.rs            # table and column rename guards; delete the column_renames push
ddb-core/src/sql_engine/ddl/drop.rs              # DROP TABLE guard
ddb-core/src/sql_engine/ddl/alter.rs             # DROP COLUMN guard; update_typedef indexes before it buffers, inside a transaction
ddb-core/src/sql_engine/mod.rs                   # TransactionBuffer: unique_adds replaces column_renames
ddb-core/src/sql_engine/transaction.rs           # second check before the git commit
ddb-core/src/sql_engine/tests/unique_constraint.rs  # existing engine tests; update where they name the deleted helpers
ddb-core/src/service/sql.rs                      # begin_transaction refreshes the index; one existing test moves its stale setup
ddb-core/src/service/unique_evolution_tests.rs   # NEW: service-level regression tests
ddb-core/src/service/mod.rs                      # registers the test module
tests/e2e/smoke_sql.rs                           # Maps to: Document and pin the raw statements (CLI smoke)
tests/e2e/conformance/workflows.rs               # Maps to: Run the index-evolution fixtures on REST
tests/e2e/conformance/cross_driver_schema_apply.rs  # REST assertions
tests/e2e/conformance/driver_rest.rs             # from 00175; only the step arms the two fixtures need, if it lacks them
ddb-core/src/indexer/materialize/mod.rs          # sql_column_type, taken out of build_column_definitions; re-export
ddb-core/src/indexer/materialize/schema_helpers.rs  # extract_column_values becomes pub(crate)
ddb-core/src/indexer/materialize/tables.rs       # only if the design reuses the value function and must widen its visibility
ddb-core/src/indexer/mod.rs                      # re-export for the SQL engine
docs/src/technical/schema-apply.md               # corrects the consistency paragraph
docs/src/technical/sql-engine.md                 # documents ADD UNIQUE and DROP UNIQUE
CHANGELOG.md                                     # Fixed entry
```

### Module: unique_ops
- **Maps to capability**: Pre-commit uniqueness validation; Raw unique DDL as a documented surface
- **Location**: `ddb-core/src/sql_engine/ddl/unique_ops.rs`; the guards and the second check in `ddb-core/src/sql_engine/ddl/{rename,drop,alter}.rs`, `ddb-core/src/sql_engine/{mod,transaction}.rs` and `ddb-core/src/service/sql.rs`; visibility changes only in `ddb-core/src/indexer/materialize/` and `ddb-core/src/indexer/mod.rs`
- **Responsibility**: add and drop a `unique_together` constraint; reject an add that the documents violate, before any typedef write and again at commit.
- **Exports**: `handle_add_unique_constraint`, `handle_drop_unique_constraint` (signatures unchanged); `check_unique_tuple` and `sql_column_type` (crate-internal, signatures in the design).
- **New symbols**: `check_unique_tuple`, `sql_column_type`

### Module: unique_evolution_tests
- **Maps to capability**: Pre-commit uniqueness validation; Raw unique DDL as a documented surface
- **Location**: `ddb-core/src/service/unique_evolution_tests.rs`, registered in `ddb-core/src/service/mod.rs`
- **Responsibility**: regression tests through `DoogatService`, in a new file because `ddb-core/src/service/schema_apply.rs` is already above the 800-line limit.
- **Exports**: none.
- **New symbols**: `unique_evolution_tests`, `add_unique_rejects_duplicates_held_only_in_frontmatter`, `add_unique_over_defaulted_new_column_rejects_duplicates`, `failed_add_unique_leaves_head_and_typedef_unchanged`, `add_unique_after_chained_renames_checks_the_renamed_data`, `raw_add_unique_reports_unique_violation`, `raw_drop_unique_lifts_enforcement`, `add_unique_then_duplicate_insert_in_one_transaction_fails_at_commit`

### Module: e2e and conformance
- **Maps to capability**: Raw unique DDL as a documented surface; REST conformance
- **Location**: `tests/e2e/smoke_sql.rs`, `tests/e2e/conformance/workflows.rs`, `tests/e2e/conformance/cross_driver_schema_apply.rs`, `tests/e2e/conformance/driver_rest.rs` (from 00175; missing step arms only)
- **Responsibility**: one CLI smoke scenario for the raw statement; the REST leg of the two fixtures.
- **Exports**: none.
- **New symbols**: `smoke_add_unique_rejects_duplicates`

### Module: docs
- **Maps to capability**: Raw unique DDL as a documented surface
- **Location**: `docs/src/technical/schema-apply.md`, `docs/src/technical/sql-engine.md`, `CHANGELOG.md`
- **Responsibility**: state the real guarantee and the raw statements.
- **Exports**: none.

## Dependency Graph

### Foundation Layer (Phase 0)
No dependencies - built first.

- **unique_evolution_tests**: the failing regression tests that define the contract.

### Core Layer (Phase 1)
- **unique_ops**: Depends on [unique_evolution_tests]

### Integration Layer (Phase 2)
- **e2e and conformance**: Depends on [unique_ops]; the REST leg also depends on backlog PRD 00175 (premise check).
- **docs**: Depends on [unique_ops]

## Implementation Phases

### Phase 0: Foundation
**Goal**: The findings exist as failing tests.

**Tasks**:
- [ ] Create `ddb-core/src/service/unique_evolution_tests.rs`, register it in `ddb-core/src/service/mod.rs` under `#[cfg(test)]`, and write the six tests named in the module block (no deps) - Acceptance: `cargo test -p ddb-core --lib unique_evolution_tests` compiles; `raw_drop_unique_lifts_enforcement` passes; the others fail against the old code for the reason each finding names, and the task notes record the failure output (a test whose premise re-check takes its fallback can pass against the old code; record that instead). After that record, the task marks each failing test `#[ignore]` with a reason that names this PRD, so `cargo test-ci` passes at the end of the task; Phase 1 removes the markers. Test contracts: (1) frontmatter: two documents of a type carry the same undeclared key value, then one apply declares the column and a constraint on it, and the apply fails with a message that contains `duplicate`. Premise: a write path can store an undeclared frontmatter key on a typed document. Re-check at execution; if none can, commit the two files with raw git in the test. (2) default: one apply adds a column with a default and a constraint on it to a type with two rows. Premise: the rebuilt table holds the default for both rows. Re-check at execution; if it holds NULL, assert the apply succeeds and record that. (3) head: for a failing case, `HEAD` is unchanged and `describe_type` shows no `unique_together`. (4) renames: in one transaction (`begin_transaction`, three `execute_sql` calls, `commit_transaction`) rename `b` to `c`, rename `a` to `b`, and add a constraint on `b`; with duplicates in the old `a` the add fails, and with duplicates only in the old `b` it succeeds. (5) raw add: `execute_sql` of the add statement over duplicate rows returns a `Structured` error with code `UNIQUE_VIOLATION`.

Test notes from the design (2026-12-25): the failure mode of the old code for a duplicate is a silent success, not a SQLite error, so a failing test fails on its "expected an error" assertion. Test (1) must refresh the index before the raw git commits and must not reindex after them, or the old code passes it. The premise of test (2) is expected to fail (the rebuilt rows hold NULL); record that. The design adds `add_unique_then_duplicate_insert_in_one_transaction_fails_at_commit` and one test for each guard; write them in this file too.

**Exit Criteria**: The test file is committed with the failing tests marked `#[ignore]` and a reason, so the fast gate stays green.

### Phase 1: Core
**Goal**: The check reads effective document values and runs before any typedef write.

**Tasks**:
- [ ] Replace the live-table duplicate check in `ddb-core/src/sql_engine/ddl/unique_ops.rs` with a check over effective document values, as the design records (depends on: Phase 0) - Acceptance: the `#[ignore]` markers are removed and `cargo test -p ddb-core --lib unique_evolution_tests` passes; `cargo test -p ddb-core --lib schema_apply` passes.
- [ ] Remove every swallowed error and every unescaped identifier from `ddb-core/src/sql_engine/ddl/unique_ops.rs` (depends on: the task above) - Acceptance: `rg -n "flatten\(\)" ddb-core/src/sql_engine/ddl/unique_ops.rs` finds nothing; no `unwrap_or_default` is left on a `Result` (the one on the `Option` in `handle_drop_unique_constraint` stays, it hides no error); each SQL string that the file still builds takes its identifiers from `escape_sql_ident`.

**Exit Criteria**: The six named tests and the tests that the design adds pass, and no ignored test stays in `ddb-core/src/service/unique_evolution_tests.rs`.

### Phase 2: Integration
**Goal**: The surface is documented and pinned on each interface.

**Tasks**:
- [ ] Add `smoke_add_unique_rejects_duplicates` to `tests/e2e/smoke_sql.rs`: `ddb query` with the raw add statement over duplicate rows exits non-zero, and stderr contains `error:` and `duplicate group`. The CLI prints the message of an error, not its code (grounded 2026-12-13); service test (5) asserts the code (depends on: Phase 1) - Acceptance: after `cargo build -p ddb-cli`, `cargo test -p ddb-e2e smoke_add_unique_rejects_duplicates` passes.
- [ ] In `tests/e2e/conformance/workflows.rs`, change the three `StepOp::ExecuteSql` insert steps of `index_evolution_duplicate_enforcement_and_drop` to `StepOp::CreateDoogat` on the same type and field (REST has no SQL route), add `InterfaceId::Rest` to both fixtures, and add the REST assertions in `tests/e2e/conformance/cross_driver_schema_apply.rs`. If the REST driver lacks the `StepOp::SchemaApply` or the `StepOp::CreateDoogat` arm, add that arm in `tests/e2e/conformance/driver_rest.rs`. Premise: `tests/e2e/conformance/driver_rest.rs` exists (backlog PRD 00175 builds it). Re-check at execution; if it is absent, skip this task and report it (depends on: Phase 1) - Acceptance: after `cargo build -p ddb-cli`, `cargo test -p ddb-e2e index_evolution` passes with the REST driver in both fixtures, and step 3 is rejected and step 5 succeeds on the three drivers; or the task is reported as skipped with the failed premise.
- [ ] Update the docs: in `docs/src/technical/schema-apply.md` state that the check reads document values and runs before any typedef write, and that the destructive gate belongs to the apply; in `docs/src/technical/sql-engine.md` add both statements to the UNIQUE section, with the note that a raw drop is not gated; add a `CHANGELOG.md` entry under Fixed. Also in `docs/src/technical/schema-apply.md`: do not say that the typedef and the table are never out of sync; say that an index rebuild keeps one row when two documents hold the same tuple (duplicates that arrive by sync or by a hand edit), and that the same-transaction guards exist (also in `sql-engine.md`) (depends on: Phase 1) - Acceptance: `rg -n "ADD UNIQUE" docs/src/technical/sql-engine.md` finds the statement; `cd docs && mdbook build` succeeds.

**Exit Criteria**: `cargo build`, `cargo clippy --workspace --all-targets` and `cargo test-ci` pass; `cargo test -p ddb-e2e` passes (this PRD replaces a code path); `master` is pushed. No walkthrough: the PRD adds no command and no endpoint. The out-of-scope findings of the design are in the batch deferred records, one record each: the index rebuild drops a row for duplicates that arrive by sync or by a hand edit (`INSERT OR REPLACE`), `CREATE TABLE ... UNIQUE` over existing documents has the same defect, and the constraints `(a_b, c)` and `(a, b_c)` produce one index name.

## Test Strategy

### Critical Scenarios
- **Happy path**: add a constraint to a type whose documents are unique → Expected: one commit, the constraint is enforced on the next insert.
- **Edge case**: a tuple with a new column that no document carries → Expected: the add succeeds, because a NULL member exempts the tuple.
- **Edge case**: rename `b` to `c`, rename `a` to `b`, add a constraint on `b` → Expected: the check reads the data that was in `a`.
- **Error case**: duplicates exist only in frontmatter, under a key that becomes a column in the same apply → Expected: `SCHEMA_APPLY_PARTIAL` with the duplicate message; `HEAD` and the typedef unchanged.
- **Error case**: the raw add statement over duplicate rows → Expected: `UNIQUE_VIOLATION` from the service; on the CLI, a non-zero exit and the duplicate message on stderr.

## Risks

- **Cost of reading every document of the type**: the check is no more work than the rebuild that follows a successful add. Mitigation: read each document once; record the measured time for 1,000 documents in the task notes.
- **Drift from the materializer**: a second way to compute a column value can disagree with the rebuild. Mitigation: the design reuses the materializer's value function; test (2) pins the default case.
- **Released behavior**: none of this is in a release. Mitigation: ship before v0.2.8, or keep the CHANGELOG entry of PRD 00184 out of that release.
- **Known flaky e2e test (not from this PRD)**: `concurrent_cold_start_creates_bootstrap_the_index_and_lose_no_commit` in `tests/e2e/concurrent_writes.rs` failed 3 of the 10 CI Test runs of 2026-12-24 and 2026-12-25 (`no such table: _ddb_fts`). PRD 00248 owns the repair. Mitigation: if it is the only failure of an e2e run, run that test again alone and record both results; do not change the test or the rebuild lock in this PRD.

## Transport Impact

- **CLI**: Guaranteed - `ddb schema apply` and `ddb query` reject a violated constraint before any commit; the error code is unchanged on the apply path.
- **GraphQL**: Guaranteed - `applySchema` and `executeSql` get the same behavior through the core.
- **REST**: Guaranteed - `POST /rest/schema/apply` gets the same behavior; the conformance leg is added here once the 00175 driver exists.
- **FFI**: Guaranteed - `apply_schema` gets the same behavior; no shape change.
- **PgWire**: the raw statements reach the same engine path as `ddb query`. This PRD documents them and adds no PgWire test. Declarative apply stays absent.
- **NoSQL HTTP**: Intentionally absent - no schema management in its workflow.
- **Cross-interface conformance plan**: the two index-evolution fixtures cover CLI, GraphQL and REST; the service tests cover the core that every interface shares; the smoke scenario covers the raw statement on the CLI.
