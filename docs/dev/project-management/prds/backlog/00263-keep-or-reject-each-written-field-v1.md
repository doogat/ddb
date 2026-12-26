---
catchup: force
default_model: opus
model_tier_rationale: one behavior change in the write path of every transport
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Keep or reject each written field

Source: agoge report of 2026-12-25 (docs/dev/project-management/audit-results/agoge-2026-12-25.md), findings 6, 7, 9 and 15 (HIGH, verified). No discovery document: the findings state the problem, the evidence and the fix.
Scope: repo

## Problem

The service write path reports success and does not store what the caller sent. Four cases, all from CLI, REST and GraphQL:

- Text in an INTEGER column is stored. SQL INSERT rejects it (`type_check_value`, `ddb-core/src/sql_engine/dml/mod.rs:28`); the service path has no such check. GraphQL then reads null, and aggregates are wrong.
- A create with a body and a value for a body column loses the value: the body replaces the sections that the builder made (`parsed.body` in `ddb-core/src/service/write_helpers.rs:110-112` and in `ddb-core/src/service/create.rs:400-404`).
- Unset of a body column changes nothing: `apply_field_updates` (`ddb-core/src/service/update.rs:573`) removes frontmatter keys and reference lines only. A null in a REST update has the same result, also for a NOT NULL column.
- The first upsert of a singleton leaves its body columns NULL in SQL until a reindex. `create_doogat_with_extra` materializes the built document, whose `sections` list is empty, but `extract_column_value` (`ddb-core/src/indexer/materialize/schema_helpers.rs:190`) reads body columns from `sections`. The batch path parses the text again and is correct.

## Solution

Use the type check of SQL in the shared service path. Apply body columns on top of a given body with the function that update uses. Remove the section on unset. Materialize the single create from the parsed text, as the batch path does.

## Requirements

### Must have
- Service create and update reject a value that does not fit the declared type of its column, with the message that SQL gives. Only the values of the request are checked: an old document with a wrong value in another column can still be updated.
- A create with a body and body-column values stores both. A section of the given body with the name of the column gets the field value.
- Unset of a body column removes its section up to the next heading. Unset of a NOT NULL column without a default fails with `NOT_NULL_VIOLATION`, for each zone.
- The first singleton upsert and the CLI create of a typed document show body columns in SQL at once.

### Nice to have
- None.

### Out of scope
- An update with a field that the type does not declare. The code stores it in the frontmatter on purpose.
- The type check of values that arrive through raw Markdown or a sync.

### Transport impact
CLI, GraphQL, REST and FFI structured writes change in the same way, because the check is in core. The type check is a stricter contract: the CHANGELOG entry goes under Changed and names the error code. PgWire SQL already checks. The NoSQL HTTP interface is read-only today.

## Implementation

### Module: service writes
- **Location**: `ddb-core/src/service/write_helpers.rs`, `ddb-core/src/service/create.rs`, `ddb-core/src/service/update.rs`, `ddb-core/src/service/validation.rs`, `ddb-core/src/service/tests.rs`
- **Responsibility**: check, compose, unset, materialize
- **Exports**: unchanged verbs

### Module: shared helpers
- **Location**: `ddb-core/src/sql_engine/dml/mod.rs`, `ddb-core/src/sql_engine/mod.rs`, `ddb-core/src/sql_engine/typed_insert.rs`, `ddb-core/src/sql_engine/builders/update_apply.rs`, `ddb-core/src/consistency/zone_migrate.rs`
- **Responsibility**: make `type_check_value`, `apply_updates_to_doogat` and `remove_body_section` usable by the service
- **Exports**: `type_check_value`, `apply_updates_to_doogat`, `remove_body_section`

### Module: proof and docs
- **Location**: `tests/e2e/conformance/workflows.rs`, `docs/src/guide/building-apps.md`, `docs/src/technical/rest-api.md`, `CHANGELOG.md`
- **Responsibility**: the same four cases on each interface that has a conformance driver
- **Exports**: none

### Dependencies
- shared helpers: No dependencies (foundation)
- service writes: Depends on [shared helpers]
- proof and docs: Depends on [service writes]

## Tasks

### Phase 0: Foundation
- [ ] Open the three helpers to the service without a change of behavior - Acceptance: the existing SQL tests stay green without an edit.

### Phase 1: Core
- [ ] Check the declared type in service create, batch create, update and batch update (depends on: Phase 0) - Acceptance: a test for each verb rejects `abc` for an INTEGER column and commits nothing; an update of another column of a document with an old wrong value succeeds.
- [ ] Apply body columns on top of a given body (depends on: Phase 0) - Acceptance: a test creates with both, reads both back, and a second test has the same heading in the body.
- [ ] Remove the section on unset, with the NOT NULL check (depends on: Phase 0) - Acceptance: tests for a nullable and a NOT NULL column in each of the three zones.
- [ ] Materialize the single create from the parsed text (depends on: Phase 0) - Acceptance: a test runs the first singleton upsert and selects the body column without a reindex.

### Phase 2: Integration
- [ ] Add the four cases to the conformance workflows, update the docs and the CHANGELOG (depends on: Phase 1) - Acceptance: the fixture passes on each driver that exists when the task starts.

## Success Criteria

- Each of the four regression tests fails on the code before this PRD and passes after it.
- `cargo build`, `cargo clippy --workspace --all-targets` and `cargo test-ci` pass.
