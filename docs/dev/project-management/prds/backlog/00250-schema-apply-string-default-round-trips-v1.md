---
catchup: skip
design: run
default_model: sonnet
model_tier_rationale: one comparison in one function behind named regression tests; the reduction rule is pinned in this PRD
---

# Schema Apply Treats a Quoted String Default as Unchanged

- New symbols: `quoted_string_default_equal_to_stored_form_is_unchanged`, `changed_string_default_still_reports_unsupported`, `apply_reports_no_change_for_defaults_written_by_create_table`

## Problem

`ddb schema apply` reports a change that does not exist for any column whose default is a quoted string. Probe run 2026-12-11 (stub 00245, from jink PRD 00033): create a type with `CREATE TABLE battle (name TEXT DEFAULT 'Bob''s Battlestation', n INTEGER)`, then run `ddb schema apply --dry-run` with a desired YAML that carries the same default, `default_value: "'Bob''s Battlestation'"`. Result: `SCHEMA_UNSUPPORTED_CHANGE: column battle.name: default_value change is unsupported`, although nothing differs. Apply never converges and reports the change on every run, which blocks jink PRD 00033 (declarative schema apply).

Cause (grounded 2026-12-12; lines move, the names are stable):

- The writer reduces a default when it stores the typedef: `extract_default` (in `ddb-core/src/sql_engine/helpers/types.rs`) keeps the raw content of a quoted string (no quotes, a doubled quote already single), the text of a number, `true` or `false` for a boolean, and `NEXT` or `NEXT(col)` for the counter forms.
- The stored form is load-bearing: typed insert uses the stored string as the inserted value (`resolve_default` in `ddb-core/src/sql_engine/typed_insert.rs`). The stored typedef format must not change.
- The desired schema keeps the SQL literal: `validate_default_value` (in `ddb-core/src/schema_diff/desired.rs`) only parses it, and `render_column` (in `ddb-core/src/schema_diff/plan.rs`) writes it verbatim into the DDL.
- `flag_unsupported_column_attrs` (in `ddb-core/src/schema_diff/differ.rs`) compares the two strings as is. So every quoted string default differs: a plain `'active'` as well as one with an embedded quote.

## Solution

Compare defaults in the stored form. Before the comparison, reduce the desired default with the same reduction that the writer applies: parse it as a `DEFAULT` expression and apply `extract_default`. Then compare the result with the live stored value as strings. Reuse the writer's function; do not copy its rules.

Writers, stored typedefs and rendering do not change, and there is no migration (confirmed by the maintainer on 2026-12-13: repair the comparison, not the writer). A default that apply itself wrote compares equal by construction. A stored string `0` and a stored number `0` have the same stored form, so desired `'0'` and desired `0` both equal live `0`. That is correct: typed insert cannot tell them apart either.

## Requirements

### Must have
- A desired schema equal to the live schema yields zero ops and zero warnings when a column has a quoted string default: a plain one (`'active'`) and one with an embedded quote (`'Bob''s Battlestation'`).
- Numeric, boolean (desired `TRUE` against stored `true`), `NEXT` and `CURRENT_TIMESTAMP` defaults compare equal when the live default was written from the same desired literal (no regression).
- A real change of a string default still reports one `default_value change is unsupported` warning. A default that only one side has still reports it.
- Regression tests that fail against the old code once: the probe as a unit test on the differ, and the probe through the real storage path (`CREATE TABLE`, then a dry-run apply).

### Nice to have
- A CLI smoke scenario for the same probe in `tests/e2e/schema_apply.rs`.

## Implementation

### Module: schema diff
- **Location**: `ddb-core/src/schema_diff/differ.rs`, `ddb-core/src/sql_engine/helpers/types.rs` (only to make `extract_default` reachable from the differ, if it is not)
- **Responsibility**: compare column defaults in the stored form; the inline `mod tests` of the differ holds the probe regression test and the real-change case
- **Exports**: none new; `flag_unsupported_column_attrs()` stays private

### Module: tests and docs
- **Location**: `ddb-core/src/service/schema_apply.rs` (inline tests), `docs/src/technical/schema-apply.md`, `CHANGELOG.md`, `tests/e2e/schema_apply.rs` (only for the nice-to-have)
- **Responsibility**: the real-storage-path regression; the doc sentence; the CHANGELOG entry
- **Exports**: n/a

### Dependencies
- schema diff: No dependencies (foundation)
- tests and docs: Depends on [schema diff]

## Tasks

### Phase 0: Reproduce
- [ ] Write the probe as a unit test in the `mod tests` of ddb-core/src/schema_diff/differ.rs: `quoted_string_default_equal_to_stored_form_is_unchanged` (live default `Bob's Battlestation`, desired `'Bob''s Battlestation'`; a second column with live `active`, desired `'active'`) - Acceptance: the test expects an empty plan with no warning; it fails against current code.
- [ ] Write the real-path test `apply_reports_no_change_for_defaults_written_by_create_table` in the inline tests of ddb-core/src/service/schema_apply.rs: run `CREATE TABLE` through `execute_sql` with a quoted string default with an embedded quote, a plain quoted string default, a numeric default and a boolean default; then run a dry-run apply with a desired schema that carries the same four literals - Acceptance: the test expects zero ops and zero warnings; it fails against current code on the two string columns.

### Phase 1: Fix
- [ ] Reduce the desired default with the writer's reduction inside `flag_unsupported_column_attrs` (depends on: Phase 0) - Acceptance: both Phase 0 tests pass; a new test `changed_string_default_still_reports_unsupported` (live `active`, desired `'archived'`) sees exactly one `default_value change is unsupported` warning; the existing differ tests stay green.
- [ ] Add a CHANGELOG `Fixed` entry in CHANGELOG.md and one sentence in docs/src/technical/schema-apply.md (depends on: the fix) - Acceptance: the entry names `ddb schema apply` and string defaults; the doc page says that a default equal to the stored default is not a change.

## Success Criteria

- The probe prints `no changes` and no `SCHEMA_UNSUPPORTED_CHANGE` line.
- `cargo test-ci` and `cargo clippy --workspace --all-targets` are clean.

## Transport Impact

The differ is shared core. CLI (`ddb schema apply`), GraphQL (`applySchema`), REST apply and FFI route through the same plan, so each gets the fix with no per-transport code. PgWire and NoSQL HTTP expose no schema apply.
