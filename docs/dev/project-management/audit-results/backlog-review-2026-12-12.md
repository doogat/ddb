# Backlog review - ddb - 2026-12-12

Verdict: GO (0 Blocking open after the apply pass). 20 PRDs stay in `backlog/`, all READY. 00249 moved to `hold/`.

Start condition (measured 2026-12-13 00:24 CET, HEAD `cac9407`): two hunks of 00192 are uncommitted work of another session (`Ddb CRLF fix follow-ups`). Start `/run-autopilot` after that session commits them, when `git status --short docs/dev/project-management/prds/backlog` prints nothing. That session committed 00252 with the review edits in `1f17f7a`.

Scope: `docs/dev/project-management/prds/backlog/` (21 PRDs at the start: 00175, 00187-00199, 00205, 00247-00251, and 00252 which another session added during the apply pass). Context: wip 00186, hold (51 files), previous review `backlog-review-2026-12-10.md`. Law read: `create-prd` SKILL and templates, `ground_prd.py`, autopilot 0.10.0 `cli/policy.py` (plan-expansion gate), `cli/lane.py`, `plan-tasks` steps 4-4.7. The review started 2026-12-12; the apply pass ended 2026-12-13 00:16 CET. All measurements below are from that time unless a line says otherwise.

## Gate honesty

- Lens D (grounding) ran as 20 parallel read-only agents (sonnet), one for each PRD present at the start. All 20 returned. I checked each claim that I turned into an edit with `rg` or a file read.
- 00252 and the task that the other session added to 00192 got no agent. I did lens D for them inline (handlers, routes, fixtures, CLI error output).
- No cargo command ran in this review. No claim here is proven by a build or a test. The other session held the cargo build lock at the end.
- Agent claims that I did not verify and did not apply are in "Non-blocking".
- Mechanical checks, last run 2026-12-13 00:14 CET:
  - `ground_prd.py`: 0 `missing`, 0 `unresolved`, 0 `unverified` in the 20 backlog PRDs. wip 00186: 8 `missing` (reported, not touched).
  - `check_links.py`: 5 hits in backlog, all forward references to files that the citing PRD creates (00192 thinness note, 00196 inventory note, 00198 findings note, 00199 walkthrough). Not findings.
  - Plan-expansion tree check (my copy of the `policy.py` rule): every PRD with a tree has at most 1 uncovered module (00193 has 1, the limit is 1). 00194, 00199, 00248, 00250, 00251 have no tree, so the gate skips them.
- Lenses A to C and E to H ran inline for all 21 PRDs. Lens A ran again on every touched PRD after the edits.

## Map

| # | PRD | template | lines | subsystems | depends on | verdict |
|---|-----|----------|-------|------------|------------|---------|
| 00175 | route read and delete through the contract | standard | 230 | app contract, service, all transports, conformance (builds the REST driver) | 00172 (done) | READY (was FIX) |
| 00187 | idempotent upsert, return existing | standard | 234 | create command, transports, capability registry | 00177 (done), 00175, 00186 registry (on master) | READY (was FIX) |
| 00188 | ephemeral serve test mode | standard | 198 | server `run()`, CLI serve, registry | 00186 registry | READY (was FIX) |
| 00189 | Rust typedef codegen | standard | 199 | CLI codegen, server naming helpers, registry | 00186 | READY (was FIX) |
| 00190 | close the read freshness hole | standard | 221 | read pool, PgWire, reload, rebuild | 00169, 00173 (done), 00186 registry | READY (was FIX) |
| 00191 | FFI git sync, mobile replica | standard | 229 | FFI, sync manager, git remote, registry | 00163, 00165, 00167, 00174 (done) | READY (was FIX) |
| 00192 | NoSQL HTTP full CRUD parity | standard | 205 | NoSQL adapter, mirror, conformance | 00175, 00187, 00190 | READY (was FIX) |
| 00193 | PgWire and FFI conformance legs | standard | 189 | conformance harness, docs labels | 00175, 00191, 00192 | READY (was FIX) |
| 00194 | FFI bindings CI | minimal | 77 | nightly workflow, build scripts | 00191 (surface) | READY (was FIX) |
| 00195 | guard batch read-modify-write | standard | 167 | migration, fix, zone, singleton sweeps | 00162 (done) | READY (was FIX) |
| 00196 | route SQL DML through the write pipeline | standard | 173 | SQL DML, service write helpers | 00175, 00176-00178 (done) | READY (was FIX) |
| 00197 | derive transport renders from core types | standard | 211 | GraphQL, CLI, FFI result rendering | 00172, 00176 (done), 00193 | READY (was FIX) |
| 00198 | verify zone default null write | standard | 155 | SQL builders, conformance | 00178 (done), 00175, 00192, 00193 | READY (was FIX) |
| 00199 | prune dead abstractions, hygiene | minimal | 116 | indexer, naming, consistency, docs | none | READY (was FIX) |
| 00205 | index eviction by indexed identity | standard | 213 | indexer, maintenance text | none (after 00199) | READY (was FIX) |
| 00247 | migrate chrono to jiff | standard | 180 | three crates, `deny.toml` | none | READY (was FIX) |
| 00248 | rebuild-lock holder reindexes incrementally | minimal | 77 | indexer rebuild | after 00190, 00205 | READY (rewritten) |
| 00249 | bound every remote fetch and push | minimal | - | git remote, CLI, FFI | 00191 | HOLD (moved) |
| 00250 | schema apply string default round trip | minimal | 73 | schema differ | none | READY (rewritten) |
| 00251 | schema apply title template | minimal | 101 | schema plan, differ, SQL engine | after 00250 | READY (rewritten) |
| 00252 | harden `unique_together` evolution | standard | 178 | unique DDL, conformance, docs | 00175 (premise), after 00250, 00251 | READY (was FIX) |

## Findings

All Blocking findings below are fixed in the PRD text.

### Blocking (fixed)

Set-wide:

- [00175, 00187-00199] B: the Validation text said that tests are green under `cargo test-ci`. `cargo test-ci` runs lib and bin targets only, so a test under `ddb-server/tests/` or `ddb-core/tests/` never runs -> fails as: wrong-TDD lock-in (a false green). Fix: such a test is run by name in its task.
- [00187-00192, 00197] D: the capability registry text cited line numbers and named three pinned-order tests. Each earlier PRD moves the lines, and only two literal pins exist (`ddb-server/src/capabilities.rs` unit test, `tests/e2e/health_capabilities.rs`) -> fails as: stall. Fix: append after the last flag present at execution; two pins named.

By PRD:

- [00175] B: the conformance acceptance had no comparison rule, and the drivers hardcode empty warnings -> rework thrash. Fix: one normalized outcome (id, title, type, body; broken-backlink source ids; warning codes). Also a stale cite (`rest.rs`), and a note that pooled server reads skip the stale check.
- [00187] B: the `existed` indicator could land in two carriers -> wrong-TDD lock-in. Fix: one core carrier, named by the design. Two stale cites.
- [00188] B: `run()` returns only at shutdown, so the port read-back had no mechanism; the SIGTERM assertion cannot run on Windows -> stall. Fix: the design names the hand-off; teardown assertions are Unix only; Windows ctrl-c ships untested and documented.
- [00189] B: the compile check implied a nested cargo build -> unattended hang (build lock). Fix: a checked-in generated module compiled with the e2e crate, plus a byte-for-byte reproduction test. D: the naming helpers are `pub(crate)` in private modules; the PRD named column kinds that the code does not have. Fixed.
- [00190] D: PgWire has no structured error path (hold 00180), so the structured timeout code cannot be asserted there -> stall. Fix: the PgWire contract is an error and no rows. The tree lacked `ddb-server/src/pgwire.rs`.
- [00191] C: the token parameter changes call sites in six files that the tree did not list -> stall (plan-expansion gate, more than 1 uncovered module). Fix: tree extended; "stay green unchanged" replaced by the real rule. B: two new error codes had no names -> wrong-TDD lock-in. Fix: `REMOTE_AUTH_REJECTED`, `REMOTE_SCHEME_UNSUPPORTED`.
- [00192] C: the strict mirror rule had no scope; fixed (NoSQL HTTP requests only). The task that the other session added (remove mirror records whose document is gone) is READY.
- [00193] D: the PRD named a "00192 gate" that does not exist; the label rule had no scope; the comparator has no allowance concept -> rework thrash. Fix: the gate is the e2e job in `.github/workflows/test.yml`; scope stated; the allowance is new work in this PRD.
- [00194] B: acceptance needed a GitHub runner -> unattended hang. Fix: headless acceptance (YAML parse, `rg` for each job name, local bindgen commands). CI prerequisites listed (cargo-ndk, kotlinc, bash 4, Kotlin 2.3.10).
- [00195] B: "one unit" of a migration run was undefined; the guarded variants are trait methods with a second implementor in `ddb-core/tests/property_tests.rs` -> wrong-TDD lock-in. Fixed. Stale cite.
- [00196] D: the premise was wrong. The service has no single write plan today, so the work is a consolidation, not an extraction -> rework thrash. Fix: premise, acceptance and baselines rewritten; the mirror decision recorded.
- [00197] D: four stale cites; GraphQL already declares all eight `SyncReport` fields; PgWire reads no type that changes -> wrong-TDD lock-in. Fixed. Tree gained `ddb-core/src/ffi/tests.rs`.
- [00198] B: acceptance could pass with zero tests run -> false green. Fix: at least one test runs, after `cargo build -p ddb-cli`. Tree gained the builder file.
- [00199] B: `design: skip` with an undesigned mechanism for `updated_at` -> wrong-TDD lock-in. Fix: `design: run` plus mechanism facts. D: wrong test path, stale cite, two missed doc references.
- [00205] D: stale cite; invariant cited by line. Fixed (cited by heading).
- [00247] B: acceptance needed the CI result and `cargo deny`, which is not installed here -> unattended hang. Fix: headless checks (`deny.toml` entry gone; `cargo tree -i chrono`); the CI result is pending Tier 2 evidence.
- [00248] D: the planned fix took the rebuild lock a second time. The lock is not re-entrant -> a deadlock in the fix itself. The 20-run e2e check cannot discriminate. No frontmatter. Fix: rewritten.
- [00250] B: the fix side was open (writer or comparison) -> wrong-TDD lock-in. Fix: rewritten; compare-side reduction, three named tests.
- [00251] B: op shape, rendered strings and quote handling were open -> wrong-TDD lock-in. Fix: rewritten; two ops, a pinned strings table, the engine statement accepts a doubled quote.
- [00252] D: the REST leg cannot run one fixture. `index_evolution_duplicate_enforcement_and_drop` inserts with `StepOp::ExecuteSql`, and REST has no SQL route -> stall. Fix: the three insert steps become typed creates (the create path rejects a duplicate with `UNIQUE_VIOLATION`).
- [00252] D: the CLI smoke test asserted that `ddb query` prints `UNIQUE_VIOLATION`. The CLI prints the message, not the code (`ddb-cli/src/main.rs`, `error: {e}`) -> wrong-TDD lock-in. Fix: assert `error:` and `duplicate group`.
- [00252] B: one acceptance required zero `unwrap_or_default` in `unique_ops.rs`. One use is on an `Option` and hides no error; clippy rejects the usual rewrites -> rework thrash. Fix: the acceptance targets `flatten()` and a default on a `Result`.
- [00252] B: Phase 0 committed failing tests, so the per-task `cargo test-ci` gate failed -> stall. Fix: the task marks them `#[ignore]`; Phase 1 removes the markers. C: two files that the tasks can touch were not in the tree (plan-expansion gate). Added.

### Non-blocking

Agent claims that I did not verify and did not apply. Each needs one `rg` at execution; none stops the loop.

- [00187] the BaseOnly path cannot conflict for unregistered types (task line 181).
- [00187] `docs/src/technical/server.md` has a six-flag example that the new flag changes.
- [00188] the `ddb-cli` tokio dependency may lack the `macros` feature.
- [00194] JDK 23 and the dylib detail in the Kotlin README.
- [00192] the line cite for the CLI label.
- [00191] `ddb.udl` is documentation only.
- [00193] the "shared fixture" wording.
- [00175] whether `ddb get` already routes through the contract.
- [hold 00201] its ID pins conflict with 00247. The other session edits that stub.

### Questions

None open. I made each decision below; you can change any of them before the loop reaches that PRD.

## Reshapes

- 00249 -> `hold/`. Reason: attended-only as written. Rewrite brief:
  - Two test specs fail by construction: a 2 s configured timeout against the 1 s idle bound, and a zero duration that cannot discriminate.
  - The trickle-push fixture is fragile. `REMOTE_TIMEOUT` exists already. FFI has no callers before 00191.
  - Open choices: margin, push timeout, the CLI `[remote] timeout_secs` key, the Windows mechanism. The Windows proof is CI-only.
  - Several task files are not listed. Keep the 00227 nice-to-have (deterministic compact-overlap test).
  - Re-create it with `/create-prd` after 00191 lands. Until then the nightly `windows-full` job stays red on the five `remote_timeout_tests`.

## Gaps

- wip 00186: build complete, review not run, 8 stale citations. The loop takes wip first.
- PgWire structured error leg: hold 00180. 00190 and 00193 work around it.
- REST has no SQL route. A conformance fixture with `StepOp::ExecuteSql` can never get a REST leg. Later PRDs must use typed steps.
- The CLI prints error messages, not codes. A CLI test cannot assert a code.
- Hold triage stubs with no owning PRD (listed in `backlog-review-2026-12-10.md`, "Findings with no owner").
- v0.2.8 is overdue. 00252 says: ship it before v0.2.8, or keep the 00184 CHANGELOG entry out of that release.
- `cargo deny` is not installed on this host.
- A stale autopilot contract card (wip 00186, "claim task 4") is injected into every session of this repo after compaction. It is wrong for non-autopilot sessions.
- Two sessions edited this checkout at the same time. I staged by path and by blob; see "Decisions applied".

## End state after this batch

The app contract carries read, delete, create-or-return and SQL DML; all six transports have a conformance leg; FFI can sync; the read path has a freshness probe; chrono is gone; schema apply converges for string defaults, title templates and `unique_together`. Still open after the batch: bounded remote operations on every platform (00249), the PgWire error leg and server hardening (00180), per-connection transactions (00206), bundle-import recovery (00168), identifier escaping as a class (00179). No goal reversal found.

## Frontmatter tuning

All applied.

| PRD | change | why |
|-----|--------|-----|
| 00199 | `design: skip` -> `run` | the `updated_at` item needs a named mechanism |
| 00248 | added `catchup: force`, `default_model: opus` | concurrency; 00190 and 00205 change the same file first |
| 00250 | added `default_model: sonnet` (keeps `catchup: skip`, `design: run`) | one comparison behind named tests |
| 00251 | `catchup: force`, `design: run`, `default_model: sonnet` | 00250 changes the differ first |
| 00252 | `catchup: skip` -> `force` | 00250 and 00251 change the schema-apply docs and `sql_engine/mod.rs` first |

## Decisions applied

All are reversible PRD text. None was asked; each follows the standing authorization.

- 00249: HOLD (moved with `git mv`).
- 00196: the shared write plan writes the NoSQL mirror for SQL DML, best-effort. This is the one accepted behavior difference.
- 00250: fix the comparison, not the writer. Stored typedefs do not change; no migration.
- 00251: two separate ops after `CreateType`, like `SetSearchKey`; the engine statement accepts `''`.
- 00191: error codes `REMOTE_AUTH_REJECTED` and `REMOTE_SCHEME_UNSUPPORTED`.
- 00188: teardown assertions on Unix only.
- 00189: no nested cargo build.
- 00195: `SyncReport` keeps eight fields.
- 00199: `design: run`.
- 00247: the CI "Dependency policy" result is pending Tier 2 evidence; a red result is a follow-up.
- 00252: typed creates in the REST fixture; the CLI smoke test asserts the message.

Commit scope: `cac9407` (pushed) holds my edits to 19 backlog PRDs, the 00249 move, and this file. For 00192 it holds only my five changed lines; the two hunks of the other session stay in the work tree. 00252 is in `1f17f7a` (the other session's commit), with my edits in it.

## Maintainer decisions after this review

Between 2026-12-13 and 2026-12-23 the maintainer confirmed or changed each decision above and each open item, one by one. The answers and their results are in `docs/dev/project-management/plans/next-master.md`. Where that file differs from this report, that file is correct. One change to the list above: the second code of 00191 is `REMOTE_SCHEME_NOT_SUPPORTED` (20eec14). The nine unverified claims of "Non-blocking" are checked: seven are true and two are false, and the PRD text is corrected (13dddd3).
