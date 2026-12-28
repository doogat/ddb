---
prd: docs/dev/project-management/prds/wip/00268-quote-frontmatter-text-that-yaml-misreads-v1.md
review: 2
date: 2026-12-28
head_sha: 69e8be9f8578f5abd0c62d46bb9ddfb15e21cd66
codex_thread_id: 01a2bccf-ce28-7593-92bd-a51e2883fe27
reviewers: alice,blake,bob
agents:
  alice: available
  blake: available
  bob: available
  carl: unavailable
dispatch_rows:
  bob: 73259b75
  carl: 4d81d972
---

# Review: 00268-quote-frontmatter-text-that-yaml-misreads-v1

Diff range: `55aa641e4d79bfa7607c1e092f1d92510d5c8b45..69e8be9f8578f5abd0c62d46bb9ddfb15e21cd66`

codex_rung_guard: not fired

pack: ok

## Review Summary

Reviewed: 6 completed tasks (incremental review of rework tasks 4, 5 and 6; Blake reviewed the whole PRD)
PRDs checked: 00268-quote-frontmatter-text-that-yaml-misreads-v1

The five reworked findings of cycle 1 are resolved. One finding is high, and a probe refuted it (see Method notes). One medium finding has three voices: the changelog says that a conflict no longer falls back, but two reproduced inputs still do.

### Agent Status

- Alice: ✅ Available (consensus lens, legacy engine)
- Blake: ✅ Available (blind lens, PRD-only)
- Bob: ✅ Available (doubt lens, codex, resumed thread; D1-D5 emitted)
- Carl: ⚠️ Unavailable: gemini-run backend=copilot model=gemini-3.8-flash exited 1, "Model gemini-3.8-flash is not available". The one retry failed the same way. Exit 1 is not exit 4, so Carl is not latched for the batch.
- Eve: ⏸️ Disabled: resolved doubt reviewer is `codex` and the guard did not fire.

### Method notes

- The staged diff was path-scoped, through the `review-paths` marker, to the code, test and docs paths.
- The mechanical test checks read Python only, so they checked none of the Rust tests. No fail-first replay ran.
- **The full test suite did not run in this cycle.** The staging gate command was `cargo fmt --all -- --check` (clean at HEAD). The counts on the Tests line are the sum of three result lines (47, 1925, 396) in docs/dev/tmp/gate-444498b.log, from the rework session. HEAD differs from 444498b only in autopilot store files. Blake ran `crdt_determinism` (7 passed) and the two title-quote e2e tests (2 passed) in this cycle.
- **Consolidation was corrected by hand after the script.** The script gave 12 single-voice rows. Alice's empty `tags:` row, Blake's 64-bit integer row and Bob's changelog row all say that the claim at CHANGELOG.md:71 is too wide, so they are one row (R1) here. No finding was dropped.
- **R2 was tested by the orchestrator and is refuted.** `parse_frontmatter` reads `title: !custom example` as the plain text `example`, also for a tag item and a type. So each ddb write drops the YAML tag, with or without a merge, and the resolved file is correct for that reading. The rework loses nothing that the file kept before.
- **R5 was tested by the same probe.** The saved file holds `title: true`, `type: 123` and tag `123` without quotes. Only the intermediate text of `merge_frontmatter` has quotes.
- **R8 was checked against the log of the rework session.** The two e2e failures are a REST setup failure in `conformance/cross_driver_schema_apply.rs:163` and a failed HTTP request in `common.rs:186`. Neither is a title-quote scenario.

## Consolidated Findings

| Ref | Consensus | Severity | Issue | File | Task | Found By |
|-----|-----------|----------|-------|------|------|----------|
| R1 | [3/3] | 🟡 | The changelog says a conflict no longer falls back to the last writer for the whole file, but it still does for two reproduced inputs. (a) An empty `tags:` key, which the parser reads as no tags: the merge writes `tags: null` and `parse_frontmatter` rejects that ("expected a sequence"). (b) A title, tag or type that is an integer beyond 64 bits, for example 18446744073709551616: `merge_frontmatter` fails with "invalid type: integer as u128". Fix: read a null `tags` as an empty list in `yaml_to_map`, test an unchanged empty `tags:` and one side that removes every tag and leaves `tags:`, both through `resolve_conflicts`, and limit the changelog statement to fallback caused by the values it lists | ddb-core/src/crdt_resolver/frontmatter.rs:392 | 4 | ALICE, BLAKE, BOB |
| R2 | [1/3] | 🟠 | The new `SourceText` visitor strips explicit YAML tags from tagged scalars. For `title: !custom example`, `is_scalar` accepts the tagged value and replaces the entire value with a string. Preserve `Value::Tagged` and apply source-text recovery only to untagged numbers and booleans. Add a regression test for tagged titles and tag items. | ddb-core/src/crdt_resolver/frontmatter.rs:296 | 4 | BOB |
| R3 | [1/3] | 🟡 | Outside the PRD's title/tag/type scope, same failure: frontmatter keys are written raw. `ddb update <id> --set '@x=1'` commits `@x: '1'`, returns a YAML error, and the document is then "not found". The merge writer also writes keys raw (frontmatter.rs:444 and :463), so a key such as "a: b" makes the merge fail. | ddb-core/src/parser/yaml_bridge.rs:142 | general | BLAKE |
| R4 | [1/3] | ⚪ | Outside the PRD's title/tag/type scope: `date` is still written unquoted. With a user column named `date`, SQL INSERT of '@x' fails with a YAML error and '# x' is silently stored as empty. A merged quoted date such as "- x" yields unreadable output, so the sync falls back to the last writer. | ddb-core/src/parser/mod.rs:45 | general | BLAKE |
| R5 | [1/3] | 🟡 | The new scalar writer quotes canonical `title: true` and `title: 123` in `merge_frontmatter`, contrary to the specified unchanged-byte rule. Retain `yaml_quote` for canonical spellings and test the merged YAML bytes directly. | ddb-core/src/crdt_resolver/frontmatter.rs:436 | 4 | BOB |
| R6 | [1/3] | 🟡 | The quoting-only merge test covers `1.10` and `0x1F` but omits the requested `1e3` and `True` cases. Add both to the table against a real rename. | ddb-core/src/crdt_resolver/tests/value_types.rs:283 | 4 | BOB |
| R7 | [1/3] | 🟡 | The collection preservation test would pass if the visitor deleted `date: [x]` and the nested tag `[a]`. Compare the complete expected mapping, including both collections and the owner edit. | ddb-core/src/crdt_resolver/tests/value_types.rs:397 | 4 | BOB |
| R8 | [1/3] | 🟡 | The aggregate e2e run had two failures that passed individually. Compare the failing test names and assertions in the `444498b` run with the two `integration_title_quotes` scenarios to establish whether this rework is implicated. | N/A | general | BOB |
| R9 | [1/3] | ⚪ | "A merge keeps the type of a value" holds only inside `merge_frontmatter`. The sync output is re-serialized, so null becomes '', 42 becomes 42.0, and 12345678901234567 becomes 1.2345678901234568e16 (digits lost). CHANGELOG.md:71 names the null and float cases but not the precision loss. | ddb-core/src/crdt_resolver/frontmatter.rs:82 | 2 | BLAKE |
| R10 | [1/3] | ⚪ | The quoting tests now live in their own module as requested. The parent test file still exceeds 800 lines because of pre-existing tests. Splitting those tests is outside this incremental rework. | ddb-core/src/parser/tests.rs:1313 | 6 | BOB |

## Verification-check queue

Nothing queued. Bob's one VERIFY item (R8) names no exact command; the log check above answers it.

## Alice

One issue line: one 🟡 (in row R1).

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
R13: pass
```

## Blake

Four issue lines: two 🟡, two ⚪. Blake also fuzzed 687,878 title, tag and type strings with no read-back failure.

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

Five in FIX, one in VERIFY, one in KNOWN: one 🟠, four 🟡, two ⚪.

```text
R1: fail
R2: pass
R3: pass
R4: pass
R6: pass
R7: pass
R8: pass
R9: fail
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

Verdict: 10 findings
Tests: 2368 passed, 0 failed, 0 skipped (cargo test-ci at 444498b in the rework session; HEAD has the same code)
