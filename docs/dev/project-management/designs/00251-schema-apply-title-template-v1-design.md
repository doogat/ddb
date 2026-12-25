# Design: schema apply sets and changes a type's title template (PRD 00251)

## Architecture fit

Two layers, both in `ddb-core`. The declarative differ (`schema_diff/`) gains two plan ops that render to SQL statements the engine already has. The engine (`sql_engine/`) gains quote doubling in one of those statements. No service, transport or type changes: every apply transport already runs `PlanOp::render_sql` through `DoogatService::apply_schema`.

## Module placement

All edits, no new files.

- `ddb-core/src/schema_diff/plan.rs`: two variants and their four per-variant arms (`render_sql`, `kind`, `describe`, `affected_table`).
- `ddb-core/src/schema_diff/differ.rs`: emission, ordering, removal of the unsupported warning.
- `ddb-core/src/sql_engine/helpers/regexes.rs`: `re_set_title_template`.
- `ddb-core/src/sql_engine/mod.rs`: unescape in `try_custom_ddl`.
- `ddb-core/src/sql_engine/tests.rs`, `ddb-core/src/service/schema_apply.rs` (inline tests), `tests/e2e/schema_apply.rs`.
- `ddb-core/src/sql_engine/ddl/rename.rs`: buffer-aware reads.
- `ddb-core/src/ffi/tests.rs`: `apply_schema_surfaces_unsupported_change_as_warning` uses a `title_template` edit as its unsupported example; repoint it to `stale_after_days`, keep every assertion, fix the two doc comments that say templates have no DDL path, and note the change in the commit message.
- `CHANGELOG.md` also gets a `Fixed` line for the multi-column rename data loss.
- `ddb-core/src/schema_diff/desired.rs`: the non-string `title_template` rejection, mirroring `validate_zone_tokens`.
- `docs/src/technical/schema-apply.md` (ops table, unsupported list, op order, "quote the template" and "an absent key removes the template"), `docs/src/technical/sql-engine.md` (doubled quote), `CHANGELOG.md` (`Fixed` entry, and a `Changed` line: apply now removes a live template that the document does not declare).

## Interfaces & contracts

```rust
// plan.rs, in `pub enum PlanOp`, beside SetSearchKey / SetSingleton
SetTitleTemplate { table: String, template: String },
DropTitleTemplate { table: String },
```

| Variant | `render_sql` | `kind` | `describe` | destructive |
|---|---|---|---|---|
| `SetTitleTemplate` | `format!("ALTER TABLE {} SET TITLE TEMPLATE '{}'", quote_ident(table), template.replace('\'', "''"))` | `set_title_template` | `set title template of {table}` | no |
| `DropTitleTemplate` | `format!("ALTER TABLE {} DROP TITLE TEMPLATE", quote_ident(table))` | `drop_title_template` | `drop title template of {table}` | no |

- `is_destructive` is unchanged (its `matches!` list does not name the new variants). `affected_table` names both.
- `diff_type_attributes`, when `desired.title_template != current.title_template`: push `SetTitleTemplate { table, template }` for `Some`, `DropTitleTemplate { table }` for `None`. The `title_template change is unsupported` warning is deleted. No other warning changes.
- `diff` create branch: when `desired_type.title_template` is `Some`, push `SetTitleTemplate` after `CreateType` (and after `SetSearchKey`). The `CreateType` render does not change.
- `diff` ordering: the final partition becomes three stable groups: all other ops, then every `SetTitleTemplate`, then every `DropColumn`. Reason: see Data flow.
- Rename interplay: when a type has a valid rename `(from, to)` and the LIVE template contains `{from.` (a dotted placeholder on the renamed column), `diff` pushes `DropTitleTemplate` BEFORE that type's `RenameColumn` ops. For that type, `diff` then hands `diff_type` a clone of `current` with `title_template = None`, so `diff_type_attributes` emits `SetTitleTemplate` whenever desired is `Some` (even if the text equals the old one) and never a second drop. This deviates from the PRD's "a changed template produces one `SetTitleTemplate`" for this case only; `schema-apply.md` describes the pair. The op list for "rename `link` to `ref`, template `{ref.title}`" is `drop_title_template`, `rename_column`, ..., `set_title_template`. Without this, the renamed typedef keeps `{link.title}`, `schema_from_parsed` rejects it, and every later op (including the set) fails, so the document can never apply. Bare `{link}` placeholders are not validated and need nothing.
- `SchemaDoc::from_yaml` (`schema_diff/desired.rs`): a type whose `title_template` key is present with a non-string, non-null value (an unquoted `{link.title}` is a YAML mapping) is rejected with an error naming the type, before `schema_from_parsed`. Otherwise the value parses as absent and the live template is silently dropped. A null value (`title_template:`, `null`, `~`) means ABSENT: `from_yaml` removes the key from `extra`, because `from_serde_yaml` turns null into `""`, which would emit `SET TITLE TEMPLATE ''` and roll the whole apply back. `title_template` also joins the list of rendered values in the `validate_schema` doc comment (safe by quote doubling).
- `rewrite_data_doogats_for_rename` and `reindex_after_rename` (`sql_engine/ddl/rename.rs`) read data doogats with `self.read_content(path)` (buffer-aware, latest write wins) instead of `self.repo.read_file(path)`. Without this, a second `RENAME COLUMN` on a type inside one apply rebuilds rows from committed content and silently loses the first rename's values (a live bug on master; the pre-drop above would remove the rollback that sometimes hides it).
- `re_set_title_template`: the template capture `'([^']+)'` becomes `'((?:[^']|'')+)'`. Group numbers do not change.
- `try_custom_ddl`: pass `template.replace("''", "'")` to `handle_title_template`. `handle_title_template`'s signature does not change.

## Data flow

`apply_schema` -> `SchemaDoc::from_yaml` -> `diff(doc, live)` -> per op `execute_sql(op.render_sql())` inside one transaction -> `try_custom_ddl` -> `handle_title_template` -> typedef update -> one commit. The next apply reads `title_template` back from the typedef frontmatter (`schema_parse.rs`) and compares it with the desired string, so the stored value must be the unescaped one.

Ordering: `validate_title_template` checks a `{col.field}` placeholder against the referenced typedef when that typedef already exists (a missing target is skipped). Ops are emitted per type in document order, so a template could run before a later document entry adds `field` to the target, and the whole apply would roll back on a valid document. Running all template sets after all additive ops removes that dependency, and also satisfies "after the `AddColumn` ops of the same type".

## Reuse inventory

- `quote_ident` (`schema_diff/plan.rs`): identifier quoting for both renders.
- `.replace('\'', "''")` literal escaping, as `render_column` does for ENUM values (`plan.rs`).
- `handle_title_template(table, Option<&str>)` (`sql_engine/ddl/zone_ops.rs`): set and drop, placeholder validation. Unchanged.
- `re_drop_title_template` (`helpers/regexes.rs`): the drop statement, unchanged.
- `SetSearchKey` emission in `diff` / `diff_type_attributes` (`differ.rs`): the pattern to mirror.
- Existing transactional apply loop (`service/schema_apply.rs`): no change.
- No SQL-literal unescape helper found for custom DDL; greps tried: `title_template|title template|set_title_template`, `replace('\''`-style escaping in `plan.rs`. A one-line `replace` in the handler is enough.

## Alternatives considered

1. **Smallest diff, emit in place** (mirror `SetSearchKey` exactly, no reordering). Meets the PRD text but rolls back a valid multi-type document with a cross-type dotted placeholder. Rejected.
2. **Chosen: emit in place, then partition the set ops after additive ops.** A few more lines in the partition that already exists for `DropColumn`.
3. **Render the template inline in `CREATE TABLE`** or send two statements per op. The engine grammar has no inline form and rejects two statements. Rejected (also ruled out by the PRD).

## Risks & edge cases

- `title_template: ""` differs from no template, so the op is emitted and the engine rejects the empty literal: apply fails with `SCHEMA_APPLY_PARTIAL` (before: a warning on an existing type, silently ignored on a new one). The PRD keeps the engine statement unchanged for empty strings; the failure is loud and rolls back cleanly.
- A dotted placeholder that the engine rejects against the LIVE shape (live column without `references` while the desired one has it, or a field missing on an existing target) now rolls the whole apply back, where before it only warned; the `references change is unsupported` warning is not returned with the error. Accepted: it is the engine's existing validation and nothing is half-applied.
- A template that dereferences a field the same document drops from the target type validates (sets run before drops) and renders empty afterwards; same as the SQL statement today.
- `ALTER TABLE ... RENAME COLUMN` over SQL still leaves a dotted template stale (pre-existing engine bug, out of scope; follow-up).
- A live type with a template and a desired type without the key now drops the template (confirmed by the maintainer, 2026-12-13).
- Quote safety: the regex is anchored and its capture cannot consume an unpaired quote, so a template cannot terminate the literal and smuggle a second statement. Newlines and `;` inside the literal are accepted.
- Existing titles are not rendered again (out of scope).
- Likely next changes: ops for `crdt_strategy`, `template_sections`, `stale_after_days` (same pattern); an empty-string rule for templates. Nothing here boxes them in.

## Test strategy outline

- `differ.rs`: `added_title_template_emits_set_title_template`, `changed_title_template_emits_set_title_template` (replaces `changed_title_template_records_unsupported_and_emits_no_op`), `removed_title_template_emits_drop_title_template`, `created_type_with_title_template_emits_set_after_create`; `unique_together_change_coexists_with_other_attribute_changes` expects three ops and no unsupported entry. One ordering test: a two-type document where the first type's template op comes after the second type's `AddColumn`.
- `plan.rs`: `set_title_template_render_doubles_embedded_quotes`, pinned `kind`, `describe`, destructive values.
- `sql_engine/tests.rs`: `set_title_template_accepts_a_doubled_quote`.
- `service/schema_apply.rs`: `apply_converges_for_title_template` (set with quote, no-op, drop, no-op).
- `service/schema_apply.rs`: `apply_renames_a_column_the_live_title_template_dereferences` (apply succeeds, second apply gives zero ops).
- `desired.rs`: `rejects_non_string_title_template`, `null_title_template_means_absent`.
- `service/schema_apply.rs`: `apply_with_two_renames_keeps_both_values` asserts both row values after one apply. The dereferenced-column rename test also asserts the row value, and asserts zero ops only on the second apply (a lingering `rename_from` still warns).
- `tests/e2e/schema_apply.rs`: apply twice, second prints `no changes`.
- `ddb-server` per-transport apply tests stay green.

## Review log

- dispatch 1 non-blocker N1 (non-string `title_template` silently drops the live one): raised to must-fix by the author and fixed above.
- dispatch 1 non-blocker N2: `title_template: ""` fails only mid-apply and server transports redact `SCHEMA_APPLY_PARTIAL`; left as the PRD scopes it.
- dispatch 1 non-blockers N3, N4, N5: folded into Risks and Module placement.
- dispatch 1 question Q1: target field dropped in the same document; accepted in Risks.
- dispatch 1 (claude): cardinal-sin 0, blocker 1, non-blocker 5, question 1
- dispatch 2: codex unavailable, Claude fallback (its sandbox could not read any file inside this session's sandbox)
- dispatch 2 non-blockers: N1 pre-drop with unchanged text (fixed above by the `current` clone; renaming `link` away while declaring a new `link` stays a known limit that fails loudly); N2 a template line that is only `---` corrupts the typedef (pre-existing over SQL, follow-up); N3 `references` rollback hides its cause, renamed columns get no attribute warnings; N5 renaming a TARGET column leaves a stale template that renders empty; N4, N6 folded in.
- dispatch 2 question Q1: rename test asserts zero ops only.
- dispatch 2 (claude-fallback): cardinal-sin 0, blocker 3, non-blocker 6, question 1
- dispatch 3: codex unavailable, Claude fallback
- dispatch 3 non-blockers: body-zone rename also rewrites headings that only share the old name's prefix (`update_apply.rs:162`, pre-existing, follow-up; so the CHANGELOG line covers the stale read only, and the test must avoid prefix-sharing body names); the `reindex_after_rename` read change is inert (optional); the two-rename test asserts through `SELECT`, with non-null values and at least one frontmatter column, and must fail on the old code.
- dispatch 3 (claude-fallback): cardinal-sin 0, blocker 0, non-blocker 3, question 0
