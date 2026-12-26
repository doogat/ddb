---
catchup: force
default_model: opus
model_tier_rationale: invented predicate - which git repository counts as a ddb repository
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Stop two writes that the user did not ask for

Source: agoge report of 2026-12-25 (docs/dev/project-management/audit-results/agoge-2026-12-25.md), finding 10 (HIGH, verified), and hold stub 00256 (docs/dev/project-management/prds/hold/00256-triage-the-read-only-export-writes-to-git-histo-v1.md, reproduced). No discovery document: both sources state the problem and the evidence.
Scope: repo

## Problem

Two commands change data that the user did not ask them to change.

- `ddb fix` changes the first letter of each title to upper case (`detect_title_issues`, `ddb-core/src/consistency/mod.rs:278`). "npm" becomes "Npm", "iPhone notes" becomes "IPhone notes", a query for the exact title finds nothing, and sync sends the change to each device.
- A command in a git repository that is not a ddb repository commits to it. `--repo` has the current folder as default, and `GitRepo::open` (`ddb-core/src/git_ops/repo_core.rs:69`) takes a repository without a version file for an old ddb repository. `migrate_format` (`ddb-core/src/git_ops/repo_core.rs:115`) then commits `.ddb-version`. The read-only `ddb schema sdl` does this too.

## Solution

Remove the title case change. Refuse to open a git repository that has no sign of ddb.

## Requirements

### Must have
- `ddb fix` keeps the case of an existing title. A title that it derives from a file name can still start in upper case.
- Opening a git repository whose HEAD has no `.ddb-version` file and no `ddb/` folder fails with a "not a ddb repository" error that names `ddb init`. It writes nothing: no commit, no staged file, no `.ddb/` folder.
- An old ddb repository without a version file but with a `ddb/` folder still opens and migrates.
- `ddb init` in an existing git repository works as before.

### Nice to have
- None.

### Transport impact
CLI, server start and FFI `open` get the same new error for a folder that is not a ddb repository; it uses the existing not-found code of the error table. No response shape changes. Name both changes in the CHANGELOG.

## Implementation

### Module: consistency
- **Location**: `ddb-core/src/consistency/mod.rs`, `ddb-core/src/consistency/tests.rs`, `ddb-core/src/types/schema.rs`
- **Responsibility**: remove the `TitleCapitalized` fix
- **Exports**: `detect_fixes`

### Module: repository open
- **Location**: `ddb-core/src/git_ops/repo_core.rs`, `ddb-core/src/git_ops/tests.rs`
- **Responsibility**: refuse a repository that is not a ddb repository, before a write
- **Exports**: `GitRepo`

### Module: proof and docs
- **Location**: `tests/e2e/smoke_open_foreign_repo.rs`, `tests/e2e/main.rs`, `docs/src/technical/git-ops.md`, `CHANGELOG.md`
- **Responsibility**: the CLI behavior end to end
- **Exports**: none
- **New symbols**: `smoke_schema_sdl_leaves_a_foreign_repo_unchanged`

### Dependencies
- consistency: No dependencies (foundation)
- repository open: No dependencies (foundation)
- proof and docs: Depends on [consistency, repository open]

## Tasks

### Phase 0: Foundation
- [ ] Remove the title case change, its variant and its tests - Acceptance: a test runs the fixes on a document with the title "npm": no fix, same bytes. `rg TitleCapitalized ddb-core` finds nothing.
- [ ] Refuse a repository that is not a ddb repository - Acceptance: unit tests for a repository with one foreign commit, for one without a commit, and for an old repository with a `ddb/` folder; the first two leave HEAD, the git index and the folder as they were.

### Phase 1: Core
- [ ] Add the e2e test `smoke_schema_sdl_leaves_a_foreign_repo_unchanged`, update the docs and the CHANGELOG, and move hold stub 00256 to `docs/dev/project-management/prds/done/` with a line that names this PRD (depends on: Phase 0) - Acceptance: the command exits with an error, `git log` and `git status` of the foreign repository do not change.

## Success Criteria

- `smoke_schema_sdl_leaves_a_foreign_repo_unchanged` passes, and it fails on the code before this PRD.
- `cargo build`, `cargo clippy --workspace --all-targets` and `cargo test-ci` pass.
