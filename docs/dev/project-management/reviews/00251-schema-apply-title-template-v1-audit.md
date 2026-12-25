# Decision Audit Log: 00251-schema-apply-title-template-v1

PRD: `00251-schema-apply-title-template-v1.md`
Started: 2026-12-25T08:31:21Z
Completed: 2026-12-25T08:31:21Z
Autonomous: 11  |  Deferred: 4  |  Doubts: 0

### [autonomous] 2026-12-25T08:31:21Z

**Decision**: 00251 design review: rename of a dereferenced column fails apply; second RENAME COLUMN in one apply loses the first rename values (rename.rs:354, live on master); null or non-string title_template

**Choice**: DropTitleTemplate before the rename, template sets after additive ops, buffer-aware read in rename.rs, reject non-string template, null means absent. Follow-ups: body-zone rename prefix bug (update_apply.rs:162), --- line in a template corrupts the typedef

**Rationale**: three design review dispatches; codex unavailable (nested sandbox), Claude fallback used

### [autonomous] 2026-12-25T08:31:21Z

**Decision**: A title template that ends in a newline never converges. This includes an ordinary YAML block scalar (literal or folded `title_template`). Reproduced in a temp repo: each rerun emits `set_title_template` again and adds a git commit. The typedef file is written as a block scalar, but the frontmatter split joins lines without the final newline, so when `title_template` is the last key the live value reads back without it and always differs from the desired one. The inline and e2e tests use only single-line values

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T08:31:21Z

**Decision**: The dereferenced rename regression can pass against the old implementation because creation ignored the template and subsequent applies only warned. Assert the stored `{link.title}` before renaming, the exact drop/rename/set sequence, and the stored `{ref.title}` afterwards

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T08:31:21Z

**Decision**: A multiline template containing a standalone `---` line can corrupt the typedef according to design review dispatch 2. Schema apply now exposes this existing SQL serialization defect. The design explicitly deferred the serializer repair

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T08:31:21Z

**Decision**: `diff` grew past the 50-line limit (now lines 14-69, 56 lines), and it clones every live schema even when no rename needs a template drop. Move the `Some(current)` arm (renames, template pre-drop, `diff_type`) into a `diff_existing_type(desired_type, current, desired, &mut plan)` helper, with `Cow::Borrowed` and `to_mut()` only for the pre-drop

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T08:31:21Z

**Decision**: `title_template: ""` is not treated as absent: the plan emits `set_title_template` with `''`, the engine rejects it and the whole apply rolls back with `SCHEMA_APPLY_PARTIAL`. The docs omit this; add one sentence beside the absent/null rule

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T08:31:21Z

**Decision**: R1, R3: a title template with a trailing newline never converges; a --- line in one corrupts the typedef

**Choice**: fix at the apply input: trim trailing line breaks, reject a remaining one (tasks 8, 9)

**Rationale**: a title is one line; changing parser/zones.rs or the serializer would touch every document. The same defect over plain SQL stays a follow-up

### [autonomous] 2026-12-25T08:31:21Z

**Decision**: R2, R5, R15: weak rename regression test, oversized diff function, undocumented empty-string template

**Choice**: fix (tasks 8, 10, 11)

**Rationale**: additive or mechanical changes; no signature or schema change

### [autonomous] 2026-12-25T08:31:21Z

**Decision**: R7-R14, R16: eight single-voice medium findings (including the missing 00251 walkthrough) and one low

**Choice**: discarded, recorded in the ledger

**Rationale**: single-voice rule; R14 was checked at 21af117 and both server apply targets pass; R16 requests no change

### [autonomous] 2026-12-25T08:31:21Z

**Decision**: The new helper `assert_title_template_rejected` repeats the loop already in `rejects_non_string_title_template`; replace that test's body with `assert_title_template_rejected(&["{link.title}", "42", "[a, b]", "[]", "{}", "true"])`, which keeps its asserts and adds the error-kind check

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T08:31:21Z

**Decision**: Cycle 2 review: 8 findings, no critical or high

**Choice**: converged; R1 swept, R2-R7 discarded, R8 deferred

**Rationale**: R1 is the only finding with two voices; the discard reasons are in the ledger; R8 (wrong op-order paragraph) is confirmed but single-voice, so the sweep refuses it

### [deferred] 2026-12-25T08:31:21Z

**Decision**: Body-column renames can rewrite headings that share the old name's prefix. Design review dispatch 3 explicitly excluded this existing heading-matching defect from the buffered-read fix

**Choice**: deferred

**Rationale**: deferred by review-close

### [deferred] 2026-12-25T08:31:21Z

**Decision**: differ.rs (2175 lines), desired.rs (1737), plan.rs (1622) and service/schema_apply.rs (1990) exceed the 800-line limit; all were already over and this diff grows them, mostly with inline tests (record as a follow-up split)

**Choice**: deferred

**Rationale**: deferred by review-close

### [deferred] 2026-12-25T08:31:21Z

**Decision**: ALTER TABLE SET TITLE TEMPLATE over plain SQL still accepts a multi-line template: a standalone --- line corrupts the typedef

**Choice**: deferred

**Rationale**: pre-existing over SQL; cycle 1 rework closes only the schema apply input

### [deferred] 2026-12-25T08:31:21Z

**Decision**: The doc says ops run "per-type create, add, alter... first, then every rename, then every drop last". The code sorts only `DropColumn` and `SetTitleTemplate`. An observed plan ran `drop_unique_constraint` first, and renames stay interleaved by type

**Choice**: deferred

**Rationale**: deferred by review-close
