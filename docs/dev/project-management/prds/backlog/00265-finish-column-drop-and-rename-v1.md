---
catchup: force
default_model: opus
model_tier_rationale: destructive blast radius - DROP COLUMN rewrites each document of the type
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Finish the drop and the rename of a column

Source: agoge report of 2026-12-25 (docs/dev/project-management/audit-results/agoge-2026-12-25.md), findings 13 (HIGH), 21 and 22 (MEDIUM), all verified. No discovery document: the findings state the problem and the evidence.
Scope: repo

## Problem

A dropped column comes back. The `DropColumn` arm (`ddb-core/src/sql_engine/ddl/alter.rs:91`) changes the type definition only.

At the next reindex `merge_schemas` (`ddb-core/src/indexer/materialize/inference.rs:51`) appends each key that a document still holds, so `SELECT secret` returns the old values, and a new column with the old name revives them. `docs/src/technical/sql-engine.md` says that the old keys are ignored, while `docs/src/technical/indexer.md` documents the append of undeclared keys as a feature.

Two more parts of the same statements are not finished. A renamed or dropped column stays in the title template of the type, so new rows get titles such as `p 20261225095622`; `ddb schema apply` handles this correctly. And a table with `title TEXT NOT NULL`, the form of the built-in guide, gives a false `missing required field` warning for each row, because `check_required_fields` (`ddb-core/src/indexer/materialize/schema_helpers.rs:32`) looks for the title in the body.

## Solution

Let `DROP COLUMN` remove the values from the documents in the same commit, as `RENAME COLUMN` already rewrites them. The append of undeclared keys stays. Keep the title template in step with the columns. Skip core columns in the required check.

## Requirements

### Must have
- `DROP COLUMN` removes the key, the body section or the reference line of the column from each document of the type, in one commit with the type definition. Git history keeps the old values.
- Inside a SQL transaction the changes go to the transaction buffer, and a rollback leaves the documents as they are.
- `RENAME COLUMN` changes the placeholders of the column in the title template of its type.
- `DROP COLUMN` of a column that the title template uses fails before a write and names the template.
- `DROP COLUMN` of a column that a UNIQUE constraint of the type uses fails before a write and names the constraint. Without the values, the index is built over a column that does not exist: SQLite reads its quoted name as a constant, and one row stays visible. `ddb schema apply` already drops the constraint first. (`RENAME COLUMN` keeps the constraint since 2026-12-26: `renaming_a_unique_column_keeps_all_rows_and_the_constraint`.)
- The required check ignores core columns (`is_core_column`, `ddb-core/src/indexer/materialize/mod.rs:27`).

### Nice to have
- None.

### Out of scope
- A confirmation for a raw `DROP COLUMN`: raw SQL statements run without one (maintainer decision of 2026-12-13 for DROP UNIQUE). The gate of `ddb schema apply` stays.
- Columns that were dropped before this change.

### Transport impact
SQL on CLI, GraphQL, PgWire and FFI, and `schema apply` on CLI, GraphQL and REST, use the same handlers. No response shape changes. The CHANGELOG entry goes under Changed, because the values leave the documents.

## Implementation

### Module: column DDL
- **Location**: `ddb-core/src/sql_engine/ddl/alter.rs`, `ddb-core/src/sql_engine/ddl/rename.rs`, `ddb-core/src/sql_engine/helpers/template.rs`, `ddb-core/src/sql_engine/builders/update_apply.rs`, `ddb-core/src/sql_engine/tests.rs`
- **Responsibility**: rewrite the documents and the template with the statement
- **Exports**: unchanged statements

### Module: required check
- **Location**: `ddb-core/src/indexer/materialize/schema_helpers.rs`, `ddb-core/src/indexer/tests/materialize_tests.rs`
- **Responsibility**: ignore core columns
- **Exports**: none

### Module: proof and docs
- **Location**: `ddb-core/src/service/schema_apply.rs`, `docs/src/technical/sql-engine.md`, `docs/src/guide/building-apps.md`, `CHANGELOG.md`
- **Responsibility**: `schema apply` drops and renames through the changed handlers; the documented behavior
- **Exports**: none

### Dependencies
- required check: No dependencies (foundation)
- column DDL: No dependencies (foundation)
- proof and docs: Depends on [column DDL]

## Tasks

### Phase 0: Foundation
- [ ] Ignore core columns in the required check - Acceptance: a reindex of a table with `title TEXT NOT NULL` gives no warning; a missing value of another required column still gives one.

### Phase 1: Core
- [ ] Remove the values with `DROP COLUMN`, directly and in a transaction (depends on: Phase 0) - Acceptance: a test for each zone drops a column, reindexes, and selects the column: the statement fails with an unknown column; the column added again holds NULL; a rollback leaves the files byte-equal; a drop of a column with a UNIQUE constraint fails, HEAD does not move, and all rows stay visible after a reindex.
- [ ] Keep the title template in step (depends on: Phase 0) - Acceptance: an INSERT after a rename renders the value; a drop of a used column fails and HEAD does not move; the existing `schema apply` template tests stay green without an edit.

### Phase 2: Integration
- [ ] Add a `schema apply` test that drops and renames a column of a table with rows; correct the two documentation pages and add the CHANGELOG entry (depends on: Phase 1) - Acceptance: the second apply of the same file reports no change.

## Success Criteria

- The drop, rename and warning regression tests fail on the code before this PRD and pass after it.
- `cargo build`, `cargo clippy --workspace --all-targets` and `cargo test-ci` pass.
