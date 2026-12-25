# Design: schema apply treats a quoted string default as unchanged

## Architecture fit

All in `ddb-core`. The pure differ (`schema_diff/differ.rs`) compares defaults in the writer's stored form. The reduction stays owned by the SQL engine (`sql_engine/helpers/types.rs`), next to `extract_default`. No transport, writer, typedef format or render change.

## Module placement

Edits only, no new files.

- `ddb-core/src/sql_engine/helpers/types.rs`: add `stored_default_form`.
- `ddb-core/src/sql_engine/helpers/mod.rs` and `ddb-core/src/sql_engine/mod.rs`: re-export it `pub(crate)` (needed only to make the reduction reachable; `helpers` is a private module).
- `ddb-core/src/schema_diff/differ.rs`: add `default_unchanged`, use it in `flag_unsupported_column_attrs`, add unit tests.
- `ddb-core/src/service/schema_apply.rs`: one inline test.
- `docs/src/technical/schema-apply.md`, `CHANGELOG.md`.
- `tests/e2e/schema_apply.rs`: CLI smoke scenario (PRD nice-to-have).

## Interfaces & contracts

In `sql_engine/helpers/types.rs`:

```rust
/// The string the writer stores for `DEFAULT {literal}`; `Ok(None)` when it stores nothing.
pub(crate) fn stored_default_form(literal: &str) -> Result<Option<String>>
```

It parses `CREATE TABLE _v ("c" TEXT DEFAULT {literal})` with `sqlparser::parser::Parser::parse_sql` and `GenericDialect`, requires exactly one `Statement::CreateTable` with one column, and returns `extract_default(&column.options)`. A parse failure or other shape returns `Err(DoogatError::SqlEngine(..))`. It copies no reduction rule.

In `schema_diff/differ.rs`:

```rust
fn default_unchanged(desired: Option<&str>, live: Option<&str>) -> bool
```

| desired | `stored_default_form(desired)` | unchanged when |
|---|---|---|
| `None` | not called | `live == None` |
| `Some(d)` | `Ok(r)` | `live == r` (both `Option`s) |
| `Some(d)` | `Err(_)` | never: report the change |

There is no raw-string fallback: the PRD pins comparison in the stored form, and raw equality would hide real changes (live text `TRUE` against desired boolean `TRUE`).

`flag_unsupported_column_attrs` replaces `desired_col.default_value != current_col.default_value` with `!default_unchanged(desired_col.default_value.as_deref(), current_col.default_value.as_deref())`. The warning text `column {table}.{column}: default_value change is unsupported` does not change. `flag_unsupported_column_attrs` stays private.

`Ok(None)` happens for `CURRENT_TIMESTAMP` and bare words, which the writer does not store, so it equals only a live column with no default. `DEFAULT NULL` reduces to `Ok(Some(""))`.

Tests: `quoted_string_default_equal_to_stored_form_is_unchanged`, `changed_string_default_still_reports_unsupported` (differ), `apply_reports_no_change_for_defaults_written_by_create_table` (service).

## Data flow

Desired YAML -> `ColumnDef.default_value` (SQL literal) -> `default_unchanged` reduces it -> compare with live `ColumnDef.default_value` (stored form, loaded from the typedef). The plan's ops and DDL rendering still use the raw literal.

## Reuse inventory

- `extract_default` (`ddb-core/src/sql_engine/helpers/types.rs:152`): the writer's reduction, used by CREATE TABLE and ALTER TABLE. Call it.
- `validate_default_value` (`ddb-core/src/schema_diff/desired.rs:267`): the same probe-statement parse, used as the trust-boundary guard. It already ran on every loaded desired doc; it returns `()` so it cannot supply the options. Left unchanged.
- Differ test builders `col` / `tbl` (`schema_diff/differ.rs` `mod tests`); service test harness in `service/schema_apply.rs` `mod tests`.

## Alternatives considered

1. Smallest diff: strip quotes in the differ. Rejected: copies the writer's rules and drifts from them.
2. Chosen: one helper beside `extract_default` plus a three-row comparison in the differ. About 30 lines; buys a single source for the reduction.
3. Reduce in `desired.rs` at load time. Rejected: the same field is rendered into DDL, so reducing it would emit unquoted SQL.
4. Change the writer to store the literal. Rejected by the maintainer (PRD): typed insert inserts the stored string.

## Risks & edge cases

- A desired `CURRENT_TIMESTAMP` or unquoted word on a live column with no default is now silent (was a warning). The writer stores nothing for these, so a warning could never converge.
- Behaviour change: a desired unquoted word (`backlog`) against a live stored `backlog` now warns (was silent). The desired value must be the SQL literal `'backlog'`, which warns today and converges after this fix. The CHANGELOG entry and doc sentence say that defaults are SQL literals.
- A hand-written non-canonical live value (`TRUE`, `next`, `'active'` with stored quotes) warns against the same desired text. Typed insert would store a different value from a newly created column, so the difference is real.
- Numeric and boolean live values must reload from the typedef as strings; the service test covers this on the real storage path.
- A live typedef hand-edited to hold quotes (`"'active'"`) now warns against desired `'active'`. That is a real difference: typed insert inserts the quotes.
- An unquoted YAML scalar (`default_value: true` or `default_value: 0`) is dropped by `parse_optional_column_fields` before the differ, and writes no default on create. The PRD's "desired `0`" therefore means the YAML string `"0"` (SQL literal `0`). Existing behaviour, out of scope; follow-up.
- The writer stores `""` for `DEFAULT NULL`, so typed insert inserts an empty string. Out of scope; follow-up.
- Likely next changes: a supported "alter default" op (can reuse `stored_default_form`), real `CURRENT_TIMESTAMP` storage in the writer (it then reduces to `Ok(Some)` on its own), more default forms. Nothing here boxes them in.

## Test strategy outline

- Differ: probe (embedded quote and plain string) gives no ops and no warnings; live `active` vs desired `'archived'` gives exactly one warning; `NEXT`, lowercase `next` and `NEXT(col)`; a one-sided default; quoted-to-boolean (live `TRUE`, desired `TRUE`) and an invalid `NEXT()` each warn.
- Service: CREATE TABLE with embedded-quote string, plain string, number, boolean, `CURRENT_TIMESTAMP`, `NEXT` and `NEXT(col)` (INTEGER columns, valid partition column) defaults, then dry-run apply with the same literals: zero ops, zero warnings. The first and probe tests fail on old code once.
- E2E: CLI dry-run of the probe prints no `SCHEMA_UNSUPPORTED_CHANGE` (executed in CI).

## Review log

dispatch 1 (claude): cardinal-sin 0, blocker 0, non-blocker 2, question 1
- non-blocker: DEFAULT NULL reduces to "", not nothing (doc corrected; writer behaviour is a follow-up)
- non-blocker: hand-written non-canonical values would start warning (raw-equality clause added)
- question: PRD "desired 0" means the YAML string; unquoted scalars are dropped before the differ (follow-up)

dispatch 2 (codex): cardinal-sin 0, blocker 1, non-blocker 2, question 0
- fixed blocker: raw-equality fallbacks hid real changes; removed
- non-blocker: NEXT lacked planned coverage (added to the test strategy)
- non-blocker: reduction errors could compare equal (now always reported)

dispatch 3 (codex): cardinal-sin 0, blocker 0, non-blocker 1, question 1
- non-blocker: stored_default_form accepts a broader shape than validate_default_value; it assumes a validated literal (say so in its doc comment)
- question: the invalid NEXT() test uses live None and expects exactly one warning
