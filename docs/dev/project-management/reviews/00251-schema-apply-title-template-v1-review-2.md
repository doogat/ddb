---
prd: docs/dev/project-management/prds/wip/00251-schema-apply-title-template-v1.md
review: 2
date: 2026-12-25
head_sha: f04bdcb17970d3e9085601b22132c22a25ea1b9f
codex_thread_id: 01a2ac10-08cd-7b52-9f0d-a4e382cc400f
reviewers: alice,blake,bob
agents:
  alice: available
  blake: available
  bob: available
  carl: unavailable
dispatch_rows:
  bob: 16fef60b
  carl: 1b8a5944
---

# Review: 00251-schema-apply-title-template-v1

Diff range: `21af117aa2749abb5a11e08efc801202556dfb4a..f04bdcb17970d3e9085601b22132c22a25ea1b9f`

codex_rung_guard: not fired

pack: ok

## Review Summary

Reviewed: 11 completed tasks (incremental review of rework tasks 8-11)
PRDs checked: 00251-schema-apply-title-template-v1

### Agent Status

- Alice: ✅ Available (consensus lens, legacy engine)
- Blake: ✅ Available (blind lens, PRD-only)
- Bob: ✅ Available (doubt lens, codex, resumed thread; D1-D5 emitted)
- Carl: ⚠️ Unavailable: gemini-run backend=copilot model=gemini-3.8-flash exited 1, "Model gemini-3.8-flash is not available". The one retry failed the same way. Exit 1 is not exit 4, so Carl is not latched for the batch.
- Eve: ⏸️ Disabled: resolved doubt reviewer is `codex` and the guard did not fire.

### Method notes

- The staged diff was path-scoped, through the `review-paths` marker, to the 13 code, test and docs files of this PRD.
- The mechanical test checks read Python only, so they checked none of the Rust tests. No fail-first replay ran.
- **Consolidation was finished model-side.** `consolidate_findings.py` ran and exited 0 with 9 rows. The duplicated rejection loop, raised by Alice and Bob in different words, was joined into R1. 8 rows remain. Nothing was auto-dismissed by the ledger.
- Run in this session at HEAD: `cargo test -p ddb-e2e schema_apply` gave 19 passed, 0 failed; `cargo +1.89.0 clippy --workspace --all-targets -- -D warnings` was clean.
- No reviewer reported a cycle 1 finding that the rework was meant to fix as still open.

## Consolidated Findings

| Ref | Consensus | Severity | Issue | File | Task | Found By |
|-----|-----------|----------|-------|------|------|----------|
| R1 | [2/3] | 🟡 | The new helper `assert_title_template_rejected` repeats the loop already in `rejects_non_string_title_template`; replace that test's body with `assert_title_template_rejected(&["{link.title}", "42", "[a, b]", "[]", "{}", "true"])`, which keeps its asserts and adds the error-kind check | ddb-core/src/schema_diff/desired.rs:1567 | 8 | ALICE, BOB |
| R2 | [1/3] | 🟡 | `from_serde_yaml(template.into())` wraps a `String` into a YAML value only to convert it back; insert `Value::String(template)` directly (`Value` is already imported) | ddb-core/src/schema_diff/desired.rs:87 | 9 | ALICE |
| R3 | [1/3] | ⚪ | The new `parse_title_template` shares its name with the placeholder parser in `ddb-core/src/sql_engine/helpers/template.rs:38`, which does something different; rename it to say it normalizes the desired value, for example `normalize_desired_title_template` | ddb-core/src/schema_diff/desired.rs:128 | 9 | ALICE |
| R4 | [1/3] | ⚪ | `SchemaDoc::from_yaml` is 94 lines, over the 50-line limit; it was already over before this PRD (86 lines) and this rework made it shorter, so record it with the deferred module split, with no change needed here | ddb-core/src/schema_diff/desired.rs:30 | general | ALICE |
| R5 | [1/3] | ⚪ | `title_template: ""` (or a blank block scalar) now aborts the whole apply with `SCHEMA_APPLY_PARTIAL` and a raw "sql parser error", rolling back unrelated ops. The differ still plans the unrunnable `SET TITLE TEMPLATE ''`, so dry-run does not warn. The engine behaviour is unchanged (out of scope) and the docs state the failure. Reproduced on an existing type | ddb-core/src/schema_diff/desired.rs:144 | general | BLAKE |
| R6 | [1/3] | ⚪ | Column drops sort after `SetTitleTemplate`, so a new `{link.nick}` template passes engine validation while the same apply drops `person.nick`. Apply succeeds, the second run says `no changes`, and the template is left dangling (reproduced) | ddb-core/src/schema_diff/differ.rs:44 | general | BLAKE |
| R7 | [1/3] | ⚪ | Behaviour the PRD does not specify: (a) renaming a dereferenced column plans `DropTitleTemplate` plus `SetTitleTemplate`, not one set; (b) apply rejects non-string and multi-line templates and trims trailing line breaks. Both are documented and look like deliberate hardening; I did not count them as B6 scope creep | ddb-core/src/schema_diff/differ.rs:66 | general | BLAKE |
| R8 | [1/3] | ⚪ | The doc says ops run "per-type create, add, alter... first, then every rename, then every drop last". The code sorts only `DropColumn` and `SetTitleTemplate`. An observed plan ran `drop_unique_constraint` first, and renames stay interleaved by type | docs/src/technical/schema-apply.md:62 | general | BLAKE |

## Verification-check queue

Nothing queued. Bob's VERIFY bucket is empty.

## Alice

Four issue lines: two 🟡, two ⚪.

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

Four issue lines, all ⚪.

```text
B1: pass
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

One in FIX (🟡), none in VERIFY, none in KNOWN.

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
R12: pass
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

Verdict: 8 findings
Tests: 2242 passed, 0 failed, 0 skipped (reused from last-verification.json at 9b4b8c6)
