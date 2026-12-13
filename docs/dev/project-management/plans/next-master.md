# Plan for master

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
>>> - [ ] Decide: PRD 00249 (hold), when and how to re-create it
  Brief: `audit-results/backlog-review-2026-12-12.md`, "Reshapes". The nightly `windows-full` job stays red on five `remote_timeout_tests` until it ships.
- [ ] Decide: nine unverified agent claims of the backlog review
  List: `audit-results/backlog-review-2026-12-12.md`, "Non-blocking". Each needs one `rg`.
- [ ] Decide: hold stubs closed as documented limits (00214, 00215, 00235), and 00231 and 00232 closed without a read lock
- [ ] Decide: findings with no owner
  List: `audit-results/backlog-review-2026-12-10.md`, "Follow-up pass 3", "Findings with no owner".
- [ ] Decide: a discovery document for PRD 00252
  The PRD was written from verified review findings; `/elicit-requirements` did not run.
- [ ] Decide: checks that did not run in follow-up pass 3
  Fail-first for the tests of 00209 and 00234; a test for the two mirror log lines; `mdbook build`.
- [ ] Decide: prove the e2e CRLF fix on Windows now or with the next scheduled nightly
  `nightly.yml` has `workflow_dispatch`. The proof is the `collision` e2e tests in the `windows-full` log.
- [ ] Decide: the personal hook `reinject_contract_card.py` prints the card into each session of the repo
  The hook is `~/.claude/hooks/reinject_contract_card.py` (buvis dotfiles, not this repo). It reads `contract_card` from the state file under the cwd and does not check that the session runs an autopilot skill.
- [ ] Start /run-autopilot for the ddb backlog (waiting for the user)
  Start condition: `git status --short docs/dev/project-management/prds/backlog` prints nothing, and the Decide steps for 00250, 00251 and 00252 are done.
  The loop takes wip 00186 first: build complete, review not run.
- [ ] Split PRD 00206 (waiting for PRD 00180 to ship)
- [ ] Write the jink SET ZONE note (waiting for PRD 00198 to ship)
