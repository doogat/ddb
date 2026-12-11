---
catchup: skip
design: skip
---

# Schema Apply Sets and Changes a Type's Title Template

## Problem

Declarative schema apply cannot express a type's `title_template` (upstream gap from jink PRD 00033, stub 00244). jink sets it with `ALTER TABLE "category-membership" SET TITLE TEMPLATE '...'`, so jink cannot move to schema apply until this ships.

- A type created by apply loses its declared `title_template`: the `CreateType` render adds `SINGLETON` but no title template (ddb-core/src/schema_diff/plan.rs:132).
- A `title_template` difference on an existing type only lands in `plan.unsupported` (ddb-core/src/schema_diff/differ.rs:316), so apply never converges and reports the change on every run.

The SQL engine already supports the change: `handle_title_template` takes a template or `None` (ddb-core/src/sql_engine/ddl/zone_ops.rs:38), reached through `re_set_title_template` and `re_drop_title_template` (ddb-core/src/sql_engine/mod.rs:193).

## Solution

Add two `PlanOp` variants beside `SetSearchKey` and `SetSingleton`, one to set and one to drop a title template. The differ emits one when `title_template` differs on an existing type. The `CreateType` render appends a `SET TITLE TEMPLATE` statement when the desired type has a template. Render and apply reuse the SQL engine path above, so no new engine code.

- New symbols: `SetTitleTemplate`, `DropTitleTemplate`

## Requirements

### Must have
- A desired schema with a `title_template` on an existing type that has none produces one `SetTitleTemplate` op, and apply converges (second run: no changes).
- A changed template produces one `SetTitleTemplate`; a removed template produces one `DropTitleTemplate`.
- A type created by apply carries its declared `title_template`.
- Embedded single quotes in a template are escaped in the rendered SQL.
- The existing test `changed_title_template_records_unsupported_and_emits_no_op` is replaced, not weakened: it now pins the `SetTitleTemplate` op, and its unsupported-warning half is removed with a note in the commit message.
- No other attribute's unsupported warning changes.

### Nice to have
- Show the new ops in the `ddb schema diff` output docs.

## Implementation

### Module: schema diff
- **Location**: `ddb-core/src/schema_diff/plan.rs`, `ddb-core/src/schema_diff/differ.rs`
- **Responsibility**: new ops, differ emission, create-type render
- **Exports**: `SetTitleTemplate`, `DropTitleTemplate`

### Dependencies
- schema diff: No dependencies (foundation)

## Tasks

### Phase 0: Tests first
- [ ] Write differ and render unit tests in the inline `mod tests` of ddb-core/src/schema_diff/differ.rs and of ddb-core/src/schema_diff/plan.rs for set, change, drop, create-with-template and a quoted template - all fail against current code

### Phase 1: Implement
- [ ] Add the two `PlanOp` variants with `render_sql` in ddb-core/src/schema_diff/plan.rs and emit them from ddb-core/src/schema_diff/differ.rs - Phase 0 tests pass
- [ ] Add a smoke scenario under tests/e2e/ that applies a schema with a title template twice - the second apply prints no changes
- [ ] Add a CHANGELOG Fixed entry in CHANGELOG.md for `ddb schema apply` and title templates - the entry names the command

## Success Criteria

- `ddb schema apply` run twice with a title template: the second run reports no changes and no `SCHEMA_UNSUPPORTED_CHANGE`.
- `cargo test-ci`, `cargo clippy --workspace --all-targets` and `cargo test -p ddb-e2e schema_apply` are clean.

## Transport Impact

`PlanOp` is shared core. CLI (`ddb schema apply`), GraphQL (`applySchema`), REST apply and FFI all route through the same plan, so each gains the ops with no per-transport code. PgWire and NoSQL HTTP expose no schema apply. The smoke scenario is the conformance check for the CLI; the existing per-transport apply tests in ddb-server/tests/graphql_apply_schema_t161.rs and ddb-server/tests/rest_apply_schema_t161.rs must stay green.
