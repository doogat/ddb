# Backlog review - ddb - 2026-12-10

Verdict: **GO.** Every Blocking finding is closed: all 16 PRDs that remain in `backlog/` are READY (see "Apply pass result"), and the build environment finding is fixed in the repository by commit 2519a0d (see "Environment fix"). Caveat: Tier 2 CI on master is red for reasons that no backlog PRD owns (see "CI state"). The loop does not read CI, so it runs, but no e2e scenario that this batch authors will be executed by CI until master is green.

Scope: `docs/dev/project-management/prds/backlog/` (16 PRDs: 00187-00199, 00204-00206). Context: wip 00186 (build 5/5, never reviewed, loop idle since 2026-10-21); hold has 10 PRDs plus triage stubs 00207-00243; previous review `backlog-review-2026-09-05.md` (its settled decisions are not re-opened here). Law read: `create-prd` SKILL and templates, `ground_prd.py`, autopilot 0.10.0 `cli/policy.py` (plan-expansion gate), `plan-tasks`.

## Map

| # | PRD | template | lines | subsystems | depends on | verdict |
|---|-----|----------|-------|------------|------------|---------|
| 00175 | route-read-delete-through-contract (was in hold) | standard | 150 | service, FFI, server, CLI, conformance | 00172 (done) | RESHAPE: un-park, then FIX |
| 00187 | idempotent-upsert-return-existing | standard | 181 | service create, 4 transports | 00175, 00186 | FIX |
| 00188 | ephemeral-serve-test-mode | standard | 178 | server lib, CLI serve | 00186 | FIX |
| 00189 | rust-typedef-codegen | standard | 181 | CLI codegen, server naming | 00186 | FIX |
| 00190 | close-read-freshness-hole | standard | 199 | actor, read pool, reload | none open | FIX |
| 00191 | ffi-git-sync-mobile-replica | standard | 187 | FFI, git remote, contract | none open | FIX |
| 00192 | nosql-http-full-crud-parity | standard | 173 | NoSQL HTTP, conformance | 00175, 00187, 00190 | FIX |
| 00193 | pgwire-ffi-conformance-legs | standard | 184 | e2e conformance, docs | 00175, 00191, 00192 | FIX |
| 00194 | ffi-bindings-ci | minimal | 66 | CI workflows, build scripts | 00191 | FIX |
| 00195 | guard-batch-rmw-lost-updates | standard | 142 | git_ops, consistency | none open | FIX |
| 00196 | route-sql-dml-through-write-pipeline | standard | 139 | sql_engine, service | 00175 | FIX |
| 00197 | derive-transport-renders-from-core-types | standard | 177 | server schema, FFI records | 00193 | FIX |
| 00198 | verify-zone-default-null-write | standard | 129 | conformance, sql_engine | 00175, 00192, 00193 | FIX |
| 00199 | prune-dead-abstractions-and-hygiene | minimal | 84 | git_ops, indexer, traits | none | FIX |
| 00204 | sync-collision-loser-without-frontmatter | standard | 217 | CLI sync, GraphQL sync, docs | none | RESHAPE: trim to the unbuilt part |
| 00205 | index-eviction-by-indexed-identity | standard | 183 | indexer | none | FIX |
| 00206 | per-connection-transaction-sessions | standard | 185 | all six transports | 00180 (hold) + 6 backlog PRDs | HOLD |

Hygiene: filenames valid, sequence numbers unique across backlog, wip, hold, done, discovery. `check_links.py`: 0 findings under `prds/backlog/` or `prds/wip/`.

## Findings

### Blocking

- [ENVIRONMENT, all PRDs] B-executability: Homebrew replaced `openssl@3` with `openssl@4` (`/opt/homebrew/opt/` holds only `openssl` and `openssl@4`). Every existing binary linked against it aborts at launch with `dyld: Library not loaded: /opt/homebrew/opt/openssl@3/lib/libssl.3.dylib`: `target/debug/ddb`, `target/debug/deps/ddb_core-41ae2628091aab79`, and the installed `~/.cargo/bin/ddb`. The cached `openssl-sys` 0.9.111 build output under `target/debug/build/openssl-sys-*/output` still points at the removed directory. -> fails as: stall (the Tier 1 gate `cargo test-ci` cannot run a test binary; a relink has no library to link). Fix: CLOSED 2026-12-10 by commit 2519a0d (`openssl-sys` 0.9.111 -> 0.9.118, which supports OpenSSL 4 and finds Homebrew's `openssl@4`). Restoring `openssl@3` was rejected by the maintainer as insecure.
- [00187-00199, 00204-00206] C/E: every standard-template tree fails the autopilot plan-expansion gate (`policy.py` `module_drift`: more than 1 module holds a planned file that the Repository Structure tree does not cover). Trees omit `CHANGELOG.md`, docs, tests and most touched modules; six trees also hold entries the parser reads as garbage (glob in 00192, `(or write_plan.rs)` and brace lists in 00196, 00206, `render.rs (new)` in 00197, prose in 00198, two paths on one line in 00204). Evidence: this exact rule parked 00175, 00177, 00179, 00180, 00181, 00182, 00185 (`autopilot/deferred/202607161128-deferred.json`). -> fails as: stall (PRD parked in `hold/` after planning). Fix: rewrite each tree so every touched module is a leaf directory or an exactly listed file. `plan_expansion: allow` is not used (it would switch the gate off).
- [all 16 + wip 00186] D-grounding (mechanical): `ground_prd.py` reports 144 `missing` and 122 `unresolved` rows in backlog. Three causes: short paths that do not resolve from the repo root (`rest.rs:403`); line numbers moved by the 00183 module split and later commits; new symbols with no `New symbols:` line, and backticked commit SHAs. -> fails as: wrong-TDD lock-in, or stall on a dangling citation. Fix: full repo-relative paths with current lines, a `New symbols:` line per PRD, `link-ok:` on cross-repo and SHA lines.
- [00187, 00188, 00189, 00190, 00191, 00192, 00197] D: "existing sorted registry" is false. `ddb-server/src/capabilities.rs:3-11` `FLAGS` is in stable insertion order and three tests pin the exact order (`capabilities.rs:27-43`, `tests/e2e/health_capabilities.rs:4-13`, `ddb-server/tests/graphql_capabilities.rs:54-57,185`). -> fails as: wrong-TDD lock-in (a test written for sorted order contradicts the pinned-order tests). Fix: "append the flag to `FLAGS` and extend the three pinned-order tests".
- [00187, 00192, 00193, 00196, 00198] D: each needs output of 00175, which sat in `hold/` (routed `read`/`delete` service verbs, REST DELETE 200 envelope, `tests/e2e/conformance/driver_rest.rs`). 00175 was parked by the tree defect alone, before any code. -> fails as: stall. Fix: un-park 00175 with a corrected tree and citations; it sorts first.
- [00191] E: task line "Register all five remote/sync commands for 00193's disposition completeness check" points at a higher-numbered PRD; the registry does not exist when 00191 runs. -> fails as: order break. Fix: delete the sentence; 00193 already lists the five commands in its own acceptance.
- [00193] D: acceptance names `IndexHealthCommand (00181)`; 00181 is in `hold/` and the struct does not exist. -> fails as: wrong-TDD lock-in (a test for a struct that cannot exist). Fix: the registry covers every command struct present in `ddb-core/src/app_contract/commands.rs` at execution; `IndexHealthCommand` joins when 00181 ships.
- [00191, 00197] C/D: `SyncReport` has eight fields, not seven (`collision_losers_kept_verbatim`, `ddb-core/src/types/doogat.rs:236`, since d7867d2). "Lossless" and "seven fields" contradict each other. -> fails as: wrong-TDD lock-in. Fix: pin eight fields; in 00197 the GraphQL `SyncResult` gains the eighth field through 00204, which runs later, so the byte-equivalence claim excludes it until then.
- [00189] D: "from the actual served input types" / `Create{Type}Input` does not exist; the server has one generic `CreateDoogatInput` with untyped `fields: JSON` (`ddb-server/src/schema/type_defs.rs:428-472`). "Sort by typedef id" has no source (`TableSchema` has no id). -> fails as: wrong-TDD lock-in. Fix: generate from `TableSchema` columns, sort by type name.
- [00190] C: `READ_FRESHNESS_TIMEOUT` "retryable detail" has no column in the one error table (`ddb-core/src/app_contract/error.rs:64-193`: code, category, http_status, display_prefix). -> fails as: rework thrash. Fix: the retryable marker goes in `AppError.details` (`error.rs:46`).
- [00195] C: "existing operation signatures unchanged; reports gain the warning entries" cannot both hold: `FixReport`, `RenameReport`, `SingletonSweepReport` have no warnings field, and `migrate_all` has a second commit path (`consistency/migrations.rs:170-179`). -> fails as: rework thrash. Fix: name the three report types as changed; cover the second commit path.
- [00196] D: SQL INSERT/UPDATE never call `materialize_single`, and DELETE planning is already shared (`ddb-core/src/cascade_delete.rs:19`). `write_helpers.rs (or write_plan.rs)` leaves the file open. -> fails as: wrong-TDD lock-in. Fix: correct the premise, pin `write_helpers.rs`.
- [00198] B: Phase 0 needs "the released binary from GitHub releases" (network download in an unattended session), and "all six drivers supplied by 00193" is false (00193 adds PgWire and FFI only). -> fails as: unattended hang. Fix: use a released binary only when one is already on PATH and starts; else record that column as NOT RUN; drivers are "those present at execution".
- [00199] D: the `updated_at` task names `resolve_last_date` as the source, but that function takes `updated_at` as input; only `revision_date` (`ddb-core/src/git_ops/read.rs:214`) is reusable. -> fails as: wrong-TDD lock-in. Fix: correct the source.
- [00204] D: Phases 0-1 and part of Phase 2 are already on master (d7867d2, c1bc49f). Seven of ten task lines describe shipped code. -> fails as: rework thrash (tests for behavior that already passes; planner re-plans done work). Fix: trim the PRD to the unbuilt part (CLI render, GraphQL field, e2e, docs). Correction found in the apply pass: both walkthroughs are already recorded on master with the output that the PRD implements, so no re-record is needed.
- [00205] C: "`?`" yields `DoogatError::Sql`, but the stated output is `Err(DoogatError::Index(..))` naming id and stage. The `./` normalization is marked `(guess)`. -> fails as: wrong-TDD lock-in. Fix: explicit `map_err` to `DoogatError::Index`; exact path match, no normalization.
- [00206] D/F: its own prerequisite list names 00180, which is in `hold/`; task 1 says "if a required capability is absent, stop this PRD". It also spans six transports plus core in 8 task lines; the planner ceiling is 15 tasks. -> fails as: stall. Fix: HOLD until 00180 ships; split before un-parking.

### Non-blocking

- [all] `dev/local/...` paths are stale since the 2026-11-01 migration; replaced by `docs/dev/project-management/...`.
- [00188, 00193, 00204, 00205, 00175] E-cross-invalidation: each cites lines in files that lower-numbered PRDs of this batch change. Add `catchup: force`.
- [00187] "CLI/FFI have no conflict arg" is half false: FFI already has `on_conflict` (`ddb-core/src/ffi/driver.rs:79`). "Ignore returns minimal" is false at the service layer.
- [00188] "Depends on: none" contradicts its own reference to 00186.
- [00192] "REBUILT from scratch", "mirror serves only the three GET routes", "`AppCommand`" are false; corrected.
- [00194] `full-validation.yml` is not scheduled itself (nightly comes from `nightly.yml`, release from `release.yml`); `dev/bin/build-android:48` hardcodes a macOS library name.
- [00205] hold stub 00216 covers the same finding; 00205 now says it supersedes it.
- [00193] the claim that `integration_singleton_parity.rs` is "still being wired" is stale (`tests/e2e/main.rs:49`).
- [wip 00186] 8 `missing` checker rows and a stray duplicate `catchup: force` body line. Report only: `wip/` is not edited.
- Module blocks: added tree entries (tests, docs, CHANGELOG) carry `# Maps to:` comments but no new `Module:` blocks. Accepted; the lane classifier reads the tree.
- [00175, 00187, 00190, 00191, 00192, 00197, 00204, 00205] F-sizing: these eight are now 204 to 234 lines, over the ~200 line guide. The growth is the complete tree (30 to 45 lines each, required by the plan-expansion gate) and the re-grounded citation lists. Not split: each is still one subsystem slice, and the added lines remove planner guesses. Cost: a larger PRD slice in every task's context estimate.
- [00204] A built candidate exists. Fast-track item FT-8b implemented this exact scope on 2026-10-03, passed every gate, and was never reviewed or committed (`reviews/FT-8b-build.md`). Its patch, card and review handoff sat only in the gitignored `docs/dev/tmp` (the patch already in the dated trash). The PRD now names the patch as the reference implementation.
- [repo] Local branch `fast-track/ft-8b` points at d7867d2, an ancestor of master, with no unique commit. It is a leftover of the FT-8b build. Not deleted by this review.

### Questions

None that block. Decisions taken under the standing authorization are listed below.

## Reshapes

- 00175: `mv` hold -> backlog (five backlog PRDs need it; parked only by the tree gate; reviewed design doc exists, `designs/00175-route-read-delete-through-contract-v1-design.md`).
- 00204: trimmed in place to the unbuilt Phase 2.
- 00206: `mv` backlog -> hold. Reason: prerequisite 00180 is parked, and the PRD stops itself at task 1; one PRD for six transports plus core will exceed the 15-task planner ceiling. Un-park after 00180 ships and after a split (suggested seams: core contract and snapshot; guarded commit; server transports; embedded transports and conformance).

## Gaps

- Hold PRDs 00179, 00182, 00185 carried the same tree defect that parked them. Fixed in the follow-up pass (see "Follow-up pass").
- 00181 (index health) and 00180 (server hardening) stay parked; 00193 and 00206 were adjusted for that.
- The OpenSSL 4 migration had no owner; it is done by commit 2519a0d.
- Red Tier 2 CI on master has no owner (details in "CI state"). This is a lens G gap (missing enabler): every PRD in the batch assumes that CI runs its e2e scenarios.
- ddb `AGENTS.md` said PRDs, plans, worktrees and walkthroughs live in `dev/local/...`. Fixed in the follow-up pass.

## End state after this batch

Read and delete flow through the app contract on every transport, NoSQL HTTP has full CRUD, all six transports run the conformance workflows with a disposition registry, SQL DML uses the service write pipeline, transport renders derive from core types, and the last deferred-ledger HIGHs (00204, 00205) close. Still open after the batch: transaction sessions (00206), server hardening (00180), index health surface (00181), the three parked PRDs above, and the triage stubs.

## Frontmatter tuning

| PRD | suggestion | why |
|-----|------------|-----|
| 00175, 00188, 00193, 00204, 00205 | `catchup: force` | cite lines in files that earlier PRDs of the batch change |

## Decisions applied

Taken without a walkthrough under the maintainer's standing authorization (reversible PRD text edits and `mv`). One line each:

1. Rewrite every tree in the 00205 leaf-directory style. Reason: the only fix that keeps the gate on.
2. Un-park 00175. Reason: five dependents; alternatives were to hold the five dependents or to make them absorb its scope.
3. HOLD 00206. Reason: its own stop rule fires on the parked 00180.
4. Trim 00204 to unbuilt work. Reason: shipped task lines cause rework.
5. Move the registry registration duty from 00191 to 00193. Reason: order break.
6. 00198: no network download; released binary only if already on PATH.
7. Pin open contract choices from code evidence (00189 codegen source and sort key, 00190 retryable marker, 00196 file, 00205 error variant and exact path match).
8. `catchup: force` on the five PRDs in the tuning table.
9. 00187: the GraphQL `existed` flag is an additive nullable Boolean on the Doogat object, set only in the two create mutation payloads. Reason: the smallest additive shape; the PRD left the placement open.
10. 00192: the thinness note goes to `audit-results/00192-nosql-adapter-thinness.md`, and the loop creates no GitHub issue. Reason: an issue is an external commitment.
11. 00193: the disposition registry covers the command structs present at execution; `IndexHealthCommand` is conditional on 00181.
12. 00194: headless acceptance for CI-only tasks (YAML parses, job names are in the `mark-validated` needs list, local binding generation succeeds). The first CI run is the platform proof and stays pending. The bindgen command was verified against `docs/src/technical/ffi.md:335-340`.
13. 00197: the FFI compatibility review is recorded as a Compatibility subsection in `docs/src/technical/ffi.md` plus a CHANGELOG Changed entry.
14. 00198: the findings go to `audit-results/00198-zone-default-null-findings.md`; the verdict is bounded to HEAD when no released binary starts.
15. 00199: when a file has no commit yet, `updated_at` keeps the index time; no dependency outside the local cargo registry cache (fs4).
16. 00204: rewritten around the FT-8b candidate. Contracts copied from its card: CLI lines `  collision losers kept verbatim: N` and `    {old_path} -> {new_path}` through one helper for `ddb sync` and `ddb bundle import`; GraphQL `collisionLosersKeptVerbatim: [CollisionLoserKeptVerbatim!]!` (non-null list, per the card). Added one test that the card did not have: `bundle_import_prints_kept_verbatim_losers` (the build record named this gap). `default_model` lowered to sonnet and `design: skip` set, as on the card.
17. 00204 evidence rescue: copied three files from the gitignored temp tree into `reviews/FT-8b-logs/`: `FT-8b-build-candidate.patch` (SHA-256 `e166bc93402c4a5a38d8272f374fc4e22b4f2d98aa45a5d9e1b6d4ad1056e227`, equal to the build record), `FT-8b-card.d7867d2.md`, `FT-8b-fresh-review-handoff-20261003.md`. Reason: the PRD cites them and a temp purge would delete them. The originals were left in place.
18. 00205: exact path match in the stem fallback; each of the three swallow sites maps to `DoogatError::Index` with id and stage; "no row" and "no type table" stay no-ops; the move task is split in two; the PRD states that it supersedes hold stub 00216.

## Gate honesty

- Lenses A-H ran. Lens D ran as one read-only subagent per PRD (17 for ddb); their load-bearing claims were spot-checked with `rg`.
- The 00206 grounding subagent reported after the first draft: it confirmed five unbuilt prerequisites. The HOLD decision stands.
- The environment finding rested on four launch attempts and the Homebrew directory listing. The fix was then verified (see "Environment fix"). The e2e suite was not run.
- The FT-8b candidate patch was read and dry-run with `git apply --check` only. It was not applied, built or tested here.
- Not verified: the blanket conversion that 00197 assumes in `async-graphql` (marked as an unverified library claim in the PRD).
- The plugin gate itself did not run. The tree check used a scratch script that imports the gate code from the installed autopilot 0.10.0 plugin.

## Apply pass result

Applied 2026-12-10. Edits are text only; no code changed.

Reshapes: 00175 `git mv` hold -> backlog. 00206 `git mv` backlog -> hold. 00204 rewritten in place.

Edited: all 16 backlog PRDs (00175, 00187-00199, 00204, 00205). Not edited: wip 00186, every hold PRD, every done PRD, both walkthroughs.

| PRD | lines after | tasks | tree check | verdict |
|-----|-------------|-------|------------|---------|
| 00175 | 230 | 5 | covered; 3 new files | READY |
| 00187 | 234 | 5 | covered; 2 new files | READY |
| 00188 | 198 | 4 | covered; 2 new files | READY |
| 00189 | 199 | 5 | covered; 1 new dir, 4 new files | READY |
| 00190 | 220 | 7 | covered; 5 new files | READY |
| 00191 | 221 | 8 | covered; 1 new file | READY |
| 00192 | 204 | 6 | covered; 6 new files | READY |
| 00193 | 189 | 7 | covered; 5 new files | READY |
| 00194 | 71 | 5 | no tree (minimal template; drift rule skipped) | READY |
| 00195 | 167 | 4 | covered; 0 new files | READY |
| 00196 | 169 | 5 | covered; 1 new file | READY |
| 00197 | 210 | 6 | covered; 2 new files | READY |
| 00198 | 153 | 3 | covered; 1 new file | READY |
| 00199 | 114 | 8 | no tree (minimal template; drift rule skipped) | READY |
| 00204 | 209 | 7 | covered; 0 new files | READY |
| 00205 | 213 | 9 | covered; 3 new files | READY |

Checks after the last edit:

- `ground_prd.py` on `prds/backlog`: exit 0; 923 rows; 763 ok, 153 declared-new, 7 waived; 0 missing, 0 unresolved, 0 unverified. Before the apply pass: 144 missing, 122 unresolved.
- `ground_prd.py` on `prds/wip`: 00186 keeps 8 missing and 1 unverified rows. Report only; `wip/` is not edited.
- `check_links.py`: 321 findings in the whole repo; 5 under `prds/backlog/`, 0 under `prds/wip/`. All 5 are forward references to a file that the citing PRD creates (00192 thinness note twice, 00196 inventory, 00198 findings report, 00199 walkthrough). By the skill rule these are not findings.
- Tree check (plugin `policy.py` code): every planned path of the 14 standard-template PRDs is covered by its tree; the only uncovered rows are files that the PRD creates.
- Lens A re-run: every task line has an `Acceptance:` clause (counts above); every frontmatter key is recognized; a sweep for guess markers, stubs and human-in-the-loop phrases finds nothing in the backlog (the same sweep finds the two old markers in the committed 00204 and 00205).
- 00204 candidate: `git apply --check` against master 798d6b5 applies 9 of 10 files with line offsets; the CHANGELOG hunk fails on context drift. The PRD says so.

Left open at the end of the apply pass (status after the follow-up pass is in "Follow-up pass"):

- `~/.cargo/bin/ddb` is still the old binary linked to `openssl@3` and does not start. It does not block this repository's loop (the e2e suite uses `target/debug/ddb`), but it blocks jink's tests. Fix: `cargo install --locked --path ddb-cli` from this repository, outside the agent sandbox. (Done by the maintainer; it exposed the jink break described in "Follow-up pass".)
- Hold PRDs 00179, 00182, 00185: same tree defect, not edited.
- 00206: split, then un-park after 00180 ships.
- wip 00186: never reviewed; 8 missing checker rows; a stray duplicate `catchup: force` body line.
- ddb `AGENTS.md`: still names `dev/local/...` for PRDs, plans, worktrees and walkthroughs.
- Hold stubs: 00216 is superseded by 00205; 00222 and 00224 overlap the push options that 00191 adds.
- Branch `fast-track/ft-8b`: merged leftover; safe to delete with `git branch -d`.
- Red Tier 2 CI (see "CI state"): 15 dependency advisories (12 clear with a semver-compatible update), one stale integration test, one cold-start race (hold 00169b), one Windows hang. No backlog PRD owns them. A new PRD takes the next free number and runs after the whole backlog, so fix them directly before the loop starts.

## Environment fix

The maintainer rejected restoring `openssl@3` (insecure). The cause was in the lockfile: `openssl-sys` 0.9.111 aborts on OpenSSL 4 (version gate in its `build/main.rs`) and searches only `openssl@3` and older Homebrew prefixes. Release 0.9.118 adds OpenSSL 4.x support (its CHANGELOG: "Added support for OpenSSL 4.x") and searches `openssl@4` first. `git2` with the `https` feature is the only path to `openssl-sys` (`cargo tree -i openssl-sys`).

Commit 2519a0d bumps only `openssl-sys` in `Cargo.lock` and adds a CHANGELOG Fixed entry. Verified on that tree, 2026-12-10, macOS, Homebrew `openssl@4`:

- `cargo build --locked`: pass. `target/debug/ddb` links `libssl.4.dylib` and `libcrypto.4.dylib` (`otool -L`); `ddb --version` prints `ddb 0.2.7`.
- `cargo clippy --workspace --all-targets --locked`: clean.
- `cargo test-ci` builds three test executables. Each was run on its own: `ddb-core --lib` 1776 passed, `ddb-server --lib` 332 passed, `ddb-cli --bins` 47 passed; 0 failed, 0 ignored.
- Not run: the e2e suite, the nightly battery, the `vendored` feature build. CI runners bring their own OpenSSL (not checked here); 0.9.118 supports 1.1.x, 3.x and 4.x, and the first CI run after the push is the proof there.

## CI state

Measured 2026-12-10 with `gh run list` / `gh run view` (runs 48555404299 and 48354575005). Every failure below is older than this review; none is caused by its commits.

- **Test workflow (every push): red since at least 2026-10-19.** The "Dependency policy" step (`cargo-deny check licenses sources advisories`) fails, so clippy, the CLI build, test-ci and e2e steps are skipped on every push. 15 advisories:
  - Fixed by a semver-compatible `cargo update -p rustls -p webpki-roots -p rustls-webpki -p ctutils -p libz-sys -p url -p serde_json` (dry run checked): RUSTSEC-2026-0346, -0347, -0348, -0349 (rustls), -0381 (webpki-roots), -0382 (rustls-webpki), -0385 (ctutils), -0418 (libz-sys), -0592 (url), -0649, -0650, -0659 (serde_json).
  - RUSTSEC-2026-0386 (tokio, unsound): needs tokio >=1.51.6; the dry run stops at 1.50.0 while 1.54.1 exists. Probably the toolchain pin (`rust-toolchain.toml` 1.89.0); not verified.
  - RUSTSEC-2026-0459 (bundled SQLite CVE): needs `libsqlite3-sys` 0.39 through `rusqlite` 0.41; the workspace pins `rusqlite` 0.32. A semver-major upgrade.
  - RUSTSEC-2026-0543 (chrono unmaintained): no safe upgrade. Needs a migration (jiff or time) or a documented ignore in the deny policy. A maintainer decision.
- **Nightly: red.** Last run (2026-12-09):
  - Linux e2e: 630 passed, 1 failed: `concurrent_writes::concurrent_cold_start_creates_bootstrap_the_index_and_lose_no_commit` (`sql: no such table: _ddb_fts`). Owned by hold PRD `00169b-serialize-cold-start-index-rebuild-v1.md`, which is parked.
  - macOS full suite: `ddb-core/tests/app_contract_error_t6.rs` `maps_internal_core_errors_to_internal_app_errors` expects `INTERNAL_ERROR`/Internal for a sql-engine error; the error table now returns `SQL_ERROR`/InvalidInput. The local per-task gate never runs this file (test-ci runs lib and bin targets only). Unowned; which side is right was not checked.
  - Windows full suite: cancelled at the 6-hour limit. Cause not investigated. Unowned.

## Follow-up pass

Done 2026-12-10, after the maintainer reinstalled `~/.cargo/bin/ddb` (now `ddb 0.2.7`, linked to OpenSSL 4).

- **Advisories.** Every vulnerability and unsound advisory is cleared: the semver-compatible updates above; `tokio` 1.49.0 -> 1.54.1 (`cargo update -p tokio --precise 1.54.1`, which also moved `mio`, `socket2`, `libc` and `tokio-macros`; a plain `-p tokio` kept those locked, so the toolchain pin was not the blocker); `rusqlite` 0.32 -> 0.41 in `ddb-core` and `ddb-server` (`libsqlite3-sys` 0.39.1, SQLite CVE fix). 0.41 is the smallest release with the fix; 0.41 and 0.44 both need Rust 1.89. Two API breaks fixed: `usize` lost `FromSql` (`COUNT(*)` now reads as `i64`, `ddb-core/src/indexer/search/mod.rs`), and `Statement::column_names()` returns an iterator (`ddb-core/src/indexer/mod.rs`). Local `cargo-deny check advisories` (0.20.2): 0 vulnerabilities; 4 `unmaintained` errors, none with a safe upgrade: `chrono` (RUSTSEC-2026-0543; direct, and through `pgwire` and `postgres-types`), `unsafe-libyaml` (RUSTSEC-2024-0449, through the direct dependency `serde_yaml`), `basic-toml` (RUSTSEC-2026-0374, through `uniffi`), `pin-utils` (RUSTSEC-2026-0441, through `hyper`). Three yanked-crate warnings (`chacha20`, `pin-project-lite`, `spin`). CI is the authority: Test run 48657799403 (push of 120503e, cargo-deny 0.22.2) reports exactly 1 error, `chrono` (`advisories FAILED, licenses ok, sources ok`), so the other three do not block CI. Clippy, test-ci and e2e are still skipped behind that step. The direct `chrono` use spans about 20 files in `ddb-core`, `ddb-server` and `ddb-cli` (ID minting, parser, sync); a migration is PRD-sized. Maintainer decision 2026-12-10: `deny.toml` ignores RUSTSEC-2026-0543 with a reason, and backlog PRD 00247 migrates the direct use to `jiff` and deletes the entry (grounding: 68 ok, 20 declared new; tree check: every planned file covered). Local check with cargo-deny 0.20.2: the entry removes `chrono` from the errors; the three transitive crates stay in that version's output only. Result: Test run 48660496373 (push of 806ad71) passed every step (Dependency policy, Clippy with `-D warnings`, CLI build, fast test tier, E2E, sync integration, coverage), the first green Test run since 2026-10-19. The nightly Windows job stays red until hold 00246 is fixed, and the cold-start race until 00169b ships.
- **Stale test.** `ddb-core/tests/app_contract_error_t6.rs` was wrong, not the code: commit 56fe027 (2026-10-17) mapped `SqlEngine` to `SQL_ERROR`/InvalidInput/422 on purpose, and the unit tests pin it (`ddb-core/src/app_contract/error/tests.rs:60`). The case moved to its own test that pins the table row.
- **Windows hang.** Root cause: with the `https` feature, `libgit2-sys` builds libgit2 with WinHTTP on Windows; WinHTTP hardcodes infinite timeouts and ignores `GIT_OPT_SET_SERVER_TIMEOUT`. So the four `git_ops::remote_timeout_tests::*_stalled_*` tests hang, and `ddb sync` against a stalled HTTP(S) remote still hangs on Windows. The stall tests now fail at their bound instead of hanging (Windows nightly stays red, but finishes and reports). Product gap filed as hold stub 00246; the Unreleased CHANGELOG entry names it.
- **Cold-start race (00169b).** Its Solution already shipped with 00169. The race persists; hypothesis and the un-park condition are recorded at the top of 00169b. Kept in hold.
- **Hold trees.** 00179, 00182, 00185: trees now name the 00183 split directories, docs, tests and CHANGELOG; the scratch tree check parses every entry (only files the PRD creates are new). Line numbers inside 00179 and 00182 still predate the split; each says so.
- **jink 00033 gaps.** `title_template` in schema apply: hold stub 00244 (confirmed by code reading). Quoted string default round-trip: hold stub 00245 (suspected, needs a probe). `unique_together` evolution: already hold 00184.
- **Pre-commit hook not enabled (resolved 2026-12-11, see "Follow-up pass 2").** `AGENTS.md` Setup says `git config core.hooksPath dev/hooks`, but `dev/hooks/pre-commit` runs `cargo fmt --check`, and 110 files on master are not rustfmt-clean (`cargo fmt --all -- --check -l`, all older than this pass). Enabling the hook would block every commit, the loop's included, so `core.hooksPath` stays at `.git/hooks`. A repo-wide `cargo fmt` shifts the line numbers that the backlog PRDs cite, so it is a maintainer decision (run it before the loop and let catchup re-ground, or after the batch).
- **Repo hygiene.** Branch `fast-track/ft-8b` deleted (was d7867d2, merged); `AGENTS.md` and `agent_docs/showboat-walkthroughs.md` now name `docs/dev/project-management/...`. `dev/bin/safe-showboat-verify` still creates its throwaway worktree under the globally ignored `dev/local/worktrees/`; it works and was not changed.
- **jink cannot start against ddb `master`.** This repository's Unreleased PRD 00178 (BREAKING, no deprecation window) types `fields` and singleton `input` as GraphQL `JSON`. jink still sends JSON-encoded strings, so its startup fails (`failed to seed config singleton ... migrate the GraphQL variable type to JSON`) and every live-ddb jink test fails its health check. The reinstall advice above put this unreleased ddb on PATH. Owned by jink backlog PRD 00040 (run it first, by name). A ddb release that ships 00178 needs jink 00040 in the same window, as the CHANGELOG says.
- **Not done here.** wip 00186 review (needs a fresh session; the loop resumes it). 00204 FT-8b (fast-track or loop). 00206 split (after 00180).

## Follow-up pass 2

Done 2026-12-11, while jink ran its PRD 00040.

- **Dependencies.** Yanked `chacha20`, `pin-project-lite` and `spin` updated (fe76af5, Test run 48731094594 green). Dependabot PRs 17 and 18 applied directly: `tar` 0.4.46 and `quinn-proto` 0.11.19 (15087cb); both PRs passed CI on their branches and close when master carries the versions.
- **Formatting and hooks.** `cargo fmt --all` ran (110 files, commit 2cc593d) and `core.hooksPath` is now `dev/hooks`; the pre-commit hook passed on the commit. One lint the local toolchain flags (`needless_bool`, `ddb-core/src/types/schema.rs:86`) was fixed in the same commit; `cargo clippy --workspace --all-targets -- -D warnings` is clean. The format moved lines that backlog PRDs cite: 13 citations in 00175, 00187, 00190, 00196, 00197, 00205 and 00248 were re-pointed (db8b42f). The only blocking grounding rows left are the 8 known ones in wip 00186. Not re-run after the format: `cargo test-ci` and e2e; CI is the check.
- **00169b.** Superseded by backlog PRD 00248 (waiter takes the full destructive rebuild when a stored HEAD exists; fix is an incremental reindex there). The race is not reproduced; 00248 says so and caps its own e2e check at 20 local runs.
- **Hold-stub triage** (each stub carries a "Triage decision 2026-12-11" section):
  - 00222, 00223, 00224, 00225, 00226, 00228, 00246: promoted into backlog PRD 00249 (bound every remote fetch and push, all callers and platforms; the design phase picks the mechanism). Verified in code: only the server installs `set_libgit2_remote_timeouts` (`ddb-server/src/lib.rs:105`), and `GitRepo::push` has no deadline.
  - 00244: promoted to backlog PRD 00251 (title template in schema apply).
  - 00245: probe run, it fails. `ddb schema apply --dry-run` with a matching desired YAML reports `default_value change is unsupported` for `'Bob''s Battlestation'`, because the live typedef stores the default unquoted. Promoted to backlog PRD 00250. Likely affects every string default, not only ones with a quote; the PRD's tests pin both.
  - 00216: already superseded by backlog 00205.
  - Not triaged (outside the list; still hold): 00227 (named as a nice-to-have in 00249), 00208 to 00215, 00217 to 00221, 00229 to 00243.
- **jink effect.** jink PRD 00033 waits on ddb 00250 and 00251 (and hold 00184 for `unique_together`), not on the hold stubs 00244 and 00245 named in the jink report.
- **00204 FT-8b shipped** (fast-track, 2026-12-11/12; tests c5ff1fc, feature 0b5ebf9, follow-ups c667deb; PRD moved to done/). Eight gates green. Roster: alice, blake, eve and gemini reported, no CRITICAL or HIGH, so no verify or rework. Codex failed twice (`sandbox_apply: Operation not permitted`), so that lens is missing. Report: `docs/dev/tmp/sync-render-kept-verbatim-fast-track-review.md` (gitignored). Eve's open items:
  - `docs/src/guide/sync.md:63-67` still shows no kept-verbatim sample lines.
  - `tests/e2e/collision.rs` helper `git_push_master` duplicates `MultiNodeSetup::push`.
  - `sdl_type_members` in `ddb-server/src/schema/mod.rs` filters line shapes that never occur.
  - `ddb-server/src/schema/mod.rs` is 824 lines and `build_sync_field` is 105 lines (gemini; both over the repo's soft limits).
  - Untracked walkthrough `00002-offline-schema-sdl.md` records the SDL without the new field; re-record it through the showboat CLI.
  - Known limits: the record is one-shot if a later step of the run fails (needs a core change); FFI `import_bundle` gets no signal (PRD 00191); `data-model.md` and `walkthrough.md` `SyncReport` listings predate this diff.
- **CI findings, 2026-12-12 (not caused by 00204; no PRD yet).**
  - Test run, coverage job, red on db8b42f and 4e3f31c, green before: `app_contract::error::tests::internal_rendering_logs_unredacted_message_once_and_non_internal_logs_nothing` counted 0 error events (`ddb-core/src/app_contract/error/tests.rs:685`). Passed locally in the fast tier. Likely a tracing callsite-interest race under llvm-cov; needs a fix or a retry-proof test. Run 48968221344 on 38d6163 was still in progress when this was written.
  - Nightly run 48861001735, windows-full, red: the five `remote_timeout_tests` (WinHTTP ignores the timeout; owned by backlog PRD 00249) and `sync_manager::tests::sync_report_lists_every_verbatim_folded_collision_loser` (`ddb-core/src/sync_manager/tests.rs:910`: the file holds CRLF bytes on Windows, so the byte comparison fails). The 00204 e2e tests compare raw bytes the same way; check them on Windows before the next nightly.
- **Resolved in 2df7452 (2026-12-12):** guide sample lines, `git_push_master` duplicate, `sdl_type_members` filter, the CRLF byte compares (core test and the 00204 CLI e2e test), and the coverage flake (retry on the zero-event case only; the cause is a guess). Local checks: the four touched tests and `cargo clippy --workspace --all-targets -- -D warnings` pass.
- **Resolved in 563b924 (2026-12-12):** `schema/mod.rs` size note; unit tests moved to `schema/tests.rs`.
- **CI (2026-12-12):** Test runs for 4d72010 and 563b924 are green. Runs for db8b42f, 4e3f31c, 38d6163 and 8fc5500 failed; all four predate 2df7452, so the coverage retry looks effective. Two green runs is thin evidence for a flake.
- **Still open.** wip 00186 review, 00206 split (after 00180), jink SET ZONE note (after 00198), walkthrough 00002 re-record (untracked, from another session), the `build_sync_field` size note, and the Windows remote-timeout tests (PRD 00249).

## Follow-up pass 3

Done 2026-12-12 and 2026-12-13. It works the "Still open" list above and the hold stubs that pass 2 did not triage.

- **Nightly.** Run 49009485035 (2026-12-12, a14d81b) is red in `windows-full` only: the five `git_ops::remote_timeout_tests` (PRD 00249). `sync_report_lists_every_verbatim_folded_collision_loser` passed on Windows, so the core CRLF fix of 2df7452 works. Cargo stopped after the `ddb-core` test binary, so the server, integration and e2e binaries did not run on Windows, and the e2e CRLF fix is not verified there. Change: `windows-full` now runs `cargo test-full --no-fail-fast` with `timeout-minutes: 120`. The job stays red until 00249 ships, but it reports every binary. The backlog review of 2026-12-13 moved 00249 from backlog to hold for a rewrite (`backlog-review-2026-12-12.md`), so no run of it is scheduled and the Windows nightly stays red until that rewrite is done and run.
- **Walkthrough 00002.** Re-recorded through the showboat CLI against a fresh build; the recorded SDL now has `CollisionLoserKeptVerbatim`. The file stays untracked (it belongs to wip 00186). `dev/bin/safe-showboat-verify` was not run: it uses a throwaway worktree, which does not contain an untracked file.
- **`build_sync_field`.** Not split. Backlog PRD 00197 replaces its hand-built values with the bridge, so a split now would be redone.
- **Hold-stub triage** (each stub carries a "Triage decision 2026-12-12" section and stays in hold as history):
  - Already fixed, closed: 00207 (done 00204), 00208 (e74cf5e), 00210 and 00212 (done 00203), the search leg of 00213 (done 00176).
  - Fixed in this pass, closed: 00209 (the collision test now pins the loser id to its content-derived value), 00229 and its duplicate 00230 (docs and code comment named a `lock_for_read` that does not exist), 00234 (the update warning for an unregistered `type` is now documented, in the CHANGELOG, and pinned by a service test), 00236 (singleton `update_<type>` and `upsert_<type>` now return `VALIDATION_ERROR` for a malformed `input`; the singleton update also dropped its warnings and now forwards them; both tests failed once against the old code).
  - Owned by an existing PRD: 00211 (hold 00168), 00213 read and delete legs (backlog 00175), 00217 and 00218 (recorded in hold 00201 as open findings), 00227 and its duplicate 00233 (PRD 00249 nice-to-have; the test doc no longer claims a proof), 00231 and 00232 (backlog 00192, which got one new task: the per-read mirror rebuild must remove records whose document is gone).
  - Closed by a recorded decision: 00219 (maintainer acceptance at the 00171 closeout), 00220 and 00221 (00172 design).
  - Accepted as a documented limit, no PRD: 00214 (frontmatter cap bounds parse, not read; `invariants.md` I5), 00215 (ReadPool and the rebuild lock; `invariants.md` I10, re-check when 00190 ships), 00235 (FFI drops a map field value; `ffi.md` "Known limit").
  - Promoted: 00237 to 00243 into backlog PRD 00252 (harden `unique_together` evolution). All five R findings are still in the code. Grounding gate: 0 blocking. The PRD records one product decision as a default the maintainer can change: raw `ALTER TABLE ... ADD UNIQUE` and `DROP UNIQUE` are documented imperative DDL, and the destructive gate stays a property of the declarative apply.
- **Correction to stubs 00231 and 00232.** The in-process collision they describe cannot happen: mirror writes come only from create, update, batch and delete, and the server runs those and every NoSQL read on the write-actor thread. The collision needs a second process. A failed mirror write was dropped without a trace; it is now logged. No read lock was added, because a mutex cannot serialize two processes.
- **jink effect.** jink PRD 00033 now waits on ddb 00250, 00251 and 00252 (not on hold 00184).
- **Findings with no owner** (recorded in the stubs, no PRD yet): the horizontal-rule wedge and the invalid-YAML abort left from 00207; reindex warnings on the SQL, discovery, batch and utility verbs (00213); the wrong value an FFI caller reads for a dropped map (00235); `updateDoogat`, `batchUpdate` and `createMany` have no test for `VALIDATION_ERROR` (00236); `ddb-core/src/sql_engine/ddl/unique_ops.rs` builds SQL with unescaped identifiers (00252 fixes that file; hold 00179 owns the class).
- **Observations.** The untracked walkthrough `00001-structured-fields-input.md` shares its number with the tracked `00001-inline-column-zone.md`. The autopilot state on disk still points at the paused build of wip 00186 (tasks 1 to 3 done, task 4 next); this pass did not resume it.
- **Still open.** wip 00186 (build paused, then review), 00206 split (after 00180), jink SET ZONE note (after 00198), the Windows remote-timeout tests (PRD 00249, now in hold). The backlog review of 2026-12-13 covered 00252 and the amended 00192; its report is `backlog-review-2026-12-12.md`.

## Maintainer decisions after pass 3

Between 2026-12-13 and 2026-12-23 the maintainer decided each open item of this report and of `backlog-review-2026-12-12.md`, one by one. The answers and their results are in `docs/dev/project-management/plans/next-master.md`. Where that file differs from the lists above, that file is correct. Three lines of pass 3 are out of date: 00235 and the horizontal-rule case of 00207 now have backlog PRDs (00253, 00254), and the three GraphQL call sites of 00236 now have tests (c509ca3).
