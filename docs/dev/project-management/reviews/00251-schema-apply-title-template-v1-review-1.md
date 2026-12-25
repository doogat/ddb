---
prd: docs/dev/project-management/prds/wip/00251-schema-apply-title-template-v1.md
review: 1
date: 2026-12-25
head_sha: 21af117aa2749abb5a11e08efc801202556dfb4a
codex_thread_id: 01a2ac10-08cd-7b52-9f0d-a4e382cc400f
reviewers: alice,blake,bob
agents:
  alice: available
  blake: available
  bob: available
  carl: unavailable
dispatch_rows:
  bob: 4ee851fc
  carl: 9be5cb93
---

# Review: 00251-schema-apply-title-template-v1

Diff range: `db03bd5afd01850e1bc6268e60718c425cb77baf..21af117aa2749abb5a11e08efc801202556dfb4a`

codex_rung_guard: not fired

pack: ok

## Review Summary

Reviewed: 7 completed tasks (full review)
PRDs checked: 00251-schema-apply-title-template-v1

### Agent Status

- Alice: ✅ Available (consensus lens, legacy engine)
- Blake: ✅ Available (blind lens, PRD-only)
- Bob: ✅ Available (doubt lens, codex; D1-D5 emitted)
- Carl: ⚠️ Unavailable: gemini-run backend=copilot model=gemini-3.8-flash exited 1, "Model gemini-3.8-flash is not available". The one retry failed the same way. Exit 1 is not exit 4, so Carl is not latched for the batch.
- Eve: ⏸️ Disabled: resolved doubt reviewer is `codex` and the guard did not fire.

### Method notes

- The staged diff was path-scoped, through the `review-paths` marker, to the 13 code, test and docs files of this PRD. Autopilot store files were left out.
- The mechanical test checks read Python only, so they checked none of the Rust tests. No fail-first replay ran.
- **Consolidation was finished model-side.** `consolidate_findings.py` ran and exited 0 with 19 rows. Three pairs that name one defect were joined: the oversized `diff` function (Alice, Bob), the module sizes (Alice, Bob), and the empty-string template (Alice, Blake). 16 rows remain. The issue text of R1 was re-worded where it held a pipe character.
- Bob's VERIFY item on the two server apply test targets was run in this session at HEAD: `cargo test -p ddb-server --test graphql_apply_schema_t161 --test rest_apply_schema_t161` gave 10 passed, 0 failed (6 and 4).

## Consolidated Findings

| Ref | Consensus | Severity | Issue | File | Task | Found By |
|-----|-----------|----------|-------|------|------|----------|
| R1 | [1/3] | 🟠 | A title template that ends in a newline never converges. This includes an ordinary YAML block scalar (literal or folded `title_template`). Reproduced in a temp repo: each rerun emits `set_title_template` again and adds a git commit. The typedef file is written as a block scalar, but the frontmatter split joins lines without the final newline, so when `title_template` is the last key the live value reads back without it and always differs from the desired one. The inline and e2e tests use only single-line values | ddb-core/src/parser/zones.rs:46 | general | BLAKE |
| R2 | [1/3] | 🟠 | The dereferenced rename regression can pass against the old implementation because creation ignored the template and subsequent applies only warned. Assert the stored `{link.title}` before renaming, the exact drop/rename/set sequence, and the stored `{ref.title}` afterwards | ddb-core/src/service/schema_apply.rs:1968 | 5 | BOB |
| R3 | [1/3] | 🟠 | A multiline template containing a standalone `---` line can corrupt the typedef according to design review dispatch 2. Schema apply now exposes this existing SQL serialization defect. The design explicitly deferred the serializer repair | ddb-core/src/schema_diff/desired.rs:71 | 4 | BOB |
| R4 | [1/3] | 🟠 | Body-column renames can rewrite headings that share the old name's prefix. Design review dispatch 3 explicitly excluded this existing heading-matching defect from the buffered-read fix | ddb-core/src/sql_engine/ddl/rename.rs:356 | 2 | BOB |
| R5 | [2/3] | 🟡 | `diff` grew past the 50-line limit (now lines 14-69, 56 lines), and it clones every live schema even when no rename needs a template drop. Move the `Some(current)` arm (renames, template pre-drop, `diff_type`) into a `diff_existing_type(desired_type, current, desired, &mut plan)` helper, with `Cow::Borrowed` and `to_mut()` only for the pre-drop | ddb-core/src/schema_diff/differ.rs:14 | 3 | ALICE, BOB |
| R6 | [2/3] | 🟡 | differ.rs (2175 lines), desired.rs (1737), plan.rs (1622) and service/schema_apply.rs (1990) exceed the 800-line limit; all were already over and this diff grows them, mostly with inline tests (record as a follow-up split) | ddb-core/src/schema_diff/differ.rs:909 | general | ALICE, BOB |
| R7 | [1/3] | 🟡 | The non-string `title_template` check is inlined in the already oversized `SchemaDoc::from_yaml`; extract it into a `validate_title_template_value(map, &name)?` helper beside `validate_zone_tokens`, which the design says it mirrors | ddb-core/src/schema_diff/desired.rs:69 | 4 | ALICE |
| R8 | [1/3] | 🟡 | No showboat walkthrough for 00251; AGENTS.md requires one per PRD that adds user-facing behavior, and apply now sets, changes and removes title templates (create it under docs/dev/project-management/walkthroughs/ with the showboat CLI) | N/A | general | ALICE |
| R9 | [1/3] | 🟡 | The CLI smoke test accepts `no changes` alongside `SCHEMA_UNSUPPORTED_CHANGE`. Add the negative stderr assertion already used by the adjacent test to both applies | tests/e2e/schema_apply.rs:543 | 6 | BOB |
| R10 | [1/3] | 🟡 | The invalid-literal test passes against the old regex. Seed the retained template with a doubled quote and assert its decoded value survives every rejected statement | ddb-core/src/sql_engine/tests.rs:3081 | 1 | BOB |
| R11 | [1/3] | 🟡 | The null-template test compares complete debug strings after already checking the relevant field. Remove the debug comparison and the auxiliary keyless document, or compare the typed schemas directly | ddb-core/src/schema_diff/desired.rs:1593 | 4 | BOB |
| R12 | [1/3] | 🟡 | The operation-order documentation says every rename follows additive changes and every drop comes last. The stable sort preserves per-type rename order, and template drops can precede renames. Replace both ordering paragraphs with the three actual groups and state that restoration requires a desired template | docs/src/technical/schema-apply.md:62 | 7 | BOB |
| R13 | [1/3] | 🟡 | Cross-type ordering is tested only at the plan level. Add a service test with an existing target whose new field is referenced by an earlier type's template. Apply both changes together and assert the stored template and zero operations on reapply. This checks that validation sees buffered target changes | ddb-core/src/schema_diff/differ.rs:62 | 5 | BOB |
| R14 | [1/3] | 🟡 | The supplied test results do not identify the two required server integration targets. Check the CI results for `cargo test -p ddb-server --test graphql_apply_schema_t161 --test rest_apply_schema_t161` | N/A | general | BOB |
| R15 | [2/3] | ⚪ | `title_template: ""` is not treated as absent: the plan emits `set_title_template` with `''`, the engine rejects it and the whole apply rolls back with `SCHEMA_APPLY_PARTIAL`. The docs omit this; add one sentence beside the absent/null rule | docs/src/technical/schema-apply.md:69 | 7 | ALICE, BLAKE |
| R16 | [1/3] | ⚪ | Behaviour beyond the PRD: a drop and reset of the template around a column rename, and rejection of a non-string `title_template` (null treated as absent). Both look like needed safeguards and are documented; recorded for scope awareness, no change requested | ddb-core/src/schema_diff/differ.rs:25 | general | BLAKE |

## Verification-check queue

Nothing queued. Bob's one VERIFY item with an exact command (R14) was run in this session and passed. His other VERIFY item (R13) asks for a new test and names no command.

## Alice

Five issue lines: three 🟡, two ⚪.

```text
R1: pass
R2: pass
R3: pass
R4: pass
R6: pass
R7: pass
R8: pass
R9: pass
R10: pass
R11: pass
R12: fail
R13: fail
```

## Blake

Three issue lines: one 🟠 (reproduced in a temp repo), two ⚪.

```text
B1: fail
B2: pass
B3: pass
B4: pass
B5: pass
B6: pass
B7: pass
B8: pass
B9: pass
B10: pass
B11: pass
B12: pass
B13: pass
B14: pass
B15: pass
B16: pass
B17: pass
B18: pass
B19: pass
```

## Bob

Six in FIX (one 🟠), two in VERIFY, four in KNOWN (two 🟠). The KNOWN item on a renamed or dropped target field that leaves a template rendering empty was not kept as a row by the consolidator run; the design accepts it (Risks & edge cases).

```text
R1: fail
R2: fail
R3: pass
R4: pass
R6: pass
R7: fail
R8: pass
R9: pass
R10: pass
R11: pass
R12: fail
R13: fail
D1: pass
D2: pass
D3: pass
D4: pass
D5: pass
```

## Carl

Not run (see Agent Status). No output was published or consolidated.

## Follow-up Tasks Created

None by this skill (task creation belongs to the decision gate).

Verdict: 16 findings
Tests: 2237 passed, 0 failed, 0 skipped (suite run this cycle)
