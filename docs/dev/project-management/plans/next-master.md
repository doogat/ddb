# Plan for master

Scope: the whole repository

Follow-up items of two reports, processed with the follow-up skill since 2026-12-13.
Sources: `docs/dev/project-management/audit-results/backlog-review-2026-12-10.md` ("Follow-up pass 3") and `docs/dev/project-management/audit-results/backlog-review-2026-12-12.md`.

## Decided by the maintainer on 2026-12-13, no step left

wip PRD 00186: the loop reviews it as it is. Its build is complete (5 of 5 tasks). Its 8 stale citations stay.
Build records of 00186 (dispatch log, assumptions of tasks 4 and 5): committed, 59b0bbf.
Walkthroughs of 00178 and 00186: renamed to their PRD numbers and committed, dc93b9f. `dev/bin/safe-showboat-verify` passed for both.
Stale contract card: the local card is rewritten with `statectl set-contract-card`. The plugin defect is buvis/agent-plugins#40.
Second session with the name of the backlog review: it works in another repository. No action.
Design decisions of the backlog review: the six product decisions are asked one by one. The five test and process decisions stay as written (00189, 00197, 00199, 00247, and the test fixtures of 00252).
PRD 00188: the Windows Ctrl-C cleanup stays untested and documented.
PRD 00191: the codes are `REMOTE_AUTH_REJECTED` and `REMOTE_SCHEME_NOT_SUPPORTED`, 20eec14.
PRD 00196: SQL writes update the NoSQL mirror, best-effort.

## Open

- [x] Decide: PRD 00250, repair the string default comparison or the writer
  Answer 2026-12-13: repair the comparison, as the PRD says. Stored typedefs do not change. No PRD edit.
- [x] Decide: PRD 00251, title template as two operations and a doubled quote in the SQL statement
  Answer 2026-12-13: keep the PRD as written. Two operations, the doubled quote, and a missing key removes the live template. No PRD edit.
- [x] Decide: PRD 00252, raw ADD UNIQUE and DROP UNIQUE with or without a destructive gate
  Today the PRD documents them as imperative SQL; the destructive gate stays a property of the declarative apply (hold stub 00238).
  Answer 2026-12-13: keep it. Plain documented SQL, no confirmation for a raw drop.
- [x] Decide: PRD 00249 (hold), when and how to re-create it
  Brief: `audit-results/backlog-review-2026-12-12.md`, "Reshapes". The nightly `windows-full` job stays red on five `remote_timeout_tests` until it ships.
  Answer 2026-12-13: quarantine the five tests on Windows now (26c2c45) and write the PRD again after PRD 00191 lands.
- [x] Decide: nine unverified agent claims of the backlog review
  List: `audit-results/backlog-review-2026-12-12.md`, "Non-blocking". Each needs one `rg`.
  Answer 2026-12-13: verify all nine now and correct the PRD text where a claim is true.
  Done 2026-12-22: seven claims are true and two are false. The PRD text is corrected in 13dddd3 (00175, 00187, 00188, 00189, 00190, 00191, 00193, 00194, 00197, hold 00201).
- [x] Decide: hold stubs closed as documented limits (00214, 00215, 00235), and 00231 and 00232 closed without a read lock
  Answer 2026-12-13, 00214: accept the documented limit. No change.
  Answer 2026-12-13, 00215: PRD 00190 owns the re-check. Its docs task updates `invariants.md` I10 gap b.
  Answer 2026-12-13, 00235: write a backlog PRD. The FFI field value gets one form that carries a nested value as JSON text, for read and write.
  Answer 2026-12-13, 00231 and 00232: accept. No lock; a lost mirror write is repaired at the next read (PRD 00192).
- [x] Decide: findings with no owner
  List: `audit-results/backlog-review-2026-12-10.md`, "Follow-up pass 3", "Findings with no owner".
  Answer 2026-12-13, 00207 leftovers: write a backlog PRD for the horizontal-rule case only (anchor the opening `---` to the first non-blank line). The invalid-YAML loser stays a loud stop.
  Answer 2026-12-15, 00213 leftover (no skip warning on SQL, discovery, batch and utility verbs): accept the documented state (`invariants.md`, I5). Hold PRD 00181 stays parked.
  Answer 2026-12-16, 00236 leftover: write three e2e tests now (`updateDoogat`, `batchUpdate`, `createMany` reject an encoded-string `fields` with `VALIDATION_ERROR`).
  Done 2026-12-23: the three tests are in c509ca3 (they passed at once; no defect). The 00207 leftover is backlog PRD 00254, see the step "Run PRD 00254".
- [x] Decide: a discovery document for PRD 00252
  The PRD was written from verified review findings; `/elicit-requirements` did not run.
  Answer 2026-12-22: keep the PRD without a discovery document. No change.
- [x] Decide: checks that did not run in follow-up pass 3
  Fail-first for the tests of 00209 and 00234; a test for the two mirror log lines; `mdbook build`.
  Answer 2026-12-22: prove that the two tests fail against broken product code, and run `mdbook build`. No test for the two log lines.
  Done 2026-12-22: `add_add_collision_resolution_is_independent_of_push_direction` failed with `merge.rs:219` broken, and `update_warns_only_when_it_sets_an_unregistered_type` failed with `update.rs:242` broken. Both changes are reverted. `mdbook build` passed with no warning.
- [x] Decide: prove the e2e CRLF fix on Windows now or with the next scheduled nightly
  `nightly.yml` has `workflow_dispatch`. The proof is the `collision` e2e tests in the `windows-full` log.
  No decision needed, measured 2026-12-16: nightly 49820103437 (26c2c45) ran every Windows binary. The five `collision` e2e tests pass on Windows, so the CRLF fix is verified. ddb-core: 1774 passed, 5 ignored (the quarantine works).
  The same run shows two e2e tests that fail on Windows each night; see the step "Decide: two e2e tests that fail on Windows".
- [x] Apply the reworded message of the hook `reinject_contract_card.py` (waiting for the user: approve two warrant requests)
  The hook is `~/.claude/hooks/reinject_contract_card.py` (buvis dotfiles, not this repo). It reads `contract_card` from the state file under the cwd and does not check that the session runs an autopilot skill.
  Answer 2026-12-22: reword the hook message. The card binds a session that runs an autopilot skill; each other session ignores it. The dotfiles commit goes through warrant.
  Prepared 2026-12-23: patch `~/.claude/docs/dev/tmp/reinject-contract-card-conditional-message.patch` (hook and its test; `git apply --check` passes). The new test fails against the old hook and all six tests pass with the patch.
  The first two requests (5e0f116d, c68edf93) expired on 2026-12-24 before approval. Fresh requests 2026-12-24; the patch still applies (`git apply --check`).
  Approve in this order: `~/bin/warrant approve afdf6d51040fb1cc1071d452f7d6c43c` (apply), then `~/bin/warrant approve 8ad812285dd7fd8d7bd91da0f5d9526b` (commit). Then push the dotfiles repo.
  A request expires. To submit one again, use `~/bin/warrant request --no-wait --cwd /Users/bob --reason "..." --` and then the command:
  Request 1: `git --git-dir=/Users/bob/.buvis --work-tree=/Users/bob apply /Users/bob/.claude/docs/dev/tmp/reinject-contract-card-conditional-message.patch`
  Request 2: `git --git-dir=/Users/bob/.buvis --work-tree=/Users/bob commit -m "fix(hooks): bind the contract card only to a session that runs an autopilot skill" -- .claude/hooks/reinject_contract_card.py .claude/hooks/tests/test_reinject_contract_card.py`
  Done, measured 2026-12-25 10:23: both requests ran with exit 0 (`warrant wait`). The dotfiles commit is d86acd2d (2026-12-25 01:46) and it is pushed (`status -sb` shows no commit ahead).
- [x] Start /run-autopilot for the ddb backlog (waiting for the user)
  Start condition: `git status --short docs/dev/project-management/prds/backlog` prints nothing, and the Decide steps for 00250, 00251 and 00252 are done.
  The loop takes wip 00186 first: build complete, review not run.
  `autoclaude` in the ddb checkout is the unattended form of this step. State checked 2026-12-25: phase `build`, next phase `build`, 5 of 5 tasks done, no pause or park marker, no loop process.
  Run order since 2026-12-24 (maintainer decision, step "Decide: when to cut the release v0.2.8"): 00186, 00175, 00250, 00251, 00252, then the loop reports the backlog as drained.
  Each other backlog PRD has the line `eligibility: git rev-parse -q --verify refs/tags/v0.2.8` (0e39203), so the loop skips it until the tag v0.2.8 exists. After the release, start the loop again for the rest.
- [x] Resume hold PRDs 00175 and 00252: fix each PRD tree, move to backlog (waiting for the user)
  Both stalled 2026-12-25 at the plan gate (`module_drift`): the PRD tree omits files that the work must change.
  Files and resume steps: `autopilot/split-notes/`, one note for each PRD. Then start `autoclaude`.
  Done 2026-12-25: each PRD tree lists the omitted files, and each PRD and design corrects the design errors that the planner found (text in 367cf6a, move to backlog in 0a6b6c9).
  00175: the delete result needs `IntentEmit` and `ReloadSignal` impls; delete must keep the reindex warnings; `ReadPool::get_doogat` has four callers; `building-apps.md` documents the old shapes.
  00252: the rebuild does not fail on a duplicate, it drops a row (`INSERT OR REPLACE`); the design now plans the REST leg when `driver_rest.rs` exists (00175 builds it).
  Check: the gate code (`plan_expansion` in the plugin's `cli/policy.py`) with the task lists of both split notes gives 5 and 4 drift modules for the old PRD text and none for the new text.
  The three design fixes of 00252 that no reviewer had re-checked were read against the code; no new blocker (note in the design review log). No codex re-check ran.
- [x] Start autoclaude for PRDs 00175 and 00252 (waiting for the user)
  Run `autoclaude` in a terminal in the ddb checkout. An agent session cannot start it: the loop needs the setup token and its own sandbox.
  The loop takes 00175, then 00252. Each other backlog PRD waits for the tag v0.2.8 (eligibility gate).
  Start condition: `git status --short docs/dev/project-management/prds/backlog` prints nothing, and no ddb entry is in `~/.claude/autopilot-loops/`.
  If 00175 stalls again, 00252 runs without its REST leg and reports that. Then the REST leg stays open for the release decision.
  Free disk space, measured 2026-12-25 10:24: 44 GB. If a test fails with "database or disk is full", clean the dev profile of the five workspace crates.
  After the loop drains, it runs agoge for about 35 minutes and then commits each changed file under `docs/dev/project-management/`. Do not edit files in this checkout until `wrapper.log` shows the agoge line.
  Checked 2026-12-25 13:08 CET with the code of the installed plugin, read-only: the loop takes 00175, then 00252; 19 PRDs are gated; both get lane full and reuse their design; the plan gate finds no drift.
  Citation check (`ground_prd.py` of the create-prd skill) on both PRDs: 247 rows, 0 failed. The resume edits had added 7 failed rows; fc8482b repairs them. Both PRDs name the known flaky e2e test under Risks (75c02cf).
  No `state.json` exists (the batch drained), so the loop starts a new batch. Phase 0 deletes the old `contract-card.md` ("never un-park 00175") at that start.
  Optional before the start: `kill 88611 91547`. Two `ddb serve` processes of the agoge run of 2026-12-25 still hold ports 38920 and 38930 (measured 13:00 CET).
  Done 2026-12-26: the user started the loop at 10:11 CET. Batch 202612261011 builds PRD 00175 (first commit 74845b1). The two `ddb serve` processes are gone.
- [x] Save the seven PRD drafts of the agoge report
  Why: the agoge report of 2026-12-25 (`audit-results/agoge-2026-12-25.md`) has 3 critical and 9 high findings that no PRD covers. `create-prd` refuses a save while the loop runs.
  Do: check each draft again with `ground_prd.py`, then save it with `/create-prd` to `prds/backlog/` under the next free number (00260 on 2026-12-26, after hold stubs 00258 and 00259). Keep the `eligibility:` line. The drafts are in `docs/dev/tmp/follow-up/`, in this run order:
  `commit-new-documents-only-under-free-ids.md` (finding 1), `merge-typedefs-by-column.md` (2, 12), `bound-sync-and-reindex-cost.md` (3, 16), `keep-or-reject-each-written-field.md` (6, 7, 9, 15),
  `round-trip-body-column-values.md` (11, hold stub 00257), `finish-column-drop-and-rename.md` (13, 21, 22), `stop-unrequested-writes.md` (10, hold stub 00256).
  Check: seven new files in `prds/backlog/`, each with `ground_prd.py` exit 0.
  Order: the drafts are in a gitignored folder of this computer only, so save them before the release work.
  Done 2026-12-26: PRDs 00260 to 00266, in the order above (166623f). The discovery review step was skipped on purpose. PRD 00267 is new: it covers hold stubs 00258 and 00259, both reproduced with the built binary.
  PRDs 00264, 00266 and 00267 close the hold stubs 00257, 00256, and 00258 with 00259.
- [x] Run PRD 00268 quote-frontmatter-text-that-yaml-misreads
  Why: data loss, reproduced 2026-12-28. An edit to a title such as `"Quoted" text` hides the document, and a sync conflict on a document with such a title drops the edits of one device.
  Source: jink `docs/dev/project-management/audit-results/agoge-2026-12-28.md`, "Causes in ddb". Saved in 1c14d32, scope: repo. No discovery document.
  Decided by the maintainer on 2026-12-28: this repair goes into v0.2.8. Its `eligibility:` line is deleted. All other backlog PRDs still wait for the tag v0.2.8.
  Do: `autoclaude` in this repository. No commits here while the loop runs. Push master after the loop.
  Order: before the nightly check, because the nightly must be green on a commit that contains this repair. Do not cut v0.2.8 before this PRD is in `prds/done/`.
- [x] Check that the nightly is green on master
  Nightly 51306610353 (2026-12-23) and 51565850129 (2026-12-24), both on 5b83de5: `macos-full` was cancelled after 15 minutes with no step.
  Annotation: "The job was not acquired by Runner of type hosted even after multiple attempts" and a GitHub notice on macOS arm64 capacity. It is not a ddb defect. On 2026-12-22 the same job waited 10 minutes and then ran.
  Effect: `mark-validated` is skipped, so the nightly stays red and runs again each night.
  Measured 2026-12-25 13:08 CET: nightly 51772077281 (9956580) is red for the same cause. The four other jobs passed (linux-clippy, linux-core, linux-e2e, windows-full). It is run 1 of the "three more runs" below.
  Measured 2026-12-26: nightly 51932541186 (78c0d82, 10:08 UTC) is green with `macos-full`. It does not cover the commits of PRDs 00175 and 00252.
  Test runs 51951804758 and 51968633018 on those commits are red with `NotFound`: a full rebuild recorded a commit that landed during it as indexed. Fixed in ae7e5f4, with a test that failed on the old code.
  Nightly 52094406743 (2026-12-27, 10:23 UTC) is red: one Windows test, `get_doogat_returns_the_stored_file_and_its_parsed_doogat`. All other jobs and Windows tests passed, `macos-full` too.
  Cause: Git for Windows turned CRLF into LF when the test fixture staged its file. ddb is correct. Fixed in 8520752; the failure was reproduced on macOS with `core.autocrlf=true` and is gone with the fix.
  Nightly 52287318039 (2026-12-28, 11:40 UTC) ran on 47ca278, before the fix, so the same test fails again. Its log, read 2026-12-29, shows two more faults.
  Fault 2: three `render_sdl_freshness` tests failed on Windows. `delete .ddb` got OS error 32 (file in use). The same commit passed them on 2026-12-27, so it is a timing fault of the test.
  Cause, read from code: `render_sdl` starts two actor threads that are not joined, so they close the index a moment after it returns. `ddb schema` exits after the call, so the product has no fault.
  Repaired in bf41fec: the test helper retries the delete for 30 s. The nine tests pass on macOS. Proven on Windows 2026-12-29: `windows-full` of nightly 52507765322 passed (63 minutes), with both test repairs.
  Fault 3: `macos-full` got no runner again (cancelled after 15 minutes, the same annotation). It is run 2 of the "three more runs" below.
  To save a day, the user can start one: `gh workflow run Nightly --repo doogat/ddb --ref master`. It replaces the run on the old commit (`cancel-in-progress`). The agent token gets HTTP 403.
  PRD 00268 is done (2026-12-28). The first nightly on the commit "ops(release): publish when the validation was skipped" or later decides. GitHub starts the schedule late (about 10:00 UTC on the last days).
  Since 2026-12-29 the deciding nightly is the first one on bf41fec or later: it has both Windows test repairs.
  If the job gets no runner in three more runs, decide on another runner label for `macos-full` in `.github/workflows/full-validation.yml`. Optional, by the user: `gh run rerun <run id> --repo doogat/ddb --failed` (the agent token cannot start runs).
  Nightly 52507765322 (2026-12-29, 11:09 UTC, on 130cfe9): each job passed but `macos-full`, which got no runner again. It is run 3 of 3.
  Decided 2026-12-29: no other runner label. The new workflow `rerun-without-runner.yml` reruns the failed jobs of a Nightly or Release run when a job got no runner, three times at most.
  Why: an Intel label tests another target than the released one, and no arm64 label is known to have capacity. Not proven: its first run is the next Nightly or Release run with such a job.
  Do, by the user: `gh run rerun 52507765322 --repo doogat/ddb --failed`. It runs `macos-full` again, then `mark-validated` puts the status on 130cfe9. The agent token is refused (tried 2026-12-29).
  The commits after 130cfe9 change only this plan and the new workflow file (`git diff --stat 130cfe9 HEAD`). So a green status on 130cfe9 meets the release condition; the release workflow validates the tag commit again.
  Order: the release needs a validated commit.
  Done 2026-12-29: the user started the rerun. `macos-full` ran 55 minutes and passed (attempt 2), so nightly 52507765322 is green and 130cfe9 has the status `full-validation/passed`.
  The rerun also shows that `gh run rerun --failed` includes a job that was cancelled for no runner. The new workflow ran on the end of the nightly and skipped, as it must for a green run.
- [x] Cut v0.2.8 with dev/bin/release
  Decided by the maintainer on 2026-12-24. Conditions: PRD 00186 is reviewed and done; PRDs 00175, 00250, 00251 and 00252 are done; one nightly is green on the commit to release.
  The release workflow runs the full validation when the commit has no `full-validation/passed` status, so `macos-full` must get a runner (see the step "Check that the nightly is green").
  `dev/bin/release` is the only release path. jink PRD 00033 waits for 00250, 00251 and 00252, so this release unblocks it.
  Known flaky test until PRD 00248 ships: `concurrent_cold_start_creates_bootstrap_the_index_and_lose_no_commit` (Test run 51592298272 on 9b34b3a, 2026-12-24). It can make one validation run red; the next run decides. To run PRD 00248 before the release, delete its `eligibility:` line.
  Measured 2026-12-25 10:25: the same test failed two more Test runs (51755776748 on abc898d, 51757531794 on 81fa0a6; 642 passed, 1 failed). That is 3 of the 9 Test runs since 2026-12-24.
  Measured 2026-12-25 13:08 CET: the Test run on 9956580 passed, so 3 of the 10 completed Test runs since 2026-12-24 failed on this test.
  Measured 2026-12-26: 4 of the 12 completed Test runs since 2026-12-24 failed on this test. The newest is run 51782356592 on fc8482b.
  Measured 2026-12-29: the Test runs on bf41fec (52492918935) and 130cfe9 (52493701519) failed on this test only (690 passed, 1 failed; `error: sql: no such table: _ddb_fts`). The e2e job of nightly 52507765322 passed on 130cfe9.
  State 2026-12-26: 00175, 00186, 00250, 00251 and 00252 are done. A green nightly on the release commit is the open condition.
  Hold stubs 00258 and 00259 (high, index drops a duplicate row) are not release conditions of the 2026-12-24 decision. PRD 00267 covers them after the release.
  The release includes c09df0d: a rename of a column with a UNIQUE constraint left one visible row in the table. Found 2026-12-26 during the check of the two stubs.
  Do: `dev/bin/release patch`. It needs a clean tree and runs the performance thresholds first.
  Checked 2026-12-29 on bf41fec: `dev/bin/release --dry-run patch` gives 0.2.8, and the four threshold tests of the script pass on this host (`nfr01_`, `nfr02_`).
  The version commit changes `CHANGELOG.md`, so the release workflow runs the full validation again, also after a green nightly (`release.yml`, job `validate`).
  If that validation is red (no macOS runner, a flaky test), the tag exists and no release is published. Then the user runs `gh run rerun <run id> --repo doogat/ddb --failed`.
  The release includes 428b6da: the macOS files link OpenSSL statically. Before it, the macOS download started only on a host with Homebrew `openssl@3`. The release job checks the links with `otool -L`.
  After the release and the step "Land the git2 0.22 upgrade": start the loop again (`autoclaude`, by the user). The tag opens the gate of the other backlog PRDs.
  Tag pushed 2026-12-29 14:17 UTC, re-tagged 20:40 UTC at 5c0b4ab (run 52539543198 failed on a Windows index-rebuild race, fixed in f71395c): `dev/bin/release patch` made commit c291d35 ("build(ddb): bump to v0.2.8") and the tag v0.2.8. Release run 52623146890 validates the tag, builds four targets and publishes.
  If that run is red on the flaky test, the user runs `gh run rerun 52623146890 --repo doogat/ddb --failed`. A job with no runner is rerun by `rerun-without-runner.yml`.
  Done 2026-12-29: Release run 52623146890 is green on tag v0.2.8 (re-tagged at the `ops(release)` commit after f71395c and the aarch64 Linux OpenSSL fix). GitHub release v0.2.8 has four targets with checksums.
  Do not start `autoclaude` before 2027-01-03 10:00 (weekly Claude limit, message of session t2d3 on 2026-12-28).
>>> - [ ] Write PRDs for findings 1 to 7 of the product check of 2026-12-28
  Why: 4 critical and 3 high findings, reproduced, and no PRD covers them (`audit-results/agoge-2026-12-28.md`). Documents or edits are lost.
  Do: `/create-prd`. One PRD for 1 and the last step of this plan (raw keys, `date`), one for 2 and 5 (the same loop in `sync_manager/mod.rs`), one each for 3, 4, 6 and 7. Give each the `eligibility:` line of the other PRDs.
  Finding 4 changes the documented merge rule of `docs/src/guide/sync.md`: ask the user for that rule first.
  Order: not before 2027-01-03 10:00 (weekly Claude limit), and before the next start of the loop. Not a condition of v0.2.8: none of the seven is new.
  Compared 2026-12-28 with one script on v0.2.7 (built from the tag) and on the build of PRD 00268: 1, 2, 3, 4 and 6 give the same damage. 7 takes the same time (100 children: 6.1 s and 5.9 s, debug builds; the `/health` stall was not measured on v0.2.7). 5 gives the same result on v0.2.7 and on the build of bf41fec (2026-12-29).
  Security is not tested: the security lane stopped on 2026-12-25 and on 2026-12-28.
- [ ] Land the git2 0.22 upgrade on master (waiting for the release v0.2.8)
  Wait check: `git rev-parse -q --verify refs/tags/v0.2.8`
  Why: git2 0.22.0 is released and fixes RUSTSEC-2026-0706. Found 2026-12-23: the advisory (issued 2026-12-22, unsound, `DiffBinaryFile::data()`) stopped the "Dependency policy" step of the Test workflow, so clippy and the tests did not run in CI for 00b108d. Since e1cb3aa one ignore entry in `deny.toml` covers it.
  Prepared 2026-12-26: branch `feature/upgrade-git2-0-22`, commit 1ce84f0 (pushed). It also deletes the ignore entry. Passed on macOS: clippy 1.89.0 for the workspace, 129 `git_ops` unit tests, 6 tests of `sync_test`. Not run: the full `cargo test-ci`, the e2e tests, `cargo deny` (its database is read-only in the agent sandbox).
  Do: cherry-pick 1ce84f0 to master in a worktree, run `cargo test-ci` and `cargo test -p ddb-e2e`, push master, then delete the branch.
  Check: the Test workflow is green on that commit, with the "Dependency policy" step.
  Order: after v0.2.8, because it moves libgit2 from 1.9.4 to 2.0.0 and ddb does not call the function of the advisory (`diff_paths` in `ddb-core/src/git_ops/read.rs` passes no binary callback). Before the next start of the loop, so that the loop does not build on a moving dependency.
- [ ] Split PRD 00206 (waiting for PRD 00180)
  Wait check: `ls docs/dev/project-management/prds/done/00180-*`
- [ ] Write the jink SET ZONE note (waiting for PRD 00198)
  Wait check: `ls docs/dev/project-management/prds/done/00198-*`
- [ ] Write PRD 00249 again with /create-prd (waiting for PRD 00191)
  Wait check: `ls docs/dev/project-management/prds/done/00191-*`
  Do: the new PRD also removes the six Windows ignore marks with the reason "PRD 00249".
- [ ] Run PRD 00253 ffi-field-value-json-form
  Hold stub 00235. Saved 2026-12-23 (ca935f8), scope: repo. The discovery review step was skipped on purpose.
  Since 2026-12-24 the loop skips this PRD until the tag v0.2.8 exists (eligibility gate, 0e39203).
- [x] Decide: two e2e tests that fail on Windows each night (slow-sync create, NoSQL GET during compact)
  Evidence: nightly 49820103437 and 49372648994, job `windows-full`, e2e binary: 634 passed, 2 failed.
  `integration_sync_decoupling::integration_create_completes_while_slow_sync_runs`: the sync against a stalled remote never ends on Windows (PRD 00249 defect).
  `integration_nosql_during_compact::integration_nosql_get_stays_bounded_while_compact_runs`: NoSQL GETs exceed the 5 s client timeout; no remote is involved; cause unknown.
  Answer 2026-12-20: ignore the first test on Windows with the reason "PRD 00249". For the second, add timing output and start one nightly run by hand, then decide with the data.
  Diagnosis 2026-12-22, macOS, 21 documents: compaction is not the cause (5 ms, no read overlaps it). Each NoSQL read rebuilds the whole mirror (`open_nosql_fresh`), one disk flush per document, and reads run one at a time on the write actor.
  Measured: one read 168 ms, the 20th queued read returns after 3.3 s (test limit 5 s). With one flush per rebuild: 87 ms and 1.8 s.
  Answer 2026-12-22: keep the one-flush repair. PRD 00192 owns the rest (no rebuild on each read) with the numbers and a read-time limit. Start the manual nightly; if the test still fails on Windows, ignore it there with the reason "PRD 00192".
  Done 2026-12-23: the first test is ignored on Windows (c509ca3). The one-flush repair is 5b731ed. PRD 00192 has the numbers, the limit and two tasks (00b108d). The manual start is not possible from the agent session (its token gets HTTP 403 on the dispatch); the scheduled nightly tests the same commit. See the step "Check the nightly".
- [x] Check the nightly on 00b108d or later; mark the NoSQL GET test on Windows if it fails (waiting for the scheduled nightly)
  Read the `windows-full` log of the first Nightly run whose commit is 00b108d or later: `gh run list --repo doogat/ddb --workflow Nightly --limit 3`.
  The test `integration_nosql_get_stays_bounded_while_compact_runs` prints the time of each read. Write the Windows times into PRD 00192 (Problem Statement, the bullet with the measured cost).
  If the test fails there, put the Windows ignore mark with the reason "PRD 00192" on it (maintainer decision 2026-12-22). PRD 00192 already has the task that removes that mark.
  If it passes, change nothing. The six ignore marks with the reason "PRD 00249" must show as ignored, and no other Windows test may fail.
  Done 2026-12-24: nightly 51306610353 and 51565850129 (both 5b83de5), job `windows-full`: success. The NoSQL GET test passes on Windows, so it gets no ignore mark. The six marks with the reason "PRD 00249" show as ignored. No Windows test fails (ddb-core 1776 passed, e2e 638 passed).
  The Windows time of each read is not in the log: cargo hides the output of a test that passes. PRD 00192 records the pass.
- [ ] Run PRD 00254 anchor-frontmatter-opening-delimiter
  Hold stub 00207, the horizontal-rule case only. Saved 2026-12-23 (5ead45e), scope: repo. The discovery review step was skipped on purpose.
  A trial run with the new rule showed that one test changes, the pinned one. The trial change is not in the tree.
  Extended 2026-12-28 (1c14d32): an indented `---` inside a value no longer closes the block. Today such a value loses its end and the fields after it, and the next edit writes that loss to the file.
  Since 2026-12-24 the loop skips this PRD until the tag v0.2.8 exists (eligibility gate, 0e39203).
- [x] Decide: when to cut the release v0.2.8
  The last release is v0.2.7 (2026-07-17). The standing policy is one release for each phase; jink takes ddb from releases only.
  Facts 2026-12-24: master holds the code of wip PRD 00186 (build complete, review not run). PRD 00252 says: ship it before v0.2.8, or keep the CHANGELOG entry of PRD 00184 out of that release.
  No nightly is green on 5b83de5 (see the step "Check that the nightly is green"), so the commit has no `full-validation/passed` status. `dev/bin/release` is the only release path.
  Answer 2026-12-24: the loop reviews 00186, then runs 00250, 00251 and 00252 before the other backlog PRDs; v0.2.8 is cut when a nightly is green.
  Done 2026-12-24: the run order is set with an eligibility gate on 19 backlog PRDs (0e39203). 00175 runs before 00250: the REST conformance leg of 00252 needs its driver. The release is the step "Cut v0.2.8".
- [ ] Run PRD 00255 stop-git-auto-maintenance-in-bundle-import
  Saved 2026-12-24 (ba8ed04), scope: repo. The discovery review step was skipped on purpose. The test repair (clone with `--no-local` in the e2e helper and its FFI twin) is 5b142c7.
  Since 2026-12-24 the loop skips this PRD until the tag v0.2.8 exists (eligibility gate, 0e39203).
  Found 2026-12-24 in nightly 51565850129, job `linux-e2e`: `bundle_import_success_preserves_sibling_and_legacy_refs` failed once. `git clone` of node 2 stopped with "failed to copy file to 'repo/.git/objects/83/c145...': No such file or directory".
  Cause, proved with `GIT_TRACE2_EVENT` on git 2.56.1 (the version of the runner): the `git fetch` in `unbundle_git_objects` (`ddb-core/src/bundle/mod.rs`) starts `git maintenance run --auto --detach`. In 4 of 6 imports of that test it ran `git repack -d -l --cruft --write-midx`, which deletes loose objects while the test copies them.
  Since git 2.54 the default maintenance is the geometric strategy, so the repack runs often. It runs outside the ddb write lock, also during the merge step of the same import.
  Experiment 2026-12-24 (git 2.56.1): with the repository settings `maintenance.autoDetach=false`, `gc.autoDetach=false`, `maintenance.geometric-repack.auto=-1`, `gc.auto=1`, the fetch packs 3 loose objects (3 before, 0 after). With `-c maintenance.auto=false -c gc.auto=0` before `fetch`, or with `--no-auto-maintenance`, 3 stay. `git bundle unbundle` starts no maintenance.
- [ ] Run PRD 00260 commit-new-documents-only-under-free-ids
- [ ] Run PRD 00261 merge-typedefs-by-column
- [ ] Run PRD 00262 bound-sync-and-reindex-cost
- [ ] Run PRD 00263 keep-or-reject-each-written-field
- [ ] Run PRD 00264 round-trip-body-column-values
- [ ] Run PRD 00265 finish-column-drop-and-rename
- [ ] Run PRD 00266 stop-unrequested-writes
- [ ] Run PRD 00267 show-every-row-under-a-unique-constraint
- [ ] Run PRD 00269 search-literal-words-and-or-between-filters
  Why: `node.js`, `C++` and `how-to` give an error, and `OR` between filters gives wrong hits. Same source, same commit. Gated on the tag v0.2.8.
- [ ] Write a PRD for raw frontmatter keys and unquoted date (from the 00268 review)
  `ddb update <id> --set '@x=1'` commits a key that YAML cannot read; the document is then "not found" (`parser/yaml_bridge.rs:142`, `crdt_resolver/frontmatter.rs:444`, `:463`).
  A user column named `date` with `@x` fails, and `# x` is stored as empty (`parser/mod.rs:45`). Records: batch 202612281313 deferred JSON.
  Give it the `eligibility:` line of the other backlog PRDs: the decision of 2026-12-28 put only 00268 into v0.2.8.
