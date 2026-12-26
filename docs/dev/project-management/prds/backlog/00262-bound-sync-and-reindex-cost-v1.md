---
catchup: force
default_model: opus
model_tier_rationale: equivalence obligation - the faster paths must give the same sweep and the same index
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Bound the cost of a sync and of a reindex

Source: agoge report of 2026-12-25 (docs/dev/project-management/audit-results/agoge-2026-12-25.md), findings 3 (CRITICAL) and 16 (HIGH), both measured on a debug build. No discovery document: the findings state the problem, the numbers and the fix.
Scope: repo

## Problem

A sync with nothing to sync takes 184 to 209 s at 1,000 typed documents (debug build). The NFR-03 row of `docs/src/technical/performance.md` is already a FAIL.

The cause: `singleton_sweep` (`ddb-core/src/consistency/singleton_sweep.rs:26`) reads and parses each document at each sync. For each typed document it also walks the history with `find_hlc_for_path` (`ddb-core/src/git_ops/read.rs:93`), also when no type is a singleton.

A reindex has a second problem: 1,000 documents take 1.0 s, 5,000 take 17 s and 10,000 take 65 s, but 5,000 documents in 50 folders take 2 s. `read_files_batch` (`ddb-core/src/git_ops/read.rs:52`) looks up each path from the root tree again, so the lookup cost can grow with the size of the folder. That second cause is a hypothesis.

## Solution

Let the sweep read the type definitions first and stop when no type is a singleton. Walk the history only for the types that need a winner. Read the documents of a batch through one walk of the tree.

## Requirements

### Must have
- The sweep returns an empty report without a read of a data document when no type is a singleton.
- With a singleton type, the history walk runs only for documents of a singleton type that has two or more documents.
- The sweep reads type definitions from HEAD, not only from the index: after a merge the index can be older than HEAD.
- `read_files_batch` walks the tree of HEAD once and reads the blobs by their object ID. The order of the results and the error of each path stay as they are.
- The winner, the losers and the commit of a sweep do not change.

### Nice to have
- None.

### Transport impact
None on a request or a response. Each interface that syncs or reads a stale index gets faster.

## Implementation

### Module: singleton sweep
- **Location**: `ddb-core/src/consistency/singleton_sweep.rs`
- **Responsibility**: early return; history walk for candidates only
- **Exports**: `singleton_sweep`

### Module: batch read
- **Location**: `ddb-core/src/git_ops/read.rs`, `ddb-core/src/git_ops/tests.rs`
- **Responsibility**: one tree walk for a batch
- **Exports**: `read_files_batch`

### Module: numbers
- **Location**: `ddb-core/benches/scaling.rs`, `ddb-core/Cargo.toml`, `docs/src/technical/performance.md`, `CHANGELOG.md`
- **Responsibility**: measure sync and reindex at 1,000 and 5,000 documents in a release build
- **Exports**: none

### Dependencies
- singleton sweep: No dependencies (foundation)
- batch read: No dependencies (foundation)
- numbers: Depends on [singleton sweep, batch read]

## Tasks

### Phase 0: Foundation
- [ ] Add the bench in `ddb-core/benches/scaling.rs`: reindex of 1,000 and 5,000 documents in one folder and in 50 folders, and a sync with no change - Acceptance: `cargo bench --bench scaling` prints a time for each case; the numbers of the old code are in the completion notes. When the one-folder case is not slower than the 50-folder case in a release build, the premise of the batch-read task is false: skip that task and report it.

### Phase 1: Core
- [ ] Return early from the sweep and limit the history walk (depends on: Phase 0) - Acceptance: a test with a store that counts calls finds 0 reads of data documents and 0 history walks when no type is a singleton, and history walks only for the documents of a singleton type with two documents. The existing sweep tests stay green without an edit.
- [ ] Read a batch through one tree walk (depends on: Phase 0) - Acceptance: a test compares the results with `read_file` for present, absent, nested and non-UTF-8 files, in the order of the input.

### Phase 2: Integration
- [ ] Write the new release numbers into `docs/src/technical/performance.md` and add the CHANGELOG entry (depends on: Phase 1) - Acceptance: the page gives the command, the date and the numbers before and after; the PASS or FAIL of NFR-03 is the measured one.

## Success Criteria

- The time of the no-change sync does not depend on the number of typed documents through the sweep: the call-count test passes.
- The reindex of 5,000 documents in one folder takes at most 3 times the time of the same documents in 50 folders (`cargo bench --bench scaling`), or the completion notes prove that the premise is false.
- `cargo build`, `cargo clippy --workspace --all-targets` and `cargo test-ci` pass.
