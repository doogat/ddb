---
prd: docs/dev/project-management/prds/wip/00175-route-read-delete-through-contract-v1.md
review: 2
date: 2026-12-26
head_sha: 7bdb9da238c0120e8658cd1edb19fade679a5ed6
codex_thread_id: 01a2b221-5dfa-7733-b2e0-d25d943da5f3
reviewers: alice,blake,bob
agents:
  alice: available
  blake: available
  bob: available
  carl: unavailable
dispatch_rows:
  bob: 2b4e9a68
  carl: 1972db1c
---

# Review: 00175-route-read-delete-through-contract-v1

Diff range: `0921bdf3dc42324278eacba06877af30fde5a607..7bdb9da238c0120e8658cd1edb19fade679a5ed6`

codex_rung_guard: not fired

pack: ok

## Review Summary

Reviewed: 13 completed tasks (incremental review of the cycle 1 rework, tasks 10-13; Blake reviewed the whole PRD blind)
PRDs checked: 00175-route-read-delete-through-contract-v1

No reviewer reports that a cycle 1 finding R1-R7 is still open. No finding is critical or high.

### Agent Status

- Alice: ✅ Available (consensus lens, legacy engine)
- Blake: ✅ Available (blind lens, PRD-only)
- Bob: ✅ Available (doubt lens, codex, resumed thread; D1-D5 emitted)
- Carl: ⚠️ Unavailable: gemini-run backend=copilot model=gemini-3.8-flash exited 1, "Model gemini-3.8-flash is not available". The one retry failed the same way. Exit 1 is not exit 4, so Carl is not latched for the batch.
- Eve: ⏸️ Disabled: resolved doubt reviewer is `codex` and the guard did not fire.

### Method notes

- The staged diff was path-scoped, through the `review-paths` marker, to the PRD's code, test and docs paths.
- The mechanical test checks read Python only, so they checked none of the Rust tests. No fail-first replay ran.
- **The test suite did not run in this cycle.** The staging gate command was `cargo fmt --all -- --check` (clean at HEAD). The counts on the Tests line come from the rework session's `cargo test-ci` run at 01f705c; HEAD differs from it only in autopilot store files.
- The rework session's `cargo test -p ddb-e2e` run gave 688 passed, 1 failed, 2 ignored. The failure is `concurrent_cold_start_creates_bootstrap_the_index_and_lose_no_commit`, the flaky test that the PRD Risks section names (PRD 00248 owns it). It passed twice when run alone.
- `dev/bin/safe-showboat-verify` passed for the 00175 walkthrough in this cycle, after a rebuild at 7bdb9da. This closes R7.
- R2 is the linear scan that R1 also names; the R1 fix covers it.

## Consolidated Findings

| Ref | Consensus | Severity | Issue | File | Task | Found By |
|-----|-----------|----------|-------|------|------|----------|
| R1 | [2/3] | 🟡 | `execute_delete_plan` is 82 lines (limit 50). It was already over the limit before this rework, which added a backlink loop nested four deep. Move that loop into `surviving_backlinks(&self, plan) -> Result<Vec<(String, String)>>` and call it at the same point inside the savepoint, after the edits are indexed. A `BTreeSet` of planned ids, as `reference_edits` uses, can replace the linear `plan.iter().any` | ddb-core/src/service/delete.rs:90 | 10 | ALICE, BOB |
| R2 | [1/3] | 🟡 | The backlink loop scans the entire deletion plan for every incoming link. Extend `broken` with each `backlinks_by_target` result, then remove each planned ID in the existing deletion loop. This preserves deduplication and ordering while eliminating the quadratic membership checks. | ddb-core/src/service/delete.rs:92 | 10 | BOB |
| R3 | [1/3] | 🟡 | The new contract promises backlinks sorted by ID, but `assert_delete_reports` sorts the actual result before comparing it. Compare the returned entries directly and remove the explicit sort from the descendant test. | ddb-core/src/service/delete_tests.rs:662 | 10 | BOB |
| R4 | [1/3] | 🟡 | The reference-edit regression covers a survivor whose only link disappears. Add a survivor with both a removable reference-zone link and a surviving body link to the same target. Assert one entry and one warning after the edit. | ddb-core/src/service/delete_tests.rs:676 | 10 | BOB |
| R5 | [1/3] | 🟡 | The GraphQL normalization test also passes against the previous server and driver because the server previously supplied `null` directly. Assert the raw empty-string response before checking its normalized `Null` value. | tests/e2e/conformance/driver_graphql_test.rs:159 | 11 | BOB |
| R6 | [1/3] | 🟡 | The GraphQL driver clones the entire document to normalize one field. Make the response mutable and use `pointer_mut("/data/doogat/type")` to replace only the empty string, preserving strict handling of missing fields. | tests/e2e/conformance/driver_graphql.rs:170 | 11 | BOB |
| R7 | [1/3] | 🟡 | Walkthrough verification predates the changed backlink calculation. Run `dev/bin/safe-showboat-verify docs/dev/project-management/walkthroughs/00175-read-delete-through-contract.md` against the rebuilt revision. | docs/dev/project-management/walkthroughs/00175-read-delete-through-contract.md:1 | 9 | BOB |
| R8 | [1/3] | ⚪ | Delete still reports nothing for a survivor that links by alias (`[[Nickname]]`) or with a section (`[[<id>#Heading]]`). Reproduced both in a /tmp repo with a binary built after 01f705c. The old bare-id query missed them too, and `resolve_wikilink` (which handles aliases, not sections) has no production caller. The CHANGELOG claim "each surviving doogat that still links to any removed doogat" is therefore broader than the behavior | ddb-core/src/service/delete.rs:93 | 10 | ALICE |
| R9 | [1/3] | ⚪ | Some reference text still says delete lists only the doogats that link to "the deleted one", which omits survivors of CASCADE descendants that task 10 now reports. Also at docs/src/guide/building-apps.md:295, docs/src/guide/building-apps.md:550, docs/src/guide/building-apps.md:737 and CHANGELOG.md:36 | docs/src/technical/rest-api.md:143 | 10 | ALICE |
| R10 | [1/3] | ⚪ | `DoogatService::read_doogat` is not the "decode-and-delegate shim" that Corrections describes. It keeps its own ensure_fresh, resolve and read path and drops the reindex warnings. No production caller remains, so only direct Rust users and tests are affected. Delegating to `read` would add a parse requirement. | ddb-core/src/service/read.rs:32 | 1 | BLAKE |
| R11 | [1/3] | ⚪ | The service freshness contract list still names only `read_doogat`, `get_doogat_parsed` and `delete_doogat`. It omits `read` and `delete`, which are now the entrypoints for CLI, FFI, GraphQL and REST. | docs/src/technical/walkthrough.md:133 | 3 | BLAKE |

### Auto-dismissed (ledger)

- [BLAKE] ⚪ The single-commit revert path that the PRD Risks section requires is not named. The PRD 00175 rows carry no revert path, unlike the 00176 and 00178 compatibility notes (lines 117 and 176), and the D-15 migration note and CHANGELOG entries name none either. | File: docs/src/technical/compatibility-checklist.md:90 — single-voice, so no task; the PRD Risks section requires the revert path, so it stays open for the done gate

## Verification-check queue

Nothing queued. Bob's one VERIFY item (R7) was run in this cycle and passed.

## Alice

Three issue lines: one 🟡, two ⚪.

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
R13: pass
```

## Blake

Three issue lines, all ⚪. One of them repeats a settled deferral and was dismissed through the ledger.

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

Six in FIX, one in VERIFY, none in KNOWN. All 🟡.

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
R12: fail
R13: pass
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

Verdict: 11 findings
Tests: 2311 passed, 0 failed, 0 skipped (cargo test-ci at 01f705c in the rework session; HEAD has the same code)
