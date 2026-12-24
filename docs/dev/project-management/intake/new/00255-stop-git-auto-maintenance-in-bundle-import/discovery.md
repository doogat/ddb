# Discovery: Stop the automatic git maintenance that a bundle import starts

## Classification
Depth: minimal | Date: 2026-12-24

Source: `idea.md` beside this file.

## Problem
`ddb bundle import` prepares the objects of a bundle with two git commands: `git bundle unbundle` and `git fetch --no-prune --no-tags` (`unbundle_git_objects`, `ddb-core/src/bundle/mod.rs`). After a fetch, git starts `git maintenance run --auto` as a detached process. Since git 2.54 the default maintenance is the geometric strategy, and in a repository that has received bundles it often runs `git repack -d -l --cruft --write-midx`. That process rewrites the packs and deletes loose objects. It runs outside the ddb write lock and outside the bundle-import lease, during the merge step of the same import and after the command has returned. ddb has its own maintenance rule: it runs maintenance only when the user turned it on, in the foreground, after the write lock is released (`ddb-core/src/maintenance.rs`, `docs/src/technical/git-ops.md`, "Deferred subprocess work"). The process that the fetch starts does not obey that rule.

One visible effect: a copy of the repository files that starts right after an import can fail, because a file disappears during the copy. The e2e test `bundle_import_success_preserves_sibling_and_legacy_refs` failed for this reason in nightly 51565850129.

## Requirements

### Must have
- The `git fetch` of a bundle import starts no automatic maintenance of git, on each git version that ddb supports.
- The rest of the fetch is unchanged: the same refspec, `--no-prune`, `--no-tags`, the same error text on a failure except for the added options.
- A unit test and one test through the CLI fail when the fetch starts the maintenance again (on git 2.54 or later).
- The docs (`docs/src/technical/bundle.md`, `docs/src/technical/invariants.md`) state the rule, and `CHANGELOG.md` gets a `Changed` entry.

### Out of scope
- A maintenance run by ddb at the end of an import. The ddb auto-maintenance is documented as "after sync and compact" (`ddb-cli/src/main.rs`, the `Maintenance` command). A user who wants a repack after an import runs `ddb maintenance run`.
- The write lock for the unbundle and fetch step (hold PRD 00168 owns it).
- The network sync. It fetches through libgit2, which starts no maintenance.

## Constraints
- ddb supports a git without the `maintenance` command (`probe_git_maintenance` in `ddb-core/src/maintenance.rs` falls back to `git gc --auto`), so the fetch must not use an option that such a git refuses.
- No new error code, no new setting, no new command.

## Codebase Context
- **Relevant code**: `ddb-core/src/bundle/mod.rs` (`unbundle_git_objects`, `run_git`), `ddb-core/src/bundle/tests.rs` (`temp_repo`, `full_bundle_import_on_new_repo`), `tests/e2e/integration_bundle.rs`.
- **Conventions**: unit tests of the bundle module live in `ddb-core/src/bundle/tests.rs`; e2e scenarios with the `ddb` binary use `DdbTestRepo` from `tests/e2e/common.rs`.
- **Integration points**: one argument list in `unbundle_git_objects`. The CLI (`ddb bundle import`) and the FFI (`DoogatDriver::import_bundle`) call the same `import_bundle`.

## Success Criteria
- After a bundle import into a repository whose git settings force the automatic maintenance to run and to repack, each loose object file that existed before the import still exists.
- `rg -n "maintenance.auto=false" ddb-core/src/bundle/mod.rs` finds the fetch.

## Risks
- **Packs add up in a repository that only imports bundles**: git no longer merges them after an import. Mitigation: the `Changed` entry names `ddb maintenance run`; sync, compact and the write threshold still run the ddb maintenance when it is on.
- **The test proves nothing on an old git**: before git 2.54 the forced settings do not make the maintenance repack each time, so the test passes with and without the repair. Mitigation: the Linux CI runner has git 2.56.1; the test comment says so.

## Open Questions
- None.

## Discovery Log

No question was asked. The cause and each answer come from measurements of 2026-12-24 on git 2.56.1, the version of the CI runner (`ubuntu-26.04`).

### Q1: Which process deleted the object file during the clone of the test?
**Answer** (measured): a trace of the test with `GIT_TRACE2_EVENT` shows six `git maintenance run --auto --no-quiet --detach` processes, one after each `git fetch` of an import. Four of them ran `git repack -d -l --cruft --cruft-expiration=2.weeks.ago --write-midx`, about 10 ms after the fetch. ddb starts no other process that deletes objects in that test.

### Q2: Which option stops it?
**Answer** (measured): a repository with 3 loose objects and the settings `maintenance.autoDetach=false`, `gc.autoDetach=false`, `maintenance.geometric-repack.auto=-1`, `gc.auto=1`. Old command: 3 loose objects before the fetch, 0 after. With `-c maintenance.auto=false -c gc.auto=0` before `fetch`: 3 after. With `--no-auto-maintenance` after `fetch`: 3 after. `git bundle unbundle` alone: 3 after, so it starts no maintenance.

### Q3: Which of the two forms does ddb use?
**Answer** (agent decision, reversible): the two `-c` settings. A git that does not know a setting ignores it, so the command works on each version; `gc.auto=0` covers a git that runs `git gc --auto` after a fetch and has no `maintenance.auto`. An old git refuses an option that it does not know, and ddb supports a git without the `maintenance` command.

### Q4: Does an import run the ddb maintenance in place of it?
**Answer** (agent decision, reversible): no. The CLI documents the ddb auto-maintenance as "after sync and compact". An import with the ddb maintenance turned on gets its repack at the next sync, compact or write threshold, or from `ddb maintenance run`.

### Q5: Do the two test helpers keep `--no-local`?
**Answer** (inferred): yes. The option is correct with and without this repair, and it keeps the tests independent of what another tool does in the repository.
