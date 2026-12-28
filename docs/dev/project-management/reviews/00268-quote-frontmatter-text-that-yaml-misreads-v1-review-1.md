---
prd: docs/dev/project-management/prds/wip/00268-quote-frontmatter-text-that-yaml-misreads-v1.md
review: 1
date: 2026-12-28
head_sha: 55aa641e4d79bfa7607c1e092f1d92510d5c8b45
codex_thread_id: 01a2bccf-ce28-7593-92bd-a51e2883fe27
reviewers: alice,blake,bob
agents:
  alice: available
  blake: available
  bob: available
  carl: unavailable
dispatch_rows:
  bob: cfaee177
  carl: 9a3cada6
---

# Review: 00268-quote-frontmatter-text-that-yaml-misreads-v1

Diff range: `c9cad0d2c8497936a76c204de42f0fa1281b229f..55aa641e4d79bfa7607c1e092f1d92510d5c8b45`

codex_rung_guard: not fired

pack: ok

## Review Summary

Reviewed: 3 completed tasks (full review)
PRDs checked: 00268-quote-frontmatter-text-that-yaml-misreads-v1

Two findings are high. A merge still rewrites a number-like or bool-like title, type or tag that no side edited, and a list with one marked tag changes the other tags.

### Agent Status

- Alice: ✅ Available (consensus lens, legacy engine)
- Blake: ✅ Available (blind lens, PRD-only)
- Bob: ✅ Available (doubt lens, codex; D1-D5 emitted)
- Carl: ⚠️ Unavailable: gemini-run backend=copilot model=gemini-3.8-flash exited 1, "Model gemini-3.8-flash is not available". The one retry failed the same way. Exit 1 is not exit 4, so Carl is not latched for the batch.
- Eve: ⏸️ Disabled: resolved doubt reviewer is `codex` and the guard did not fire.

### Method notes

- The staged diff was path-scoped, through the `review-paths` marker, to the code, test and docs paths.
- The mechanical test checks read Python only, so they checked none of the Rust tests. No fail-first replay ran.
- **The test suite did not run in this cycle.** The staging gate command was `cargo fmt --all -- --check` (clean at HEAD). The counts on the Tests line come from the build session's `cargo test-ci` run at 7779d7f (log docs/dev/tmp/gate-7779d7f.log). HEAD differs from it only in autopilot store files, `meta/assumptions.md` and `meta/project-capsule.md`.
- **Consolidation was corrected by hand after the script.** The script left the same defect in two rows twice (text field spelling; types lost in reassembly), and it folded Alice's empty-list line into the spelling row. The table below merges the two pairs and gives the empty-list finding to both of its finders. No finding was dropped.

## Consolidated Findings

| Ref | Consensus | Severity | Issue | File | Task | Found By |
|-----|-----------|----------|-------|------|------|----------|
| R1 | [3/3] | 🟠 | A conflicted sync rewrites number-like or bool-like titles, types and tags that no side edited: `1.10` to `1.1`, `1e3` (in the PRD read-back list) to `1000.0`, `True` to `true`, `+5` to `5`, `0x1F` to `31`. `serialize` writes these unquoted, so `value_to_text` sees a Number or Bool and re-formats it, and `"1.10"` against `1.10` still counts as an edit. Reproduced; the pre-change code does the same, but the new docs and CHANGELOG say it is fixed. Fix: take the text fields (`id`, `title`, `date`, `type`, items of `tags`) from a typed String parse, which keeps the source text, and add `1.10`, `1e3` and `True` merge cases for unrelated edits and for quoting-only changes | ddb-core/src/crdt_resolver/frontmatter.rs:328 | 2 | ALICE, BLAKE, BOB |
| R2 | [2/3] | 🟠 | A marked tag makes the writer reinterpret every other tag as typed YAML. `tags: ["null", "TRUE", "true"]` becomes a list containing two identical booleans, and a quoted tag `"1.10"` becomes 1.1. Construct unmarked tag items as `Value::String` and test that all three original strings survive | ddb-core/src/crdt_resolver/frontmatter.rs:357 | 2 | BLAKE, BOB |
| R3 | [2/3] | 🟡 | An empty list loses its type in a merge: `aliases: []` comes out of `merge_frontmatter` as `aliases:` (null) and out of `resolve_conflicts` as `aliases: ''`. This breaks the PRD must-have "A merge keeps the type of a value" (reproduced, also on the pre-change code). Fix: write `key: []` for an empty list, and test an unchanged empty list and removal of the final item | ddb-core/src/crdt_resolver/frontmatter.rs:362 | 2 | ALICE, BOB |
| R4 | [2/3] | 🟡 | The sync entry says a merge keeps null and number types and "a sync no longer changes it", but the sync path (`resolve_conflicts`, then `parse_frontmatter` and `serialize`) still writes `due: null` as `due: ''` and `count: 43` as `count: 43.0` (reproduced; the conversion at ddb-core/src/parser/yaml_bridge.rs:73 predates this diff). The new merge tests stop at `merge_frontmatter`, so they miss it. Narrow the CHANGELOG claim or fix the conversion and test through `resolve_conflicts` | CHANGELOG.md:71 | 3 | ALICE, BLAKE |
| R5 | [2/3] | ⚪ | The test file is 1420 lines, over the 800-line limit, and grew by 107; move the quoting tests to a submodule, as was done with `crdt_resolver/tests/value_types.rs` | ddb-core/src/parser/tests.rs:1314 | 1 | ALICE, BOB |
| R6 | [1/3] | 🟡 | The convergence test accepts either typed result for `43` against `"43"`. The old implementation collapses both to the same number and satisfies the assertion. Add a case where one side changes only the type and the other edits an unrelated field. Assert the exact resulting type. | ddb-core/src/crdt_resolver/tests/value_types.rs:87 | 2 | BOB |
| R7 | [1/3] | 🟡 | The saved-document test checks only keys. It passes when the stored values lose their types. Assert that the saved scalar representations distinguish null from `"null"` and a number from its text equivalent. | ddb-core/src/crdt_resolver/tests/value_types.rs:168 | 2 | BOB |
| R8 | [1/3] | 🟡 | `value_to_text` matches the same value twice to compute and consume `marked`. Use one match with a guarded string arm, a number/boolean arm and a marked fallback. Preserve error propagation. | ddb-core/src/crdt_resolver/frontmatter.rs:319 | 2 | BOB |
| R9 | [1/3] | 🟡 | The new marker path explicitly supports tagged YAML values but has no regression case. Add a tagged scalar and tagged mapping to the nested-value fixture and assert their tags and contents survive both merge directions. | ddb-core/src/crdt_resolver/tests/value_types.rs:102 | 2 | BOB |
| R10 | [1/3] | ⚪ | Two devices that change the same typedef column now get two columns with the same name, because a mapping item is an opaque set element; the edited column also moves after the untouched ones. Reproduced. The pre-change code was worse (columns became strings), but the result is still a broken schema, and no test edits one item on both sides | ddb-core/src/crdt_resolver/frontmatter.rs:274 | 2 | ALICE |
| R11 | [1/3] | ⚪ | `serialize` is over the 50-line limit and grew from 56 to 64 lines; move the `quote_non_empty` closure to a named function beside `yaml_quote` | ddb-core/src/parser/mod.rs:26 | 1 | ALICE |
| R12 | [1/3] | ⚪ | The unchanged-byte and null/number compatibility tests intentionally pass against the old implementation. The design explicitly requires preservation of these behaviors. | ddb-core/src/crdt_resolver/tests/value_types.rs:51 | general | BOB |

## Verification-check queue

Nothing queued. Bob's VERIFY bucket is empty.

## Alice

Six issue lines: one 🟠, two 🟡, three ⚪.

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

Two issue lines: one 🟠 (covers both high rows), one 🟡.

```text
B1: fail
B2: fail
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

Seven in FIX, none in VERIFY, two in KNOWN: two 🟠, five 🟡, two ⚪.

```text
R1: fail
R2: fail
R3: pass
R4: fail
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

Verdict: 12 findings
Tests: 2362 passed, 0 failed, 0 skipped (cargo test-ci at 7779d7f in the build session; HEAD has the same code)
