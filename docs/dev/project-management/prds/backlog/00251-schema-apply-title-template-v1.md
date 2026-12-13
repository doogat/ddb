---
catchup: force
design: run
default_model: sonnet
model_tier_rationale: two plan ops that mirror SetSearchKey, with every string pinned in this PRD; the one engine change is a regex and an unescape behind named tests; catchup forced because 00250 changes the same differ file just before
---

# Schema Apply Sets and Changes a Type's Title Template

## Problem

Declarative schema apply cannot express a type's `title_template` (upstream gap from jink PRD 00033, stub 00244). jink sets it with `ALTER TABLE "category-membership" SET TITLE TEMPLATE '...'`, so jink cannot move to schema apply until this ships.

- A type created by apply loses its declared `title_template`: the `CreateType` render adds `SINGLETON` but no title template (`render_sql` in `ddb-core/src/schema_diff/plan.rs`).
- A `title_template` difference on an existing type only lands in `plan.unsupported` (`diff_type_attributes` in `ddb-core/src/schema_diff/differ.rs`), so apply never converges and reports the change on every run.

Code facts (grounded 2026-12-12; lines move, the names are stable):

- The SQL engine supports the change: `handle_title_template` takes a template or `None` (in `ddb-core/src/sql_engine/ddl/zone_ops.rs`), reached through `re_set_title_template` and `re_drop_title_template`.
- Apply runs each op as one statement (`execute_sql` on `render_sql` in `ddb-core/src/service/schema_apply.rs`), and the engine rejects two statements in one string. So the `CreateType` render cannot carry a second statement.
- The precedent is `search_key`: the create branch of `diff` pushes `SetSearchKey` as its own op after `CreateType`, and the test `render_create_type_does_not_emit_search_key` pins that the create render stays single.
- The `SET TITLE TEMPLATE` regex (in `ddb-core/src/sql_engine/helpers/regexes.rs`) captures the template between single quotes and accepts no quote inside it. A template with an apostrophe cannot be set through SQL today.
- `handle_title_template` validates the placeholders against the type's columns and updates the typedef. It does not render existing titles again.

## Solution

Add two `PlanOp` variants beside `SetSearchKey` and `SetSingleton`: `SetTitleTemplate { table, template }` and `DropTitleTemplate { table }`.

- The differ emits one from `diff_type_attributes` when `title_template` differs on an existing type, and no longer records that difference as unsupported.
- For a new type with a template, the create branch of `diff` pushes `SetTitleTemplate` after `CreateType`, the way it pushes `SetSearchKey`. The `CreateType` render does not change.
- The engine statement accepts a doubled quote: the regex allows `''` inside the template and the handler turns `''` into `'` before it stores the template.

Confirmed by the maintainer on 2026-12-13: two operations, the doubled quote, and a missing key removes the live template.

Pinned strings:

| Variant | `render_sql` | `kind` | `describe` | destructive |
|---|---|---|---|---|
| `SetTitleTemplate` | `ALTER TABLE "t" SET TITLE TEMPLATE '...'`, each `'` in the template doubled | `set_title_template` | `set title template of t` | no |
| `DropTitleTemplate` | `ALTER TABLE "t" DROP TITLE TEMPLATE` | `drop_title_template` | `drop title template of t` | no |

- New symbols: `SetTitleTemplate`, `DropTitleTemplate`, `set_title_template`, `drop_title_template`, `added_title_template_emits_set_title_template`, `changed_title_template_emits_set_title_template`, `removed_title_template_emits_drop_title_template`, `created_type_with_title_template_emits_set_after_create`, `set_title_template_render_doubles_embedded_quotes`, `set_title_template_accepts_a_doubled_quote`, `apply_converges_for_title_template`

## Requirements

### Must have
- A desired schema with a `title_template` on an existing type that has none produces one `SetTitleTemplate` op, and apply converges (second run: no changes).
- A changed template produces one `SetTitleTemplate`. A desired type with no `title_template` on a live type that has one produces one `DropTitleTemplate` (an absent key means no template, the same rule as `search_key`).
- A type created by apply carries its declared `title_template`: the plan holds `CreateType`, then `SetTitleTemplate`.
- `SetTitleTemplate` runs after the `AddColumn` ops of the same type, because the engine validates the placeholders against the columns that exist at that point.
- A template with an embedded single quote applies and converges: the rendered SQL doubles the quote and the engine stores the single quote.
- The existing test `changed_title_template_records_unsupported_and_emits_no_op` is replaced, not weakened: `changed_title_template_emits_set_title_template` pins the op, and the unsupported-warning half is removed with a note in the commit message. The existing test `unique_together_change_coexists_with_other_attribute_changes` changes its expectation to three ops and no unsupported entry, for the same reason.
- No other attribute's unsupported warning changes.
- `docs/src/technical/schema-apply.md` lists the two ops and no longer lists `title_template` as an unsupported change.

Out of scope: an empty-string template (the engine statement rejects it today; unchanged), and rendering existing titles again after a template change (the SQL statement does not do it either).

### Nice to have
- None.

## Implementation

### Module: schema diff
- **Location**: `ddb-core/src/schema_diff/plan.rs`, `ddb-core/src/schema_diff/differ.rs`
- **Responsibility**: the two ops with their four per-variant functions; differ emission for existing and new types
- **Exports**: `SetTitleTemplate`, `DropTitleTemplate`

### Module: engine statement
- **Location**: `ddb-core/src/sql_engine/helpers/regexes.rs`, `ddb-core/src/sql_engine/mod.rs`, `ddb-core/src/sql_engine/tests.rs`
- **Responsibility**: the `SET TITLE TEMPLATE` statement accepts a doubled quote and stores it single
- **Exports**: none new

### Module: tests and docs
- **Location**: `ddb-core/src/service/schema_apply.rs` (inline tests), `tests/e2e/schema_apply.rs`, `docs/src/technical/schema-apply.md`, `CHANGELOG.md`
- **Responsibility**: the convergence test through the real apply path; the CLI smoke scenario; the doc page; the CHANGELOG entry
- **Exports**: n/a

### Dependencies
- schema diff: No dependencies (foundation)
- engine statement: No dependencies (foundation)
- tests and docs: Depends on [schema diff, engine statement]

## Tasks

### Phase 0: Tests first
- [ ] Write the differ and plan unit tests in the inline `mod tests` of ddb-core/src/schema_diff/differ.rs and of ddb-core/src/schema_diff/plan.rs: `added_title_template_emits_set_title_template`, `changed_title_template_emits_set_title_template`, `removed_title_template_emits_drop_title_template`, `created_type_with_title_template_emits_set_after_create`, `set_title_template_render_doubles_embedded_quotes`, and the pinned `kind`, `describe` and destructive values of both variants - Acceptance: every expected string equals the Pinned strings table; the tests do not compile or fail against current code.
- [ ] Write the engine test `set_title_template_accepts_a_doubled_quote` in ddb-core/src/sql_engine/tests.rs: `ALTER TABLE t SET TITLE TEMPLATE 'it''s {name}'` - Acceptance: the test expects the stored template `it's {name}`; it fails against current code.

### Phase 1: Implement
- [ ] Add the two `PlanOp` variants in ddb-core/src/schema_diff/plan.rs and emit them from ddb-core/src/schema_diff/differ.rs (existing type and new type); update the two existing tests named in Requirements (depends on: Phase 0) - Acceptance: the Phase 0 differ and plan tests pass; `rg -n "title_template change is unsupported" ddb-core/src/schema_diff` finds nothing; `render_create_type_does_not_emit_search_key` stays green.
- [ ] Make the `SET TITLE TEMPLATE` statement accept a doubled quote in ddb-core/src/sql_engine/helpers/regexes.rs and ddb-core/src/sql_engine/mod.rs (depends on: Phase 0) - Acceptance: `set_title_template_accepts_a_doubled_quote` passes; the existing title-template SQL tests stay green.
- [ ] Write the convergence test `apply_converges_for_title_template` in the inline tests of ddb-core/src/service/schema_apply.rs (depends on: both implementation tasks) - Acceptance: apply of a schema whose template contains a single quote, then a second apply, gives zero ops and zero warnings; a third apply without the template gives one drop op; a fourth gives zero ops.
- [ ] Add a smoke scenario to tests/e2e/schema_apply.rs that applies a schema with a title template twice (depends on: both implementation tasks) - Acceptance: `cargo build -p ddb-cli`, then `cargo test -p ddb-e2e schema_apply` passes; the second apply prints `no changes`.
- [ ] Update docs/src/technical/schema-apply.md and add a CHANGELOG `Fixed` entry in CHANGELOG.md (depends on: both implementation tasks) - Acceptance: the doc page lists the two ops and does not list `title_template` as unsupported; the CHANGELOG entry names `ddb schema apply` and title templates.

## Success Criteria

- `ddb schema apply` run twice with a title template: the second run reports no changes and no `SCHEMA_UNSUPPORTED_CHANGE`.
- `cargo test-ci`, `cargo clippy --workspace --all-targets` and `cargo test -p ddb-e2e schema_apply` are clean.

## Transport Impact

`PlanOp` is shared core. CLI (`ddb schema apply`), GraphQL (`applySchema`), REST apply and FFI all route through the same plan, so each gains the ops with no per-transport code. PgWire and NoSQL HTTP expose no schema apply; over PgWire and the SQL surfaces the `SET TITLE TEMPLATE` statement now accepts a doubled quote. The smoke scenario is the conformance check for the CLI; the existing per-transport apply tests in ddb-server/tests/graphql_apply_schema_t161.rs and ddb-server/tests/rest_apply_schema_t161.rs must stay green.
