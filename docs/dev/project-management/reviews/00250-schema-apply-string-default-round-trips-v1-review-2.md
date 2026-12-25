---
prd: docs/dev/project-management/prds/wip/00250-schema-apply-string-default-round-trips-v1.md
review: 2
date: 2026-12-25
head_sha: 84bcdef85310f1a4d877586d844852fb689d062b
codex_thread_id: 01a2ab81-caee-7821-8c21-26b3a86a8adc
reviewers: alice,blake,bob
agents:
  alice: available
  blake: available
  bob: available
  carl: unavailable
dispatch_rows:
  bob: 6c53891a
  carl: 8c230cf8
---

# Review: 00250-schema-apply-string-default-round-trips-v1

Diff range: `f421b76fb512375e59a8edf57ed02eca0fe91f4c..84bcdef85310f1a4d877586d844852fb689d062b`

codex_rung_guard: not fired

pack: ok

## Review Summary

Reviewed: 4 completed tasks (incremental: the cycle 1 rework, task 4)
PRDs checked: 00250-schema-apply-string-default-round-trips-v1

### Agent Status

- Alice: ✅ Available (consensus lens, legacy engine)
- Blake: ✅ Available (blind lens, PRD-only)
- Bob: ✅ Available (doubt lens, codex, resumed thread; D1-D5 emitted)
- Carl: ⚠️ Unavailable: gemini-run backend=copilot model=gemini-3.8-flash exited 1, "Model gemini-3.8-flash is not available". The one retry failed the same way. Exit 1 is not exit 4, so Carl is not latched for the batch.
- Eve: ⏸️ Disabled: resolved doubt reviewer is `codex` and the guard did not fire.

### Method notes

- The staged diff was path-scoped, through the `review-paths` marker, to the 8 code, test and docs files of this PRD; 3 of them changed in this range. Autopilot store files were left out.
- The mechanical test checks read Python only, so they checked none of the Rust tests. No fail-first replay ran.
- **Consolidation was finished model-side.** `consolidate_findings.py` ran and exited 0. It kept Alice's and Bob's reports of the same missing `CURRENT_TIMESTAMP` test as two rows; the table below joins them into R1.
- Cycle 1's four fixed findings (missing report for a default the writer cannot store, two missing tests, wrong comment) were not raised again by any reviewer.

## Consolidated Findings

| Ref | Consensus | Severity | Issue | File | Task | Found By |
|-----|-----------|----------|-------|------|------|----------|
| R1 | [2/3] | 🟡 | The timestamp tests leave both `live.is_none()` and `trim()` in the `Ok(None)` arm unguarded. If `live.is_none() &&` is removed, every test still passes, and a live default replaced by desired `CURRENT_TIMESTAMP` then goes unreported. Add `("replaced", Some("active"), Some("CURRENT_TIMESTAMP"))` to a differ test expecting one warning, and a whitespace-padded `CURRENT_TIMESTAMP` against no live default expecting no warning | ddb-core/src/schema_diff/differ.rs:236 | 4 | ALICE, BOB |
| R2 | [1/3] | 🟡 | A default that apply accepts but the writer cannot store never converges: `CURRENT_DATE` on a new type applies, and the next dry-run reports `default_value change is unsupported` (reproduced; `now()` and bare words take the same path). The PRD says a default apply wrote compares equal, and its reduce-then-compare rule would give none == none here. The code limits that equality to `CURRENT_TIMESTAMP`; the CHANGELOG and docs describe this behavior | ddb-core/src/schema_diff/differ.rs:236 | 1 | BLAKE |
| R3 | [1/3] | ⚪ | Desired `CURRENT_TIMESTAMP` on an existing column with no default prints `no changes` (reproduced), and no default is added, so a one-sided default goes unreported. The writer stores nothing for it, so this cannot be told apart from a matching default without a writer change. The doc sentence "the exception when the column has no stored default" does not say the request is ignored | ddb-core/src/schema_diff/differ.rs:236 | 1 | BLAKE |
| R4 | [1/3] | ⚪ | The doc says the desired schema uses the same vocabulary as a typedef, but a typedef stores `default_value: todo` (docs/src/guide/building-apps.md:782) while desired needs `'todo'`, so a copied typedef column now warns. The new paragraph also states the bare-word rule twice | docs/src/technical/schema-apply.md:113 | 2 | BLAKE |

### Auto-dismissed (ledger)

- BLAKE 🟡 An unquoted YAML default (`default_value: 7`, `TRUE`) is silently dropped because only strings are read (ddb-core/src/sql_engine/builders/schema_parse.rs:43). Matched the cycle 1 settled deferral: existing parser behavior, outside this PRD's modules; the design records it as a follow-up.

## Verification-check queue

Nothing queued. Bob's VERIFY bucket is empty.

## Alice

One issue line, 🟡 (R1).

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

Four issue lines: two 🟡 (one auto-dismissed), two ⚪. He reproduced the behaviors with a CLI build in a scratch repo.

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

One 🟡 in FIX (R1). VERIFY and KNOWN are empty.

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

Verdict: 4 findings
Tests: 2204 passed, 0 failed, 0 skipped (reused from last-verification.json at ef75692)
