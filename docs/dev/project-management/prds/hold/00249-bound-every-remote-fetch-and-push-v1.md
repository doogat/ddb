---
catchup: skip
design: run
---

# Bound Every Remote Fetch and Push by a Wall-Clock Deadline

Hold note, maintainer decision 2026-12-13: write this PRD again with `/create-prd` after PRD 00191 lands (brief: `docs/dev/project-management/audit-results/backlog-review-2026-12-12.md`, "Reshapes"). Until then the five stall tests in `ddb-core/src/git_ops/remote_timeout_tests.rs` are ignored on Windows, each with the reason "PRD 00249", so that the nightly `windows-full` job can show other failures. The rewrite must remove those five ignore marks and make the tests pass on Windows. Since 2026-12-22 a sixth test has the same mark for the same defect: `integration_create_completes_while_slow_sync_runs` in `tests/e2e/integration_sync_decoupling.rs` (nightly 49820103437: the stalled sync never ends on Windows). The rewrite removes that mark too.

## Problem

The remote timeout shipped for sync covers only one caller on one platform. Triage stubs 00222, 00223, 00224, 00225, 00226, 00228 and 00246 (hold) record the gaps:

- Only the server installs libgit2's idle timeouts, `set_libgit2_remote_timeouts` at `ddb-server/src/lib.rs:105`. CLI and FFI callers of `GitRepo::fetch` and `GitRepo::push` run unbounded.
- `GitRepo::push` at `ddb-core/src/git_ops/remote.rs:70` has no wall-clock deadline and no callbacks. A remote that sends one byte per idle period never aborts a push.
- On Windows, `http(s)://` remotes ignore the idle timeout, so `ddb sync` hangs forever (PRD 00246 stub; CHANGELOG known gap). The nightly Windows job stays red until this ships.
- Two plumbing paths have no test: the fetch deadline callbacks in `remote_callbacks` (`ddb-core/src/git_ops/remote.rs:29`), and the configured `[remote] timeout_secs` reaching `sync_with_timeout` (`ddb-core/src/service/concrete_index.rs:28`).

## Solution

Make the deadline a property of `GitRepo::fetch` and `GitRepo::push` themselves, so every caller on every platform gets it, instead of a process-wide option that one entry point installs. The design phase picks the mechanism and records the reason. Candidates: a bounded worker with a wall-clock wait, installing the libgit2 options inside the core call path, or building libgit2 without WinHTTP on Windows. The chosen mechanism must return `REMOTE_TIMEOUT` within the timeout plus the existing unwind margin and must never leave the repo write lock held or the index half-updated.

## Requirements

### Must have
- `GitRepo::fetch` and `GitRepo::push` return the `REMOTE_TIMEOUT` error within `timeout` plus a bounded margin against a stalled remote, for the CLI and FFI callers, not only the server.
- A trickling remote (one byte per idle period) cannot hold a push past the deadline.
- The four `remote_timeout_tests` stalled-remote tests pass on Windows, so the nightly `windows-full` job turns green.
- A test fails if `remote_callbacks` stops aborting a fetch past its deadline (use a `file://` fetch with `Duration::ZERO`).
- A test fails if the configured `[remote] timeout_secs` stops reaching `sync_with_timeout` (use a 2 s config against a stalled remote and assert `REMOTE_TIMEOUT` well under 30 s).
- The CHANGELOG known-gap line for Windows is replaced by a Fixed entry.

### Nice to have
- The stub 00227 probe test (decoupling of NoSQL GET from a blocked sync) reuses the same stalled remote helper.

## Implementation

### Module: remote deadline
- **Location**: `ddb-core/src/git_ops/remote.rs`
- **Responsibility**: bound fetch and push by one wall-clock deadline on every platform and caller
- **Exports**: `set_libgit2_remote_timeouts()`, `fetch()`, `push()`

### Module: callers
- **Location**: `ddb-server/src/lib.rs`
- **Responsibility**: drop the server-only install if the core call path now installs it; keep `[remote] timeout_secs` plumbing
- **Exports**: n/a

### Module: tests and docs
- **Location**: `ddb-core/src/git_ops/remote_timeout_tests.rs`, `CHANGELOG.md`
- **Responsibility**: stalled, trickling, callback and config tests; CHANGELOG entry
- **Exports**: n/a

### Dependencies
- remote deadline: No dependencies (foundation)
- callers: Depends on [remote deadline]
- tests and docs: Depends on [remote deadline]

## Tasks

### Phase 0: Tests first
- [ ] Add a CLI-path stalled-remote test and a trickling-remote push test in ddb-core/src/git_ops/remote_timeout_tests.rs, with no server startup in the test - both fail against current code
- [ ] Add the `Duration::ZERO` fetch callback test and the 2 s configured-timeout test - the first fails if `remote_callbacks` is removed, the second fails if `sync_with_timeout` ignores its argument

### Phase 1: Deadline
- [ ] Implement the design-phase mechanism in ddb-core/src/git_ops/remote.rs so `fetch` and `push` meet the deadline on Linux, macOS and Windows - Phase 0 tests pass locally; the CI `windows-full` stalled tests pass
- [ ] Remove the server-only install from ddb-server/src/lib.rs if it is now redundant - `cargo test-ci` passes

### Phase 2: Release notes
- [ ] Replace the Windows known-gap line in CHANGELOG.md with a Fixed entry - the line no longer says "still hang"

## Success Criteria

- `cargo test-ci` and `cargo clippy --workspace --all-targets` are clean.
- The next nightly run passes `windows-full`.
- No hold stub among 00222, 00223, 00224, 00225, 00226, 00228 and 00246 stays open without a note naming this PRD.
