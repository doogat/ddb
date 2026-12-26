---
prd: docs/dev/project-management/prds/wip/00252-harden-unique-together-evolution-v1.md
review: 1
date: 2026-12-26
head_sha: 86fef91b239f712ed6747fac04699426a055d6ff
codex_thread_id: 01a2b2d5-7d38-7a60-9f25-4c05b378fda7
reviewers: alice,blake,bob
agents:
  alice: available
  blake: available
  bob: available
  carl: unavailable
dispatch_rows:
  bob: 999f8d88
  carl: afbb801e
---

# Review: 00252-harden-unique-together-evolution-v1

Diff range: `8b632d488ecf7447bbca49c4cffecd2741f4186b..86fef91b239f712ed6747fac04699426a055d6ff`

codex_rung_guard: not fired

pack: ok

## Review Summary

Reviewed: 6 completed tasks (full review)
PRDs checked: 00252-harden-unique-together-evolution-v1

No finding is critical or high.

### Agent Status

- Alice: ✅ Available (consensus lens, legacy engine)
- Blake: ✅ Available (blind lens, PRD-only)
- Bob: ✅ Available (doubt lens, codex; D1-D5 emitted)
- Carl: ⚠️ Unavailable: gemini-run backend=copilot model=gemini-3.8-flash exited 1, "Model gemini-3.8-flash is not available". The one retry failed the same way. Exit 1 is not exit 4, so Carl is not latched for the batch.
- Eve: ⏸️ Disabled: resolved doubt reviewer is `codex` and the guard did not fire.

### Method notes

- The staged diff was path-scoped, through the `review-paths` marker, to the PRD's code, test and docs paths.
- The mechanical test checks read Python only, so they checked none of the Rust tests. No fail-first replay ran.
- **The test suite did not run in this cycle.** The staging gate command was `cargo fmt --all -- --check` (clean at HEAD). The counts on the Tests line come from the build session's `cargo test-ci` run at b1cd1d6 (log docs/dev/tmp/gate-b1cd1d6.log). HEAD differs from it only in autopilot store files and `meta/assumptions.md`.
- The build session's `cargo test -p ddb-e2e` run at 5bb55b7 gave 689 passed, 0 failed, 2 ignored. Only docs changed after it.
- R14 is refuted: both timings are at docs/dev/project-management/meta/assumptions.md:18.

## Consolidated Findings

| Ref | Consensus | Severity | Issue | File | Task | Found By |
|-----|-----------|----------|-------|------|------|----------|
| R1 | [2/3] | 🟡 | The new failure atomicity in `update_typedef` (index before buffering) has no test, although the design asks for one if the failure can be provoked. It can: create a TEMP TRIGGER on `doogats` through `svc.index.sql_conn()` that raises on the typedef write, run `ADD UNIQUE` in a transaction, drop the trigger, COMMIT, and assert the typedef is unchanged | ddb-core/src/sql_engine/ddl/alter.rs:392 | 3 | ALICE, BOB |
| R2 | [1/3] | 🟡 | Docs say a failed check at COMMIT "leaves the transaction open". That holds only for `execute_sql("COMMIT")` / `execute_batch`. `commit_transaction` (service, FFI, schema apply) drops the buffer and rolls back (ddb-core/src/service/sql.rs:113-121), so an FFI caller cannot fix the data and retry. State both behaviours | docs/src/technical/sql-engine.md:80 | 6 | ALICE |
| R3 | [1/3] | 🟡 | The freshness contract is stale after this diff. It still says a caller of `begin_transaction` must refresh first ("owns the freshness contract"), but `begin_transaction` now calls `ensure_fresh` itself (ddb-core/src/service/sql.rs:97). Say that, and keep "no refresh inside an open transaction" | docs/src/technical/sql-engine.md:388 | 2 | ALICE |
| R4 | [1/3] | 🟡 | `probe_column_type` hardcodes its own core-column list beside `is_core_column`, which the same function already calls. Replace lines 16-21 with `if col != "type" && is_core_column(col)`. Columns arrive lowercased from `parse_quoted_column_list`, so behaviour is the same | ddb-core/src/sql_engine/ddl/unique_ops.rs:16 | 2 | ALICE |
| R5 | [1/3] | 🟡 | The PRD success metric says a rejected add carries `UNIQUE_VIOLATION` inside `SCHEMA_APPLY_PARTIAL` on the apply path, but the inner code is dropped. The wrapper formats only the inner Display, which for `Structured` is the message alone, and the context holds only `applied_ops` and `failed_op`, so no caller can branch on it. GraphQL redacts the whole error to `internal error`, so the duplicate message is lost there too. The apply-path test asserts only the message text. The PRD test strategy and the design ask only for the duplicate message, so the two parts of the spec pull apart here. | ddb-core/src/service/schema_apply.rs:117 | general | BLAKE |
| R6 | [1/3] | 🟡 | A transaction can still publish a violated constraint through a reused column name when the constraint predates the transaction. With a committed `UNIQUE (a)`, run `BEGIN; RENAME COLUMN a TO z; RENAME COLUMN b TO a; COMMIT`. The column guard and the commit check look only at `unique_adds`, and the rename does not rewrite `unique_together`, so the rebuild indexes the old `b` data and `INSERT OR REPLACE` silently drops rows with duplicate values from the index. Found by reading the code, not run. The design calls the missing rewrite pre-existing and out of scope, but it is not among the three deferred records that the PRD exit criteria list. | ddb-core/src/sql_engine/ddl/rename.rs:250 | general | BLAKE |
| R7 | [1/3] | 🟡 | F2 The apply rejection test checks only the message. Returning a bare `UNIQUE_VIOLATION` instead of `SCHEMA_APPLY_PARTIAL` would pass. | ddb-core/src/service/unique_evolution_tests.rs:175 | 1 | BOB |
| R8 | [1/3] | 🟡 | F3 The reversed NULL tuple test exercises an existing constraint's no-op path. It never checks NULL in the first position. | ddb-core/src/service/unique_evolution_tests.rs:358 | 2 | BOB |
| R9 | [1/3] | 🟡 | F4 The dropped-and-readded constraint test discards the UPDATE result, accepting unrelated statement errors without checking their cause. | ddb-core/src/service/unique_evolution_tests/transaction.rs:393 | 3 | BOB |
| R10 | [1/3] | 🟡 | F5 The changelog promises `UNIQUE_VIOLATION` for schema apply callers, which receive `SCHEMA_APPLY_PARTIAL` instead. | CHANGELOG.md:70 | 6 | BOB |
| R11 | [1/3] | 🟡 | F6 `fresh_service` duplicates the existing `service/tests.rs` setup helper exactly. | ddb-core/src/service/unique_evolution_tests.rs:40 | 1 | BOB |
| R12 | [1/3] | 🟡 | F7 Separate assertions repeatedly execute the same three-driver workflows, creating redundant repositories and server runs. | tests/e2e/conformance/cross_driver_schema_apply.rs:54 | 5 | BOB |
| R13 | [1/3] | 🟡 | F8 The document scan enumerates indexed paths only. A buffered INSERT whose indexing fails could escape the commit check if its pending write survives. | ddb-core/src/sql_engine/ddl/unique_ops.rs:98 | 3 | BOB |
| R14 | [1/3] | 🟡 | F9 The supplied completion evidence omits the required timings for ordinary and chained-rename checks over 1,000 documents. | N/A | 2 | BOB |
| R15 | [1/3] | ⚪ | The documented apply-path case (a plan that adds a constraint and drops one of its columns fails at the drop, as `SCHEMA_APPLY_PARTIAL`) has no test. The guard is tested only through raw SQL | docs/src/technical/schema-apply.md:156 | 3 | ALICE |
| R16 | [1/3] | ⚪ | Test comments still describe the removed live-table check (a "duplicate-check SELECT" that must see, or is skipped for, a column the live table lacks), also at lines 1215-1217 and 1255-1257 | ddb-core/src/service/schema_apply.rs:1080 | 2 | ALICE |
| R17 | [1/3] | ⚪ | Raw `ADD UNIQUE` and `DROP UNIQUE` work only as a lone statement. In a multi-statement batch the custom-DDL regex does not match, sqlparser parses the statement as `AddConstraint`, and `handle_alter_table` returns `unsupported ALTER TABLE operation`. CLI `ddb query` and the shared server can open a transaction only inside one batch, so the new "Inside a transaction" rules cannot be reached there, and the docs do not say so. Found by reading the code, not run. | docs/src/technical/sql-engine.md:78 | general | BLAKE |
| R18 | [1/3] | ⚪ | Check-then-act: the duplicate check and the git commit are not under one repo write lock, and no refresh runs inside a transaction. A second process that commits a duplicate in that window leaves git violating the constraint, and the rebuild drops a row. The design accepts this as pre-existing, and the docs say the check runs outside the lock but name only sync and hand edits as sources of duplicates. | ddb-core/src/sql_engine/ddl/unique_ops.rs:161 | general | BLAKE |
| R19 | [1/3] | ⚪ | F10 The REST workflow comment gives `/schema/apply`, while the PRD identifies the public endpoint as `/rest/schema/apply`. | tests/e2e/conformance/workflows.rs:367 | 5 | BOB |

## Verification-check queue

Nothing queued. Bob's two VERIFY items (R13, R14) name no runnable command: "not queued: command shape".

## Alice

Six issue lines: four 🟡, two ⚪.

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
R13: pass
```

## Blake

Four issue lines: two 🟡, two ⚪.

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

Eight in FIX, two in VERIFY, none in KNOWN: nine 🟡, one ⚪.

```text
R1: fail
R2: fail
R3: pass
R4: pass
R6: pass
R7: pass
R8: pass
R9: pass
R10: fail
R11: pass
R12: pass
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

Verdict: 19 findings
Tests: 2348 passed, 0 failed, 0 skipped (cargo test-ci at b1cd1d6 in the build session; HEAD has the same code)
