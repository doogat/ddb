---
catchup: force
default_model: opus
model_tier_rationale: invented contract - a new rebuild warning, and the order of the index write and the git write changes
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Show every row under a UNIQUE constraint

Source: hold stubs 00258 and 00259 (batch 202612261011, ledger keys e946d54292ed and 5497932cdc52, both high), reproduced on 2026-12-26 with the binary of commit ae7e5f4. No discovery document: the reproduction states the problem and the evidence.
Scope: repo

## Problem

A table with a UNIQUE constraint hides rows. Three ways lead there, and no warning appears in any of them; the files stay intact.

First, a SQL `UPDATE` to a value that another row holds returns `UNIQUE constraint failed`, but `apply_single_row_update` (`ddb-core/src/sql_engine/dml/update.rs:426`) committed the document before the index refused it. Git then holds two documents with the same value. In a transaction, the refused write stays in the buffer, and COMMIT publishes it.

Second, two devices create the same value offline and sync, or a person edits a file by hand.

In both cases `materialize_row` (`ddb-core/src/indexer/materialize/rows.rs:100`) writes with `INSERT OR REPLACE`, so the later document removes the row of the earlier one. The reindex reports 0 warnings, and `SELECT` returns one of the two rows.

Third, a type definition whose constraint names a column that does not exist shows one row only. A `RENAME COLUMN` on such a column left these definitions behind until commit c09df0d (2026-12-26). `create_unique_indexes` (`ddb-core/src/indexer/materialize/tables.rs:59`) quotes the name, and SQLite reads an unknown quoted name as a constant.

## Solution

Write the index first and git second in SQL `UPDATE`, inside one savepoint. When documents violate a constraint, build the table without that unique index, keep all rows, and report a warning that names the documents. A user can then see both rows and repair one with SQL.

## Requirements

### Must have
- A SQL `UPDATE` that a constraint refuses changes nothing: no commit, no buffered write, no index row. This holds for one row, for many rows in one statement, and in a transaction.
- A rebuild, a type rematerialization and an incremental reindex keep a row for each document of the type, also when documents violate a UNIQUE constraint.
- For each violated constraint, the rebuild report has one warning with the type, the columns and the paths of the documents. The table has no unique index for that constraint until a rebuild finds no duplicate.
- A constraint that names a column the table does not have creates no index and gives the same kind of warning.
- A write through ddb never replaces the row of another document: a duplicate that reaches `materialize_row` from a create or an update is an error.
- The SINGLETON behavior does not change.

### Nice to have
- None.

### Out of scope
- An automatic choice of a winner, as the SINGLETON sweep makes. Two documents with the same value can both hold data that the user needs.
- The check that two parallel creates race for: PRD 00260 owns it.

### Transport impact
SQL `UPDATE` on CLI, GraphQL, PgWire and FFI changes in the failure case only: the same error, and no commit. The new warning reaches each interface that already returns rebuild warnings. The shape is additive, and the CHANGELOG names it.

## Implementation

### Module: SQL update
- **Location**: `ddb-core/src/sql_engine/dml/update.rs`, `ddb-core/src/sql_engine/tests.rs`
- **Responsibility**: index writes in one savepoint, then the commit or the buffer, then the release; a failure of either rolls back
- **Exports**: unchanged handlers

### Module: materialization
- **Location**: `ddb-core/src/indexer/materialize/rows.rs`, `ddb-core/src/indexer/materialize/tables.rs`, `ddb-core/src/indexer/rebuild.rs`, `ddb-core/src/types/schema.rs`, `ddb-core/src/app_contract/output.rs`, `ddb-core/src/indexer/tests/materialize_tests.rs`
- **Responsibility**: replace a row by its own ID only; leave out a violated unique index; report the violation
- **Exports**: `UniqueViolated`
- **New symbols**: `UniqueViolated`

### Module: proof and docs
- **Location**: `tests/e2e/main.rs`, `tests/e2e/unique_duplicates.rs`, `docs/src/technical/sql-engine.md`, `docs/src/technical/indexer.md`, `CHANGELOG.md`
- **Responsibility**: a sync scenario; the documented behavior
- **Exports**: none
- **New symbols**: `integration_synced_duplicates_stay_visible`

### Dependencies
- SQL update: No dependencies (foundation)
- materialization: No dependencies (foundation)
- proof and docs: Depends on [SQL update, materialization]

## Tasks

### Phase 0: Foundation
- [ ] Write the index before git in SQL `UPDATE` - Acceptance: tests for one row, for many rows, and for a transaction followed by COMMIT: the statement returns the unique violation, HEAD holds the old document, and a reindex shows both rows with their old values. The tests fail on the old code.

### Phase 1: Core
- [ ] Keep all rows and add the warning variant `UniqueViolated` to the rebuild report (depends on: Phase 0) - Acceptance: a raw commit makes two documents equal under a constraint; after a full rebuild and after an incremental reindex `SELECT` returns both; the full rebuild reports one warning with both paths; after one document changes, the next rebuild reports none and refuses a duplicate again.
- [ ] Create no index for a constraint with an unknown column (depends on: Phase 0) - Acceptance: a type definition with such a constraint and three rows shows three rows after a rebuild, with one warning.

### Phase 2: Integration
- [ ] Add the e2e scenario `integration_synced_duplicates_stay_visible`: two nodes create the same value offline and sync (depends on: Phase 1). Correct the two documentation pages, add the CHANGELOG entry, and delete the hold stubs 00258 and 00259 if they still exist - Acceptance: both nodes return both rows.

## Success Criteria

- The update, rebuild and unknown-column regression tests fail on the code before this PRD and pass after it.
- `cargo build`, `cargo clippy --workspace --all-targets` and `cargo test-ci` pass.
