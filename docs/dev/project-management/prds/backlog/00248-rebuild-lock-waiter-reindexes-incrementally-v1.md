# Rebuild Lock Waiter Reindexes Incrementally

## Problem

The nightly Linux e2e `concurrent_cold_start_creates_bootstrap_the_index_and_lose_no_commit` (tests/e2e/concurrent_writes.rs:126) still fails with `sql: no such table: _ddb_fts` (run 48354575005), although PRD 00169 shipped the cross-process rebuild lock. This PRD supersedes held 00169b, whose Solution 00169 already delivered. Hypothesis from code reading, not yet reproduced: `locked_rebuild` (ddb-core/src/indexer/rebuild.rs:538) takes `ddb-rebuild.lock`, re-checks integrity and staleness, and runs the full destructive `rebuild` whenever the index is stale. A waiter that gets the lock after a peer finished its rebuild often finds the index stale again, because a third process committed in between. A stored HEAD then exists, so `incremental_reindex` (ddb-core/src/indexer/rebuild.rs:53) would do, but the waiter drops every table instead. Writers do not hold the rebuild lock, so a peer that writes to `_ddb_fts` during that drop fails. Not data loss (the index is a rebuildable cache), but concurrent cold starts can error.

## Solution

After the lock, run the destructive full rebuild only when the index is corrupt or has no stored HEAD. If a stored HEAD exists and the index is only stale, call `incremental_reindex` with that HEAD. Everything else stays: the lock, the post-lock re-check, the public signatures, and the `rebuild_if_stale` branches at ddb-core/src/indexer/rebuild.rs:580.

## Requirements

### Must have
- `locked_rebuild` never drops tables when the index passes `check_integrity` and has a stored HEAD; it reindexes incrementally instead.
- A corrupt index, or an index with no stored HEAD, still gets the full rebuild under the lock.
- The in-memory index (no lock directory) behaves as before.
- Regression test that fails against the old code once: a healthy, stale index with a sentinel row in `_ddb_meta` keeps the sentinel after `locked_rebuild`.
- The concurrent cold-start e2e passes with no warm-up, run 20 times in a row locally with no failure.
- The nightly `linux-e2e` job passes after the push.

### Nice to have
- A trace line when a waiter chooses incremental over full rebuild.

## Implementation

### Module: indexer rebuild
- **Location**: `ddb-core/src/indexer/rebuild.rs`
- **Responsibility**: `locked_rebuild` picks incremental reindex over the full rebuild when the index is healthy and a stored HEAD exists
- **Exports**: `locked_rebuild()`, `incremental_reindex()`, `stored_head_oid()`

### Module: tests
- **Location**: `ddb-core/src/indexer/tests/mod.rs`, `tests/e2e/concurrent_writes.rs`
- **Responsibility**: unit regression for the sentinel row; the existing e2e stays the end-to-end proof
- **Exports**: n/a

### Dependencies
- indexer rebuild: No dependencies (foundation)
- tests: Depends on [indexer rebuild]

## Tasks

### Phase 0: Reproduce
- [ ] Write the sentinel-row unit test in ddb-core/src/indexer/tests/mod.rs: build the index, add a doogat commit so the index is stale, insert a sentinel into `_ddb_meta`, call `locked_rebuild` - the test fails against current code because the sentinel is gone

### Phase 1: Fix
- [ ] In `locked_rebuild`, after the lock and the integrity check, call `incremental_reindex` when `stored_head_oid` returns a HEAD - the Phase 0 test passes; the corrupt-index and no-HEAD tests still see a full rebuild
- [ ] Run the concurrent cold-start e2e 20 times (`cargo test -p ddb-e2e concurrent_cold_start`) - 0 failures; if it still fails, record the new failing step in this PRD and park it, do not guess a second fix

### Phase 2: Docs
- [ ] Update docs/src/technical/indexer.md with the rule: the rebuild lock holder rebuilds fully only for a corrupt or HEAD-less index - the page names the rule

## Success Criteria

- `cargo test-ci` and `cargo clippy --workspace --all-targets` are clean.
- The sentinel-row test fails once against the old code and passes after.
- 20 consecutive local runs of the cold-start e2e pass.
- The next nightly `linux-e2e` run passes.
