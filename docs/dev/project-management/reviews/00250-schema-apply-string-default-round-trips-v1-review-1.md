---
prd: docs/dev/project-management/prds/wip/00250-schema-apply-string-default-round-trips-v1.md
review: 1
date: 2026-12-25
head_sha: f421b76fb512375e59a8edf57ed02eca0fe91f4c
codex_thread_id: 01a2ab81-caee-7821-8c21-26b3a86a8adc
reviewers: alice,blake,bob
agents:
  alice: available
  blake: available
  bob: available
  carl: unavailable
dispatch_rows:
  bob: 3dd7c1d3
  carl: d870a03c
---

# Review: 00250-schema-apply-string-default-round-trips-v1

Diff range: `b938477ae430f8dd0756d1ef022255762c6ccddb..f421b76fb512375e59a8edf57ed02eca0fe91f4c`

codex_rung_guard: not fired

pack: ok

## Review Summary

Reviewed: 3 completed tasks
PRDs checked: 00250-schema-apply-string-default-round-trips-v1

### Agent Status

- Alice: ✅ Available (consensus lens, legacy engine)
- Blake: ✅ Available (blind lens, PRD-only)
- Bob: ✅ Available (doubt lens, codex; D1-D5 emitted)
- Carl: ⚠️ Unavailable: gemini-run backend=copilot model=gemini-3.8-flash exited 1, "Model gemini-3.8-flash is not available". The one retry failed the same way. Exit 1 is not exit 4, so Carl is not latched for the batch.
- Eve: ⏸️ Disabled: resolved doubt reviewer is `codex` and the guard did not fire.

### Method notes

- The staged diff was path-scoped, through the `review-paths` marker, to the 8 code, test and docs files of this PRD. Autopilot store files were left out.
- The mechanical test checks read Python only, so they checked none of this PRD's Rust tests. No fail-first replay ran.
- **Consolidation was finished model-side.** `consolidate_findings.py` ran and exited 0, but its fuzzy merge put four different differ.rs findings into one row that kept only Alice's test-gap text. That hid the text of Blake's 🟠 finding. The table below splits that row by defect and joins the paraphrases. Consensus is the count of distinct reviewers for each defect.
- The e2e suite (642 passed, 2 ignored) and clippy 1.89.0 (clean) were run by the build session at `1271576`. No code changed after that commit. They were not run again in this cycle.

## Consolidated Findings

| Ref | Consensus | Severity | Issue | File | Task | Found By |
|-----|-----------|----------|-------|------|------|----------|
| R1 | [2/3] | 🟠 | A default that only the desired side has is silently treated as unchanged when the writer stores nothing for it (bare word `active`, typo `some_typo`, `NOW()`): `stored_default_form` returns `Ok(None)`, which equals a live `None`. A HEAD build dry-run of all three against columns with no default printed `no changes` and no warning. This breaks "A default that only one side has still reports it". `CURRENT_TIMESTAMP` is the one case the spec requires to stay equal; no test covers the other silent ones. The doc page (docs/src/technical/schema-apply.md:113) does not mention the silent case, and the same page says unsupported changes are never silently ignored | ddb-core/src/schema_diff/differ.rs:234 | 1 | BLAKE, ALICE |
| R2 | [2/3] | 🟡 | No test covers the PRD must-have "desired `TRUE` against stored `true`", which the diff newly makes converge: the service test writes and desires lowercase `true`, and the only `TRUE` differ case is live `TRUE`. Add `("flag", Some("true"), Some("TRUE"))` to an expect-no-warning differ test | ddb-core/src/schema_diff/differ.rs:821 | 1 | ALICE, BOB |
| R3 | [2/3] | 🟡 | No test pins the documented bare-word behavior. Add `("bare", Some("backlog"), Some("backlog"))` expecting a warning, to pin the CHANGELOG's bare-word claim | ddb-core/src/schema_diff/differ.rs:799 | 1 | ALICE, BOB |
| R4 | [2/3] | 🟡 | The `default_unchanged` comment says a literal with no stored form always counts as changed. That is false for `Ok(None)`, which matches an absent live default. Correct the comment to distinguish `Ok(None)` from `Err(_)`, which always warns | ddb-core/src/schema_diff/differ.rs:230 | 1 | BLAKE, BOB |
| R5 | [1/3] | 🟡 | `changed_string_default_still_reports_unsupported` passes against the old comparison. Add a second column with live `archived` and desired `'archived'`. Keep the expectation of exactly one warning | ddb-core/src/schema_diff/differ.rs:756 | 1 | BOB |
| R6 | [1/3] | 🟡 | Unquoted YAML scalar defaults (`default_value: 7`, `default_value: TRUE`) are dropped to `None` when parsed, because only strings are read. Against live `7` and `true`, the dry-run reports two false `default_value change is unsupported` warnings; by the same code path, a type created from such YAML would get no default. The parser is outside the differ and the PRD examples quote the literal, but the spec says "desired `0`" and "desired `TRUE`" | ddb-core/src/sql_engine/builders/schema_parse.rs:43 | general | BLAKE |
| R7 | [2/3] | ⚪ | Two changed files exceed the 800-line limit: differ.rs is 1642 lines and schema_apply.rs is 1650, mostly inline tests. Both were over the limit before this diff, so splitting out their test modules is follow-up work | ddb-core/src/schema_diff/differ.rs:1 | general | ALICE, BOB |
| R8 | [1/3] | ⚪ | `stored_default_form` repeats the probe statement and parse already in `validate_default_value` (ddb-core/src/schema_diff/desired.rs:267). One shared helper returning the column options would serve both, with the validator keeping its stricter checks. The design chose to leave the validator unchanged, so this is optional | ddb-core/src/sql_engine/helpers/types.rs:207 | 1 | ALICE |
| R9 | [1/3] | ⚪ | A desired bare word equal to a live stored bare word (the bundled kanban typedef stores `default_value: backlog`) now warns, so copying that column into a desired schema never converges until it is written as `'backlog'`. This follows from the mandated writer reduction and is noted in the CHANGELOG and docs | ddb-core/src/bundled_types.rs:121 | general | BLAKE |

## Verification-check queue

Nothing queued. Bob's VERIFY bucket is empty.

## Alice

Four issue lines: one 🟡, three ⚪. The 🟡 line holds two test gaps (R2, R3).

```text
R1: fail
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
```

## Blake

Three issue lines: one 🟠, one 🟡, one ⚪. He reproduced R1 and R6 with a CLI build in a scratch repo.

```text
B1: fail
B2: pass
B3: pass
B4: pass
B5: fail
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

Six issue lines: four 🟡 in FIX, two ⚪ in KNOWN, none in VERIFY.

```text
R1: fail
R2: fail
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

Verdict: 9 findings
Tests: 2203 passed, 0 failed, 0 skipped (suite run this cycle)
