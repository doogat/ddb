---
catchup: skip
design: run
---

# Schema Apply Treats a Quoted String Default as Unchanged

## Problem

`ddb schema apply` reports a change that does not exist for any column whose default is a string. Probe run 2026-12-11 (stub 00245, from jink PRD 00033): create a type with `CREATE TABLE battle (name TEXT DEFAULT 'Bob''s Battlestation', n INTEGER)`, then run `ddb schema apply --dry-run` with a desired YAML that carries the same default, `default_value: "'Bob''s Battlestation'"`. Result: `SCHEMA_UNSUPPORTED_CHANGE: column battle.name: default_value change is unsupported`, although nothing differs.

Cause: the live typedef stores the default unquoted (`default_value: Bob's Battlestation` in the typedef file), the desired schema takes the SQL form, and the differ compares the two strings as is (the column-attribute check in ddb-core/src/schema_diff/differ.rs:243). Consequences: apply never converges and reports the change on every run, which blocks jink PRD 00033 (declarative schema apply). A second risk: rendering applies the desired string verbatim (ddb-core/src/schema_diff/plan.rs:39), so a default taken from the live side would be unquoted and invalid SQL.

## Solution

Compare defaults in one canonical form. Normalize both sides before the comparison, either by turning the stored value back into its SQL literal or by reducing the desired SQL literal to the stored value. The design phase picks one and records how it tells a stored string `0` from a stored number `0`. Rendering must always emit valid SQL, with embedded quotes doubled.

## Requirements

### Must have
- A desired schema equal to the live schema yields zero ops and zero warnings when a column has a string default, including one with an embedded quote (`'Bob''s Battlestation'`).
- Numeric, boolean and `CURRENT_TIMESTAMP` defaults still compare equal when equal (no regression).
- A real change of a string default still reports one `default_value change is unsupported` warning.
- Regression test that fails against the old code once: the probe above as a unit test on the differ.

### Nice to have
- A CLI smoke scenario for the same probe.

## Implementation

### Module: schema diff
- **Location**: `ddb-core/src/schema_diff/differ.rs`
- **Responsibility**: compare column defaults in one canonical form; the inline `mod tests` there holds the probe regression test and the no-regression cases
- **Exports**: `flag_unsupported_column_attrs()`

### Dependencies
- schema diff: No dependencies (foundation)

## Tasks

### Phase 0: Reproduce
- [ ] Write the probe as a unit test in the `mod tests` of ddb-core/src/schema_diff/differ.rs (live default `Bob's Battlestation`, desired `'Bob''s Battlestation'`, expect an empty plan) - the test fails against current code

### Phase 1: Fix
- [ ] Normalize defaults in `flag_unsupported_column_attrs` per the design-phase choice - the Phase 0 test passes; numeric, boolean and `CURRENT_TIMESTAMP` cases and a real string change still behave as listed in Must have
- [ ] Add a CHANGELOG Fixed entry in CHANGELOG.md - the entry names `ddb schema apply` and string defaults

## Success Criteria

- The probe prints `no changes` and no `SCHEMA_UNSUPPORTED_CHANGE` line.
- `cargo test-ci` and `cargo clippy --workspace --all-targets` are clean.
