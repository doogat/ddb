---
prd: docs/dev/project-management/prds/wip/00175-route-read-delete-through-contract-v1.md
review: 1
date: 2026-12-26
head_sha: 0921bdf3dc42324278eacba06877af30fde5a607
codex_thread_id: 01a2b221-5dfa-7733-b2e0-d25d943da5f3
reviewers: alice,blake,bob
agents:
  alice: available
  blake: available
  bob: available
  carl: unavailable
dispatch_rows:
  bob: 1f13c6a0
  carl: f7c65fbb
---

# Review: 00175-route-read-delete-through-contract-v1

Diff range: `78c0d82d9abd3ca82995a76184964ca6f9581d05..0921bdf3dc42324278eacba06877af30fde5a607`

codex_rung_guard: not fired

pack: ok

## Review Summary

Reviewed: 9 completed tasks (full review)
PRDs checked: 00175-route-read-delete-through-contract-v1

### Agent Status

- Alice: ✅ Available (consensus lens, legacy engine)
- Blake: ✅ Available (blind lens, PRD-only)
- Bob: ✅ Available (doubt lens, codex; D1-D5 emitted)
- Carl: ⚠️ Unavailable: gemini-run backend=copilot model=gemini-3.8-flash exited 1, "Model gemini-3.8-flash is not available". The one retry failed the same way. Exit 1 is not exit 4, so Carl is not latched for the batch.
- Eve: ⏸️ Disabled: resolved doubt reviewer is `codex` and the guard did not fire.

### Method notes

- The staged diff was path-scoped, through the `review-paths` marker, to the PRD's code, test and docs paths. Autopilot store files and the foreign commit 428b6da (release workflow, getting-started guide) were left out; the one CHANGELOG entry of that commit is in the diff.
- The mechanical test checks read Python only, so they checked none of the Rust tests. No fail-first replay ran.
- **The test suite did not run in this cycle.** The gate command of the staging call was `cargo fmt --all -- --check` (clean at HEAD). The counts on the Tests line come from the build session's `cargo test-ci` run at 1dec1d3. `git diff --stat 1dec1d3 HEAD` shows only autopilot store files and `meta/assumptions.md`, so the code is identical.
- **Consolidation was finished model-side.** `consolidate_findings.py` ran and exited 0 with 28 rows. It folded two different findings on `delete.rs:69` (Blake's unreported links to deleted descendants, Alice's path-form links) into the false-warning row and lost their text; both are restored here as R3. Rows that name one defect were joined: the GraphQL type (all three reviewers), the read shim (Alice, Blake), the FFI warning mapping, invariant I7, the parity fixture size, and the file sizes (Alice, Bob). 23 rows remain.
- R2 and R3 were checked against the code: `execute_delete_plan` reads `backlinking_doogat_paths(root_id)` before the edits and removals, by bare root id only.

## Consolidated Findings

| Ref | Consensus | Severity | Issue | File | Task | Found By |
|-----|-----------|----------|-------|------|------|----------|
| R1 | [3/3] | 🟠 | GraphQL `Doogat.type` changed from "" to null for an untyped doogat on every path that uses `doogat_to_value` (commit 5a52c29, breaking). The PRD does not ask for it, and task 5 says "The GraphQL and REST value shapes of a read do not change". Restore the "" wire value (to_gql.rs and its test), map "" to Null in the GraphQL conformance driver, and remove the matching text from CHANGELOG.md, docs/src/technical/server.md and docs/src/guide/building-apps.md | ddb-server/src/schema/base_types/to_gql.rs:164 | 6 | ALICE, BLAKE, BOB |
| R2 | [2/3] | 🟠 | Delete emits false BROKEN_BACKLINK entries and warnings, because `broken` is collected before the cascade plan and the reference edits are applied. Reproduced twice with target/debug/ddb: (a) deleting a parent with an ON DELETE CASCADE child removes both, yet warns that the deleted child "still references the deleted doogat"; (b) a survivor whose only link is a reference-zone line has that line stripped in the same commit and is still reported. The existing cascade tests ignore the delete output. Report only sources that survive the plan and still hold a link after the edits; add tests for both cases | ddb-core/src/service/delete.rs:69 | 1 | ALICE, BLAKE |
| R3 | [2/3] | 🟠 | Delete does not report real broken links. Backlinks are queried by the bare id of the root only, so there is no entry and no warning for (a) a surviving doogat that links to a cascade-deleted descendant, and (b) a body link in path form, `[[ddb/<id>.md]]`, to the deleted doogat. Both reproduced. The PRD requires one BrokenBacklink entry per dangling reference. Query every id and path of the plan with `backlinks_by_target`, one entry per surviving source; add tests for both cases | ddb-core/src/service/delete.rs:69 | 1 | ALICE, BLAKE |
| R4 | [2/3] | 🟡 | `get_doogat_parsed` repeats the resolve, read, parse and `updated_at` steps of the new `read`, but the PRD describes it as a decode-and-delegate shim. Replace its body with `Ok(self.read(ReadCommand { id: id.to_string() })?.value.doogat)`. `read_doogat` returns raw text without a parse, so it must stay able to return a malformed file | ddb-core/src/service/read.rs:44 | 1 | ALICE, BLAKE |
| R5 | [2/3] | 🟡 | The `AppWarning` to `SchemaWarningRecord` closure appears three times (schema apply, read, delete). Add one `impl From<AppWarning> for SchemaWarningRecord` and use it in the three `from_output` functions | ddb-core/src/ffi/records.rs:386 | 2 | ALICE, BOB |
| R6 | [2/3] | 🟡 | Invariant I7 is still wrong after this edit. It says "GAP (00172, 00176-00178)", that the search command DTOs are dead code, that FFI CRUD takes raw markdown and cannot surface warnings, and it describes the actor as twin enums, but PRDs 00172 and 00176-00178 are done | docs/src/technical/invariants.md:68 | 8 | ALICE, BOB |
| R7 | [2/3] | 🟡 | The new `read_delete_parity` function is 51 lines, over the 50-line limit. Move the `RD_NOTE` schema literal to module scope | tests/e2e/conformance/workflows.rs:110 | 6 | ALICE, BOB |
| R8 | [2/3] | ⚪ | The diff adds to files that were already over 800 lines: rest.rs (972) and ddb-core/src/ffi/tests.rs (2061) | ddb-server/src/rest.rs:75 | general | ALICE, BOB |
| R9 | [1/3] | 🟠 | The walkthrough hardcodes the developer's checkout and debug binary. Another checkout can fail or verify the wrong revision | docs/dev/project-management/walkthroughs/00175-read-delete-through-contract.md:8 | 9 | BOB |
| R10 | [1/3] | 🟡 | The walkthrough continues after its fixed working directory already exists. Concurrent or interrupted runs can overwrite fixtures and consume another run's PID | docs/dev/project-management/walkthroughs/00175-read-delete-through-contract.md:9 | 9 | BOB |
| R11 | [1/3] | 🟡 | `lookup_updated_at(...).unwrap_or(None)` silently converts an index failure into an absent timestamp | ddb-core/src/service/read.rs:20 | 1 | BOB |
| R12 | [1/3] | 🟡 | The read tests compare content from a stable repository, so a second identical file read would pass them. Add a counting Git backend and assert exactly one read | ddb-core/src/service/mock_index_tests.rs:581 | 1 | BOB |
| R13 | [1/3] | 🟡 | The parity tests construct expected values with the same `read_value` and `delete_value` helpers as the drivers. A shared regression that discards backlink ids can pass every normalized delete comparison | tests/e2e/conformance/cross_driver_read_delete.rs:124 | 6 | BOB |
| R14 | [1/3] | 🟡 | The CLI driver allocates a trimmed copy of every successful response before dispatch, then parses the original bytes for reads | tests/e2e/conformance/driver_cli.rs:85 | 6 | BOB |
| R15 | [1/3] | 🟡 | The server Git fixture inherits `core.autocrlf`, so Git can normalize the CRLF bytes that the new read-pool test expects to preserve | ddb-server/src/test_fixtures.rs:25 | 5 | BOB |
| R16 | [1/3] | 🟡 | The GraphQL mutation description promises dangling wikilink cleanup while the new contract reports surviving references | ddb-server/src/schema/mutations/operations.rs:213 | 4 | BOB |
| R17 | [1/3] | 🟡 | The GraphQL read migration examples omit the mandatory `extensions.warnings` array | docs/src/guide/building-apps.md:221 | 8 | BOB |
| R18 | [1/3] | 🟡 | The compatibility checklist lacks the PRD 00175 revert path that the PRD risk mitigation requires | docs/src/technical/compatibility-checklist.md:89 | 8 | BOB |
| R19 | [1/3] | 🟡 | The REST driver sends `dryRun` and `allowDestructive`, but the tests exercise neither flag explicitly | tests/e2e/conformance/driver_rest.rs:163 | 6 | BOB |
| R20 | [1/3] | 🟡 | The actor discards the preliminary read's warnings when that read fails after refreshing the index | ddb-server/src/actor/mod.rs:357 | 4 | BOB |
| R21 | [1/3] | 🟡 | The results do not record a negative conformance experiment for the REST delete mapping | tests/e2e/conformance/driver_rest.rs:125 | 6 | BOB |
| R22 | [1/3] | 🟡 | Dynamic typedefs can collide with the fixed GraphQL types `DeleteResult` and `BrokenBacklink`. The PRD defers the whole collision class (also `SyncResult` and `SchemaApplyReport`) and asks for one deferred item at PRD end | ddb-server/src/schema/mod.rs:83 | 4 | BOB |
| R23 | [1/3] | ⚪ | The actor tests define their own `commit_linked_doogats` and `backlink_warning`, which near-duplicate the shared ones in ddb-server/src/test_fixtures.rs | ddb-server/src/actor/tests/events.rs:240 | 4 | ALICE |

## Verification-check queue

Nothing queued. Bob's VERIFY items R19 and R20 ask for new tests and name no command. R21 names a command, but only after a temporary code change, so it is not queued: command shape.

## Alice

Nine issue lines: two 🟠, three 🟡, four ⚪. The false warnings and the missed path-form links were reproduced in a throwaway repository.

```text
R1: pass
R2: pass
R3: pass
R4: pass
R6: pass
R7: pass
R8: pass
R9: fail
R10: pass
R11: pass
R12: fail
R13: fail
```

## Blake

Four issue lines: two 🟠 (both reproduced with `ddb delete`), two ⚪.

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
B15: fail
B16: pass
B17: pass
B18: pass
B19: pass
```

## Bob

Fourteen in FIX (two 🟠), three in VERIFY, two in KNOWN.

```text
R1: fail
R2: fail
R3: pass
R4: pass
R6: pass
R7: pass
R8: pass
R9: fail
R10: fail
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

Verdict: 23 findings
Tests: 2305 passed, 0 failed, 0 skipped (cargo test-ci at 1dec1d3 in the build session; HEAD has the same code)
