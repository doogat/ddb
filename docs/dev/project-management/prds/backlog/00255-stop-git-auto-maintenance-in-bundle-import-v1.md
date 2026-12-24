---
design: skip
default_model: sonnet
model_tier_rationale: one argument list, given as exact text; two additive tests with a named observable; no existing test changes; the options were measured on git 2.56.1
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Stop the Automatic Git Maintenance That a Bundle Import Starts

Source: `docs/dev/project-management/intake/processed/00255-stop-git-auto-maintenance-in-bundle-import/discovery.md`
Scope: repo

## Overview

### Problem Statement
`unbundle_git_objects` prepares the objects of a bundle with `git bundle unbundle` and `git fetch --no-prune --no-tags` (`ddb-core/src/bundle/mod.rs:217-230`). After a fetch, git starts `git maintenance run --auto` as a detached process. Since git 2.54 the default maintenance is the geometric strategy, and in a repository that has received bundles it often runs `git repack -d -l --cruft --write-midx` (unverified library claim). That process rewrites the packs and deletes loose objects:

- It runs outside the ddb write lock and outside the bundle-import lease, during the merge step of the same import and after `ddb bundle import` has returned.
- It does not obey the ddb maintenance rule. ddb runs maintenance only when the user turned it on, in the foreground, after the write lock is released (`maybe_auto_run`, `ddb-core/src/maintenance.rs:97-121`; `docs/src/technical/git-ops.md`, "Deferred subprocess work").
- A copy of the repository files that starts right after an import can fail, because a file disappears during the copy.

Evidence of 2026-12-24, all on git 2.56.1 (the version of the `ubuntu-26.04` CI runner):

- Nightly 51565850129, job `linux-e2e`: the test `bundle_import_success_preserves_sibling_and_legacy_refs` failed once. Its `git clone` of the importing repository stopped with "failed to copy file to 'repo/.git/objects/83/c145...': No such file or directory".
- A trace of that test with the trace2 event log of git: one `git maintenance run --auto --no-quiet --detach` after each of the six fetches; four of them ran the repack, about 10 ms after the fetch.
- A repository with 3 loose objects and settings that force the maintenance to run in the foreground and to repack: the present fetch leaves 0 loose objects; the fetch with `-c maintenance.auto=false -c gc.auto=0` leaves 3; `git bundle unbundle` alone leaves 3.

The two test helpers that cloned by file copy now pass `--no-local` (commit 5b142c7). They keep it. This PRD removes the cause in the product.

### Target Users
Each app and each operator that imports bundles: a backup or a copy that runs after `ddb bundle import`, and a second process that reads the repository during an import.

### Success Metrics
- A bundle import into a repository whose git settings force the automatic maintenance leaves each loose object file in place. The tests `bundle_import_fetch_starts_no_git_maintenance` and `integration_bundle_import_starts_no_git_maintenance` pass.
- No existing test of the bundle import changes.

## Functional Decomposition

### Capability: Bundle import object preparation
The fetch of a bundle import changes the object store and the refs of its namespace, and starts no other process.

#### Feature: Fetch without automatic maintenance
- **Description**: The `git fetch` of a bundle import runs with the automatic maintenance of git turned off.
- **Inputs**: the path of the git bundle and the namespace, as today.
- **Outputs**: the fetched refs under the namespace, as today. No `git maintenance` and no `git gc` process starts.
- **Behavior**: In `unbundle_git_objects`, the second `run_git` call becomes exactly:

  ```rust
  run_git(
      repo,
      &[
          "-c",
          "maintenance.auto=false",
          "-c",
          "gc.auto=0",
          "fetch",
          "--no-prune",
          "--no-tags",
          bundle,
          refspec.as_str(),
      ],
  )?;
  ```

  The two settings apply to this one command and are not written to the repository. `maintenance.auto=false` stops the `git maintenance run --auto` that a fetch starts; `gc.auto=0` covers a git that runs `git gc --auto` after a fetch and does not know `maintenance.auto` (unverified library claim). A git that does not know a setting ignores it, so the command works on each version; ddb supports a git without the `maintenance` command (`probe_git_maintenance`, `ddb-core/src/maintenance.rs:11-21`). The `git bundle unbundle` call does not change: it starts no maintenance. The doc comment of `unbundle_git_objects` gets one sentence: the fetch starts no automatic maintenance of git, because that process would rewrite the object store outside the write lock. The error text of a failed fetch now names the two settings, because `run_git` prints its arguments; no test and no doc depends on that text.

#### Feature: Proof through both test levels
- **Description**: One unit test and one CLI test fail when the fetch starts the maintenance again.
- **Inputs**: an importing repository whose HEAD commit is a loose object file, with four git settings that force the automatic maintenance to run in the foreground and to repack.
- **Outputs**: the loose object file of that commit still exists after the import.
- **Behavior**: The four settings, written to the git configuration of the importing repository before the import: `maintenance.autoDetach=false`, `gc.autoDetach=false`, `maintenance.geometric-repack.auto=-1`, `gc.auto=1`. The setting on the command line wins over the repository setting, so `gc.auto=1` does not undo the repair. The loose object file of a commit with the hex id `H` is `.git/objects/` + the first two characters of `H` + `/` + the other 38 characters. Each test asserts that this file exists before the import (a check of the fixture) and after the import (the rule). On git 2.54 or later the tests fail with the old arguments; on an older git they pass with and without the repair, and the comment of the unit test says so (unverified library claim).

### Capability: Contract documentation
#### Feature: Docs and changelog
- **Description**: The docs state the rule and the changelog names the behavior change.
- **Inputs**: none.
- **Outputs**: `docs/src/technical/bundle.md`, `docs/src/technical/invariants.md`, `CHANGELOG.md`.
- **Behavior**: In `docs/src/technical/bundle.md`, step 7 of the import names the two settings and says that the fetch starts no automatic maintenance of git. In `docs/src/technical/invariants.md`, the paragraph on the object-preparation step of the bundle import (the one that names `unbundle_git_objects`) gets one sentence: that step starts no automatic maintenance of git, so no detached repack runs outside the write lock (PRD 00255). `CHANGELOG.md` gets one entry under `Changed` with the scope `bundle`: a bundle import no longer lets git start its automatic maintenance in the background; to repack after imports, run `ddb maintenance run`.

## Structural Decomposition

### Repository Structure

```
ddb-core/src/bundle/mod.rs            # Maps to: Fetch without automatic maintenance
ddb-core/src/bundle/tests.rs          # Maps to: Proof through both test levels (unit test)
tests/e2e/integration_bundle.rs       # Maps to: Proof through both test levels (CLI test)
docs/src/technical/bundle.md          # Maps to: Docs and changelog
docs/src/technical/invariants.md      # Maps to: Docs and changelog
CHANGELOG.md                          # Maps to: Docs and changelog
```

### Module: bundle import
- **Maps to capability**: Bundle import object preparation
- **Location**: `ddb-core/src/bundle/mod.rs`, `ddb-core/src/bundle/tests.rs`
- **Responsibility**: fetch the heads of a bundle with no automatic maintenance; pin the rule with a unit test.
- **Exports**: `import_bundle` (signature unchanged).
- **New symbols**: `force_git_auto_maintenance`, `bundle_import_fetch_starts_no_git_maintenance`

### Module: bundle e2e
- **Maps to capability**: Bundle import object preparation
- **Location**: `tests/e2e/integration_bundle.rs`
- **Responsibility**: prove the rule through `ddb bundle import`.
- **Exports**: none.
- **New symbols**: `integration_bundle_import_starts_no_git_maintenance`

### Module: docs
- **Maps to capability**: Contract documentation
- **Location**: `docs/src/technical/bundle.md`, `docs/src/technical/invariants.md`, `CHANGELOG.md`
- **Responsibility**: state the rule and the behavior change.
- **Exports**: none.

## Dependency Graph

### Foundation Layer (Phase 0)
No dependencies - built first.

- **bundle import**: the fetch arguments and the unit test.

### Core Layer (Phase 1)
- **bundle e2e**: Depends on [bundle import]

### Integration Layer (Phase 2)
- **docs**: Depends on [bundle import]

## Implementation Phases

### Phase 0: Foundation
**Goal**: The fetch of a bundle import starts no automatic maintenance of git.

**Tasks**:
- [ ] In `ddb-core/src/bundle/tests.rs`, add the helper `force_git_auto_maintenance(repo: &GitRepo)`, which writes the four settings of the feature "Proof through both test levels" through `repo.repo.config()` as `temp_repo` does for its setting (two boolean values and two integer values), and the test `bundle_import_fetch_starts_no_git_maintenance`. The test builds the two repositories as `full_bundle_import_on_new_repo` does (node 1 with one committed doogat, registered, exported as a full bundle; node 2 from `temp_repo`, registered, with its index). Before the import it takes the id of the HEAD commit of node 2, asserts that the loose object file of that commit exists, and calls the helper for node 2. After `import_bundle` returns `Ok`, it asserts that the same file still exists. Its comment says that the test can fail only on git 2.54 or later. Run the test and record the result against the old arguments. Then change the second `run_git` call of `unbundle_git_objects` in `ddb-core/src/bundle/mod.rs` to the exact text of the feature "Fetch without automatic maintenance" and add the sentence to its doc comment (no deps) - Acceptance: `cargo test -p ddb-core --lib bundle::tests::bundle_import_fetch_starts_no_git_maintenance` passes; `cargo test -p ddb-core --lib bundle::tests` passes; `rg -n "maintenance.auto=false" ddb-core/src/bundle/mod.rs` finds one line; the task notes record the git version (`git --version`) and that the test failed against the old arguments, or that the git is older than 2.54 and the test passed.

**Exit Criteria**: `cargo test -p ddb-core --lib bundle::tests` passes.

### Phase 1: Core
**Goal**: The rule is proven through the CLI.

**Tasks**:
- [ ] In `tests/e2e/integration_bundle.rs`, add `integration_bundle_import_starts_no_git_maintenance`. Node 1 is a `DdbTestRepo::init()` repository: `ddb register-node Node1`, one `ddb create`, then `ddb bundle export --full --output` to a file in a temporary directory. Node 2 is a second `DdbTestRepo::init()` repository: `ddb register-node Node2` and one `ddb create`. The test reads the HEAD commit id of node 2 with `git rev-parse HEAD`, asserts that the loose object file of that commit exists, writes the four settings with four `git config` commands in node 2, runs `ddb bundle import` with the bundle (exit 0, stdout contains `imported`), and asserts that the file still exists (depends on: Phase 0) - Acceptance: after `cargo build -p ddb-cli`, `cargo test -p ddb-e2e integration_bundle_import_starts_no_git_maintenance` passes, and `cargo test -p ddb-e2e bundle` passes.

**Exit Criteria**: The new CLI test and each existing e2e test with `bundle` in its name pass.

### Phase 2: Integration
**Goal**: The rule and the behavior change are documented.

**Tasks**:
- [ ] Update `docs/src/technical/bundle.md`, `docs/src/technical/invariants.md` and `CHANGELOG.md` as the feature "Docs and changelog" says (depends on: Phase 0) - Acceptance: `rg -n "maintenance.auto=false" docs/src/technical/bundle.md` finds step 7; `rg -n "PRD 00255" docs/src/technical/invariants.md` finds the sentence; `rg -n "\*\*bundle\*\*.*automatic maintenance" CHANGELOG.md` finds the entry; `cd docs && mdbook build` succeeds.

**Exit Criteria**: `cargo build`, `cargo clippy --workspace --all-targets` and `cargo test-ci` pass; `master` is pushed. No walkthrough: the PRD adds no command and no endpoint; the CLI test is the proof.

## Test Strategy

### Critical Scenarios
- **Happy path**: a bundle import into a repository with default git settings → Expected: it lands as before; each existing bundle test stays green.
- **Edge case**: the repository settings force the automatic maintenance (`maintenance.geometric-repack.auto=-1`) → Expected: the import still starts none; the loose object file of the old HEAD commit stays.
- **Edge case**: the repository sets `gc.auto=1` → Expected: the `gc.auto=0` of the command wins for the fetch.
- **Error case**: the fetch fails → Expected: the same `Sync` error as today, with the two settings in the command text.

## Risks

- **Packs add up in a repository that only imports bundles**: git no longer merges them after an import. Mitigation: the changelog entry names the command for a manual run; sync and compact still run the ddb maintenance when the user turned it on.
  - The sync calls `maybe_auto_run` at its end (`ddb-core/src/sync_manager/mod.rs:462`).
- **The tests prove nothing on a git older than 2.54**: the forced settings do not make such a git repack each time (unverified library claim). Mitigation: the Linux CI runner has git 2.56.1; the task notes record the git version of the build host.
- **A later git changes what the forced settings do**: the two tests then pass with and without the repair. Mitigation: the `rg` criterion of Phase 0 pins the argument text.
- **The ddb maintenance does not run after an import**: it is documented as "after sync and compact". Mitigation: out of scope by an agent decision of 2026-12-24 that the maintainer can change; the discovery log records it (Q4).

## Transport Impact

- **CLI** (`ddb bundle import`) and **FFI** (`DoogatDriver::import_bundle`): both call the same `import_bundle`, so both get the rule. No request shape and no response shape changes.
- **GraphQL, REST, PgWire, NoSQL HTTP**: no bundle-import endpoint (`docs/src/technical/bundle.md`); no change.
- **Cross-interface conformance plan**: the unit test covers the core that both interfaces share; the CLI test covers the public command. The FFI golden workflow of the bundle import (`bundle_import_ffi_*` in `ddb-core/src/ffi/tests.rs`) stays green and needs no new member, because the FFI adds no code of its own to the fetch.
- **Errors, setup, performance, release**: no new error code. No setup change. An import no longer pays for a background repack; a repository that only imports bundles keeps more packs until the next maintenance. Release note: the `Changed` entry.
