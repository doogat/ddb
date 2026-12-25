---
prd: docs/dev/project-management/prds/wip/00186-offline-sdl-export-and-capability-handshake-v1.md
review: 2
date: 2026-12-25
head_sha: 41b7c73ba9992872f86c7003128275fe546b488f
codex_thread_id: 01a2aac4-4e84-7330-9368-cdb80ba16b5d
reviewers: alice,blake,bob
agents:
  alice: available
  blake: available
  bob: available
  carl: unavailable
dispatch_rows:
  bob: 6401c143
  carl: 0da8b88d
---

# Review: 00186-offline-sdl-export-and-capability-handshake-v1

Diff range: `d31790a758e1a08a2944f951d086b07ecd9b4231..41b7c73ba9992872f86c7003128275fe546b488f`

codex_rung_guard: not fired

pack: ok

## Review Summary

Reviewed: 13 completed tasks (8 of them cycle 1 rework)
PRDs checked: 00186-offline-sdl-export-and-capability-handshake-v1

### Agent Status

- Alice: ✅ Available (consensus lens, legacy engine)
- Blake: ✅ Available (blind lens, PRD-only)
- Bob: ✅ Available (doubt lens, codex, resumed from the cycle 1 thread; D1-D5 emitted)
- Carl: ⚠️ Unavailable: gemini-run backend=copilot model=gemini-3.8-flash exited 1, "Model gemini-3.8-flash is not available". The one retry failed the same way. Exit 1 is not exit 4, so Carl is not latched for the batch.
- Eve: ⏸️ Disabled: resolved doubt reviewer is `codex` and the guard did not fire.

### Method notes

- Incremental review of the cycle 1 rework. The staged diff was path-scoped, through the `review-paths` marker, to the 18 code, test, docs and walkthrough files the rework changed. Autopilot store files were left out.
- No reviewer raised a CRITICAL. No reviewer reported a cycle 1 CRITICAL as still open.
- The two mechanical test checks read Python only, so they checked 0 of this PRD's Rust tests. No fail-first replay ran.
- The `Tests:` record is from `edb56dc`. `git diff --exit-code edb56dc 41b7c73` over the Cargo files, the three crates and `tests` exits 0, so it covers the reviewed code.
- Blake ran the `schema_sdl` and `health_capabilities` e2e modules in this cycle (11 passed). The full e2e suite was not run again in this cycle.
- Same-defect groups, read by hand: R3+R7; R8+R9+R17. The Consensus cells are the script's own and are not edited.

## Consolidated Findings

| Ref | Consensus | Severity | Issue | File | Task | Found By |
|-----|-----------|----------|-------|------|------|----------|
| R1 | [1/3] | 🟠 | `ddb schema sdl` writes to any git repo, not only a ddb repo. Reproduced on a plain `git init` repo: it committed "migrate: add .ddb-version (v0 → v1)", left `.ddb/` untracked, and exited 0 with base SDL. With the default `--repo .`, running it in a downstream app checkout commits into that repo, and `--out` overwrites the checked-in schema with base SDL. `render_sdl` needs a read-only "is this a ddb repo" check before `DoogatService::open` (the commit itself is at ddb-core/src/git_ops/repo_core.rs:121); the e2e test covers only a non-git directory (tests/e2e/schema_sdl.rs:208) | ddb-server/src/schema/mod.rs:163 | 2 | BLAKE |
| R2 | [1/3] | 🟠 | The new fallback can break an existing schema with singleton typedefs `capabilities_singleton` followed by `capabilities`. The first takes the second's only fallback. Add regression cases for both orders and document the resulting build failure or additional rename in the migration guidance. | ddb-server/src/schema/per_type_queries.rs:163 | 7 | BOB |
| R3 | [1/3] | 🟡 | `capabilities_object_keys_equal_flags_and_omit_unsupported_names` cannot fail while the exact-object test at ddb-server/src/capabilities.rs:60 and the flag pin both pass. It brings back the near-miss repetition that prior finding R2 asked to remove. Delete it and move its "absent, never false" comment to the exact-object test. | ddb-server/src/capabilities.rs:75 | 9 | ALICE |
| R4 | [1/3] | 🟡 | `capabilities_query_is_unaffected_by_a_capabilities_typedef` builds a `capabilities` typedef and checks the handshake result. `capabilities_typedef_does_not_replace_the_handshake_type` (ddb-server/src/schema/tests/type_name_collisions.rs:127) and `rows_of_a_capabilities_typedef_resolve_beside_the_handshake` (ddb-server/src/schema/tests/type_name_collisions.rs:162) already assert the same. Delete this copy and its hand-built `TableSchema`. | ddb-server/tests/graphql_capabilities.rs:153 | 10 | ALICE |
| R5 | [1/3] | 🟡 | The live conformance comparison discards every field argument and type kind. A missing `where` argument or changed argument type passes unnoticed. Compare argument names, types and declaration kinds on both sides. | tests/e2e/schema_sdl.rs:245 | 10 | BOB |
| R6 | [1/3] | 🟡 | The collision tests implement a second SDL parser using description splitting, parentheses counting and line splitting. Reuse `async_graphql::parser::parse_schema`, already used by the freshness tests, while preserving duplicate-field checks. | ddb-server/src/schema/tests/field_name_collisions.rs:30 | 7 | BOB |
| R7 | [1/3] | 🟡 | The new capability-object tests repeat the exact flag roster and restore the redundant near-miss checks removed under R2. Compare the object against `EXPECTED_FLAGS` and assert every value is true. | ddb-server/src/capabilities.rs:60 | 10 | BOB |
| R8 | [1/3] | 🟡 | The healthy and degraded readiness tests independently copy all six capability names. Use `capabilities_object()` for both response comparisons and retain the independent registry pin in its own module. | ddb-server/src/lib.rs:302 | 13 | BOB |
| R9 | [1/3] | 🟡 | The e2e expected health object duplicates the existing `EXPECTED_FLAGS` roster. Build the expected object from that independent fixture so each new flag requires one fixture change. | tests/e2e/health_capabilities.rs:38 | 9 | BOB |
| R10 | [1/3] | 🟡 | The unchanged-field regression test filters out baseline members before comparison, hiding removed fixed fields. Compare the complete result with the baseline plus the two expected additions. | ddb-server/src/schema/tests/field_name_collisions.rs:295 | 7 | BOB |
| R11 | [1/3] | 🟡 | The handshake assertion accepts any scalar or unrelated object that is neither a connection nor a list. Assert `ServerCapabilities!` for these fixtures, which contain no competing handshake type. | ddb-server/src/schema/tests/field_name_collisions.rs:76 | 7 | BOB |
| R12 | [1/3] | 🟡 | The new freshness suite duplicates repository setup, HEAD reading, worktree snapshots and identifier extraction from `render_sdl_offline.rs`. Share these fixtures through a common server-test module. | ddb-server/tests/render_sdl_freshness.rs:131 | 6 | BOB |
| R13 | [1/3] | 🟡 | The rebuild-failure assertion accepts either the operating-system error or the lock filename. Require the actual failure cause so a message containing only the filename cannot satisfy the regression. | ddb-server/tests/render_sdl_freshness.rs:405 | 6 | BOB |
| R14 | [1/3] | 🟡 | The new collision tests never check the required warning count or diagnostic content. Capture tracing events and assert one warning per fallback, duplicate or reserved typedef, including the affected names. | ddb-server/src/schema/mod.rs:127 | 8 | BOB |
| R15 | [1/3] | 🟡 | The walkthrough expands the temporary path while constructing the EXIT trap, causing the shell to interpret that path again during cleanup. Regenerate all three blocks with `trap 'rm -rf -- "$d"' EXIT`. | docs/dev/project-management/walkthroughs/00186-offline-schema-sdl.md:11 | 12 | BOB |
| R16 | [1/3] | 🟡 | The recorded fast-test gate identifies `edb56dc`, while the review ends at `41b7c73`. Check `git diff --exit-code edb56dc 41b7c73 -- Cargo.toml Cargo.lock .cargo ddb-core ddb-cli ddb-server tests` to establish whether the recorded results cover the reviewed code. | N/A | general | BOB |
| R17 | [1/3] | ⚪ | The six-flag health object is written out twice here (also at ddb-server/src/lib.rs:392) and again at tests/e2e/health_capabilities.rs:38, beside `EXPECTED_FLAGS` in that same file. Each later flag PRD must edit every copy. Compare with `capabilities_object()` in the lib tests, because capabilities.rs already pins the exact shape, and build the e2e object from `EXPECTED_FLAGS`. | ddb-server/src/lib.rs:305 | 9 | ALICE |
| R18 | [1/3] | ⚪ | Typedefs with any of nine reserved names are skipped from the schema, which the PRD does not ask for. Reproduced with `suggestion`: `schema sdl --out --log-level error` exited 0, printed nothing, and wrote SDL without its column. Unparseable typedefs are also dropped with only a log warning (ddb-core/src/service/utility.rs:66), so a codegen artifact can be incomplete without failing | ddb-server/src/schema/mod.rs:142 | 2 | BLAKE |

### Auto-dismissed (ledger)

- [BLAKE] ⚪ `/health` takes `version` from its own `env!("CARGO_PKG_VERSION")` instead of `capabilities::version()`, so the version has two sources although the PRD names the capabilities module as the only one. The values match today | File: ddb-server/src/lib.rs:250 — single-voice
- [BLAKE] ⚪ Every `render_sdl` failure (git, IO, index, schema build) is wrapped as `DoogatError::Validation`; a missing repo prints "error: validation: git: could not find repository" | File: ddb-cli/src/commands/schema.rs:21 — duplicate of R22, which carries it
- [BLAKE] ⚪ `--out` uses a plain `std::fs::write`, which truncates first; a failed or interrupted write leaves a partial copy of the schema file that downstreams check in. Write to a temp file and rename | File: ddb-cli/src/commands/schema.rs:23 — single-voice

## High findings, checked

- R1 is the cycle 1 deferral on `GitRepo::open` (`ddb-core/src/git_ops/repo_core.rs`), raised again by the blind lens. It stays deferred. New detail from this cycle: in a downstream checkout, `--out` also overwrites the checked-in schema with base SDL.
- R2 describes real behavior that the rework design accepted under Risks. `docs/src/technical/server.md:407` documents the build failure and line 409 the order rule. `ddb-server/src/schema/tests/field_name_collisions.rs:221` pins both orders with the typedefs `tags` and `tags_singleton`. The CHANGELOG entry does not name the `capabilities_singleton` case.

## Verification-check queue

Nothing queued. R16 names a `git diff` command, which is not a project verification command (not queued: command shape). It was run by hand in this cycle and exits 0.

## Alice

Three findings: two 🟡, one ⚪.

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

Five findings: one 🟠, four ⚪. Three of the ⚪ were auto-dismissed against the ledger. He reproduced R1 and R18 with the built binary in scratch repos.

```text
B1: pass
B2: pass
B3: pass
B4: pass
B5: pass
B6: fail
B7: pass
B8: pass
B9: pass
B10: pass
B11: pass
B12: fail
B13: pass
B14: fail
B15: pass
B16: pass
B17: pass
B18: pass
B19: pass
```

## Bob

Thirteen findings: 12 in FIX (one 🟠, eleven 🟡), one in VERIFY, none in KNOWN.

```text
R1: fail
R2: fail
R3: pass
R4: fail
R6: pass
R7: pass
R8: fail
R9: fail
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

Verdict: 18 findings
Tests: 2194 passed, 0 failed, 0 skipped (reused from last-verification.json at edb56dc)
