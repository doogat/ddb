---
prd: docs/dev/project-management/prds/wip/00186-offline-sdl-export-and-capability-handshake-v1.md
review: 1
date: 2026-12-25
head_sha: d31790a758e1a08a2944f951d086b07ecd9b4231
codex_thread_id: 01a2aac4-4e84-7330-9368-cdb80ba16b5d
reviewers: alice,blake,bob
agents:
  alice: available
  blake: available
  bob: available
  carl: unavailable
dispatch_rows:
  bob: 15027365
  carl: 2778e953
---

# Review: 00186-offline-sdl-export-and-capability-handshake-v1

Diff range: `76b1aae4249e64f1a89ebeb875509e0ca50d5d39..d31790a758e1a08a2944f951d086b07ecd9b4231`

codex_rung_guard: not fired

pack: ok

## Review Summary

Reviewed: 5 completed tasks
PRDs checked: 00186-offline-sdl-export-and-capability-handshake-v1

### Agent Status

- Alice: ✅ Available (consensus lens, legacy engine)
- Blake: ✅ Available (blind lens, PRD-only)
- Bob: ✅ Available (doubt lens, codex; D1-D5 emitted)
- Carl: ⚠️ Unavailable: gemini-run backend=copilot model=gemini-3.8-flash exited 1, "Model gemini-3.8-flash is not available". The one retry failed the same way. Exit 1 is not exit 4, so Carl is not latched for the batch.
- Eve: ⏸️ Disabled: resolved doubt reviewer is `codex` and the guard did not fire.

### Method notes

- The work range holds unrelated commits from other PRDs (260 files). The staged diff was path-scoped, through the `review-paths` marker, to the 16 files this PRD created or changed. Unrelated hunks in those shared files stayed in the diff. The other files in the range were NOT reviewed in this cycle.
- The two mechanical test checks read Python only, so they checked 0 of this PRD's Rust tests. No fail-first replay ran.
- `Tests:` counts come from `cargo test-ci` through a wrapper that sums cargo's result lines. Also run at this HEAD: `render_sdl_offline` and `graphql_capabilities` (11 passed), the e2e `schema_sdl` and `health_capabilities` modules (9 passed), and clippy 1.89.0 on all targets with warnings denied (clean).
- Consolidation ran through `consolidate_findings.py`, with no ledger (cycle 1). It left paraphrases of one defect in separate rows. Same-defect groups, read by hand: R2+R25; R3+R4+R11; R7+R12+R19; R8+R17; R10+R13; R14+R26; R16+R29; R22+R33; R30+R35; R32+R38. The Consensus cells are the script's own and are not edited. In R17, a shell pipe character was reworded so that the table parses.

## Consolidated Findings

| Ref | Consensus | Severity | Issue | File | Task | Found By |
|-----|-----------|----------|-------|------|------|----------|
| R1 | [2/3] | 🔴 | `render_sdl` reads typedefs from the SQLite index without refreshing it (`list_type_schemas` never calls `ensure_fresh`), so on a fresh clone or CI checkout (no `.ddb/`) it exits 0 with base SDL and no typed schema, and after a `git pull` it prints stale SDL; the server rebuilds first. Call `svc.rebuild_if_stale()` before `list_type_schemas()` as other CLI reads do, and add a regression test that deletes `.ddb/` before rendering (verified by reading, not run) | ddb-server/src/schema/mod.rs:106 | 2 | ALICE, BLAKE |
| R2 | [2/3] | 🟡 | Redundant or unfailable tests: near-miss, first-three and registry-agreement repeat the exact-set pin; the "fresh vec" test is guaranteed by the owned return type; the `ptr::eq` test is trivially true and calls `remove_var` in a multithreaded test binary. Keep the flag pin, the `capabilities()` equality test and one version test | ddb-server/src/capabilities.rs:58 | 1 | ALICE, BOB |
| R3 | [1/3] | 🔴 | The new `Query.capabilities` field is not reserved against typedef names: a typedef named `capability` (plural field) or a singleton typedef named `capabilities` makes `build_schema` panic with "Field `capabilities` already exists" (both reproduced, exit 101), so by the same code path an existing repo with such a type crashes `ddb serve` at startup after upgrade and kills the schema reload task | ddb-server/src/schema/per_type_queries.rs:19 | 3 | BLAKE |
| R4 | [1/3] | 🔴 | A non-singleton typedef named `capabilities` silently replaces the new `Capabilities { version flags }` object with the user's typed object (reproduced: the SDL shows `type Capabilities { id title ... }` behind `capabilities: Capabilities!`), which destroys the handshake with no error or warning | ddb-server/src/schema/queries.rs:47 | 3 | BLAKE |
| R5 | [1/3] | 🔴 | `/health.capabilities` is a JSON array of strings, but the spec requires an object `{ "<flag>": true, ... }` whose keys match the GraphQL `flags`; a consumer reading `capabilities.offline_sdl` gets undefined, and the unit test, e2e test (which rejects an object), docs and CHANGELOG all pin the wrong shape | ddb-server/src/lib.rs:253 | 3 | BLAKE |
| R6 | [1/3] | 🟠 | The read-only export writes to git history: run in a non-ddb git repo with one commit (`--repo` defaults to "."), `ddb schema sdl` exits 0 with base SDL, commits "migrate: add .ddb-version (v0 → v1)" and leaves an untracked `.ddb/` (reproduced; with no initial commit it errors but still stages `.ddb-version`) | ddb-core/src/git_ops/repo_core.rs:107 | 2 | BLAKE |
| R7 | [1/3] | 🟠 | The conformance tests never compare against the served schema: the "live" side calls `build_schema` over the same un-refreshed `DoogatService::open().list_type_schemas()` on a warm index (or compares `build_schema` with itself), never `run()`/actor type loading or introspection, so the fresh-clone divergence passes green | ddb-server/tests/render_sdl_offline.rs:92 | 4 | BLAKE |
| R8 | [1/3] | 🟠 | Stdout adds a newline through `outln!` while `--out` writes raw SDL. Write identical bytes to both destinations and replace the trimmed comparison with byte equality and an empty-stdout assertion. | ddb-cli/src/commands/schema.rs:24 | 2 | BOB |
| R9 | [1/3] | 🟠 | The walkthrough recursively deletes a fixed shared directory without establishing ownership. Use a unique `mktemp` directory and clean up only that directory. | docs/dev/project-management/walkthroughs/00186-offline-schema-sdl.md:9 | 5 | BOB |
| R10 | [1/3] | 🟠 | No test exercises degraded readiness. Force index failure and assert HTTP 503, degraded status, unchanged version and the complete capability array. | tests/e2e/health_capabilities.rs:37 | 5 | BOB |
| R11 | [1/3] | 🟠 | The new `Capabilities` object enters `dynamic_types` while `known_types` starts empty. Build schemas with ordinary and singleton typedefs named `capabilities`, then execute the handshake and typed queries to check for duplicate registration, shadowing or lost fields. | ddb-server/src/schema/queries.rs:46 | 3 | BOB |
| R12 | [1/3] | 🟡 | The conformance test's "live" side copies the offline loading (`DoogatService::open` + `list_type_schemas`, reloader `None`) instead of the server path (actor startup rebuild, then `get_type_schemas`, then `build_schema`). Every fixture is applied through the service, so the index is always fresh and the offline/served drift cannot be caught | ddb-server/tests/render_sdl_offline.rs:92 | 4 | ALICE |
| R13 | [1/3] | 🟡 | The PRD critical scenario "`/health` still reports `capabilities` when the index is degraded" has no test; the unit and e2e tests only cover the healthy 200 path | ddb-server/src/lib.rs:275 | 5 | ALICE |
| R14 | [1/3] | 🟡 | `capabilities_resolver_derives_from_capabilities_module` greps `src/schema/*.rs` for call text and banned literals. It binds to source text, not behavior: a comment satisfies it, and a refactor or an unrelated matching literal breaks it. Delete it and `schema_sources`, since the query test already compares output with `capabilities()` and `version()` | ddb-server/tests/graphql_capabilities.rs:172 | 3 | ALICE |
| R15 | [1/3] | 🟡 | `offline_sdl_equals_served_sdl_for_same_typedefs` and `empty_typedef_set_builds_base_sdl` call only `build_schema`, never `render_sdl`, so they pass against the pre-change code. `render_sdl_offline.rs` covers both cases through the real helper; delete these two | ddb-server/src/schema/tests.rs:102 | 4 | ALICE |
| R16 | [1/3] | 🟡 | The new `Sdl` arm takes `schema()` from 41 to 53 lines and hides an early `return` inside the `let (file, dry_run, allow_destructive) = match`. Move the arm body to `print_sdl(repo, out)` and write `SchemaAction::Sdl { out } => return print_sdl(repo, out),`. The new test `render_sdl_matches_live_server_schema_for_all_typedefs` is also over 50 lines (about 70, at ddb-server/tests/render_sdl_offline.rs:183) | ddb-cli/src/commands/schema.rs:16 | 2 | ALICE |
| R17 | [1/3] | 🟡 | `--out` content is not identical to stdout: stdout appends a newline through `outln!` and the file does not (19973 vs 19972 bytes), so a `ddb schema sdl` piped into `diff - schema.graphql` drift check always fails; the e2e test hides this with `trim_end_matches` | ddb-cli/src/commands/schema.rs:23 | 2 | BLAKE |
| R18 | [1/3] | 🟡 | A typedef that fails to read, parse or convert is skipped with only a log warning, so the export exits 0 with a partial schema and `--out` overwrites the committed artifact with types missing | ddb-core/src/service/utility.rs:56 | 2 | BLAKE |
| R19 | [1/3] | 🟡 | The integration test's `live_sdl` reproduces the offline construction with `None`. The colocated comparison bypasses `render_sdl` and already works against the previous builder. Compare actual offline rendering with live startup construction for populated and empty repositories. | ddb-server/tests/render_sdl_offline.rs:92 | 4 | BOB |
| R20 | [1/3] | 🟡 | The GraphQL parent returns an empty object and children independently read static values, contrary to the explicit resolver contract. Populate the owned parent object and resolve both children from it. | ddb-server/src/schema/queries.rs:494 | 3 | BOB |
| R21 | [1/3] | 🟡 | Flag serialization allocates owned strings twice. Consume the returned vector with `into_iter().map(GqlValue::from)`. | ddb-server/src/schema/queries.rs:477 | 3 | BOB |
| R22 | [1/3] | 🟡 | Repository, index and actor initialization failures all become validation errors. Preserve their original error categories through rendering and restrict validation errors to invalid schema input. | ddb-cli/src/commands/schema.rs:21 | 2 | BOB |
| R23 | [1/3] | 🟡 | Both CLI failure scenarios accept an unknown subcommand error from the previous binary. Assert the specific output-write and repository diagnostics so unrelated failures cannot satisfy them. | tests/e2e/schema_sdl.rs:168 | 5 | BOB |
| R24 | [1/3] | 🟡 | The CLI happy path accepts type names and columns anywhere in SDL. Assert the actual typed object declarations and plural Query fields required by the scenario. | tests/e2e/schema_sdl.rs:61 | 5 | BOB |
| R25 | [1/3] | 🟡 | The version test mutates process-wide environment state during parallel tests and never restores it. Use an isolated child process for the missing-environment check and remove the pointer-identity assertion. | ddb-server/src/capabilities.rs:103 | 1 | BOB |
| R26 | [1/3] | 🟡 | The resolver test recursively searches unrelated Rust files, including comments and tests. It can accept an unused registry call and reject unrelated literals. Remove the source scan and retain the runtime registry agreement tests. | ddb-server/tests/graphql_capabilities.rs:152 | 3 | BOB |
| R27 | [1/3] | 🟡 | The timeout wraps a renderer with no await points, so blocking work can exceed the deadline without interruption. Enforce the deadline on the CLI child process. | ddb-server/tests/render_sdl_offline.rs:82 | 2 | BOB |
| R28 | [1/3] | 🟡 | Socket enumeration silently discards directory and metadata errors, allowing an incomplete count to pass. Propagate unexpected errors and prove the counter detects a controlled open socket. | ddb-server/tests/render_sdl_offline.rs:174 | 2 | BOB |
| R29 | [1/3] | 🟡 | The populated-repository conformance test exceeds the function-size limit and combines repository integrity, field mapping and parity checks. Extract focused assertion helpers for repository integrity and fixture coverage. | ddb-server/tests/render_sdl_offline.rs:184 | 4 | BOB |
| R30 | [1/3] | 🟡 | The walkthrough hardcodes one developer's executable path and records the entire schema, exceeding the file-size limit and coupling verification to unrelated schema changes. Regenerate through Showboat using the workspace binary from PATH, a byte comparison and focused output extracts. | docs/dev/project-management/walkthroughs/00186-offline-schema-sdl.md:58 | 5 | BOB |
| R31 | [1/3] | 🟡 | The scenario modules omit the mandated `smoke_` and `integration_` prefixes. Rename the files and registrations so the documented filtered test commands select them. | tests/e2e/main.rs:23 | 5 | BOB |
| R32 | [1/3] | 🟡 | The capability documentation omits the distinction between compiled availability and runtime configuration, and leaves the relation-negation probe implicit. Document the flag semantics and the three downstream probe mappings. | docs/src/technical/server.md:288 | 5 | BOB |
| R33 | [1/3] | ⚪ | Every `render_sdl` failure is wrapped in `DoogatError::Validation`, so a git, index or schema-build error is reported as `validation: ...`; keep the typed `DoogatError` or use a variant that does not blame user input | ddb-cli/src/commands/schema.rs:21 | 2 | ALICE |
| R34 | [1/3] | ⚪ | `--out` has no doc comment, so `ddb schema sdl --help` does not describe it; the contract specified "Write SDL to this file instead of stdout." | ddb-cli/src/main.rs:508 | 2 | ALICE |
| R35 | [1/3] | ⚪ | The new walkthrough is 1069 lines, over the 800-line limit, mostly because one block `cat`s the whole SDL; excerpt it as the previous block does, regenerating through showboat | docs/dev/project-management/walkthroughs/00186-offline-schema-sdl.md:58 | 5 | ALICE |
| R36 | [1/3] | ⚪ | `--out` uses a plain truncating `std::fs::write`, so a failed or interrupted write leaves a truncated committed artifact (no temp file plus rename) | ddb-cli/src/commands/schema.rs:23 | 2 | BLAKE |
| R37 | [1/3] | ⚪ | `health_ready` reads `env!("CARGO_PKG_VERSION")` directly instead of `capabilities::version()`, which bypasses the single source the spec requires | ddb-server/src/lib.rs:250 | 3 | BLAKE |
| R38 | [1/3] | ⚪ | The capability-flag contract (a flag means "present in this binary", not a config toggle) and the meaning of each flag are not documented, although the PRD risk mitigation asks for it | docs/src/technical/server.md:296 | 5 | BLAKE |

## Verification-check queue

Nothing queued. Bob's one VERIFY item (R11) asks for new tests and names no runnable command. Blake reproduced the same defect (R3, R4).

## Alice

Ten findings: one 🔴, six 🟡, three ⚪.

```text
R1: fail
R2: fail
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

Eleven findings: four 🔴, two 🟠, two 🟡, three ⚪. He reproduced R1, R3, R4 and R6 with the built binary in scratch repos under /tmp.

```text
B1: fail
B2: fail
B3: fail
B4: pass
B5: pass
B6: pass
B7: pass
B8: pass
B9: pass
B10: pass
B11: pass
B12: fail
B13: pass
B14: fail
B15: fail
B16: fail
B17: pass
B18: pass
B19: pass
```

## Bob

Nineteen findings: 18 in FIX, one in VERIFY, none in KNOWN.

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

Verdict: 38 findings
Tests: 2163 passed, 0 failed, 0 skipped (suite run this cycle)
