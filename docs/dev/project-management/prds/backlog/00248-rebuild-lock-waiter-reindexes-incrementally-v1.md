---
catchup: force
default_model: opus
model_tier_rationale: concurrency - the rebuild-lock holder must choose incremental reindex without taking its own lock again; catchup forced because 00190 and 00205 change the same file earlier in this backlog
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Rebuild Lock Waiter Reindexes Incrementally

- New symbols: `locked_rebuild_keeps_the_index_when_a_stored_head_exists`, `locked_rebuild_runs_the_full_rebuild_when_the_diff_fails_under_the_lock`, `rebuild_stores_the_head_it_listed`

## Problem

The nightly Linux e2e `concurrent_cold_start_creates_bootstrap_the_index_and_lose_no_commit` (in `tests/e2e/concurrent_writes.rs`) still fails with `sql: no such table: _ddb_fts` (run 48354575005), although PRD 00169 shipped the cross-process rebuild lock. It failed again with the same error on 2026-12-24 in the Test workflow (run 51592298272, commit 9b34b3a, Linux, create process 1 of 8). This PRD supersedes held 00169b, whose Solution 00169 already delivered. Hypothesis from code reading, not yet reproduced: `locked_rebuild` (in `ddb-core/src/indexer/rebuild.rs`) takes `ddb-rebuild.lock`, re-checks integrity and staleness, and runs the full destructive `rebuild` whenever the index is stale. A waiter that gets the lock after a peer finished its rebuild often finds the index stale again, because a third process committed in between. A stored HEAD then exists, so `incremental_reindex` would do, but the waiter drops every table instead. Writers do not hold the rebuild lock, so a peer that writes to `_ddb_fts` during that drop fails. Not data loss (the index is a rebuildable cache), but concurrent cold starts can error.

Code facts (grounded 2026-12-12; lines move, the names are stable):

- `incremental_reindex` falls back to `locked_rebuild` when `diff_paths` fails.
- The rebuild lock is not re-entrant: `acquire_rebuild_lock` opens a new handle and waits up to `REBUILD_LOCK_TIMEOUT` (30 s). A second acquire from the lock holder times out with a conflict error.
- The existing test `rebuild_if_stale_waits_for_the_rebuild_lock_when_diff_paths_fails` (in `ddb-core/src/indexer/tests/mod.rs`) stores a HEAD that `diff_paths` cannot resolve. It reaches `locked_rebuild` with a stored HEAD present.

## Solution

After the lock and the post-lock re-check, `locked_rebuild` runs the destructive full `rebuild` only when the index is corrupt or has no stored HEAD. When the index passes `check_integrity`, is stale, and `stored_head_oid` returns a HEAD, it reindexes incrementally from that HEAD while it holds the lock.

The lock holder never takes the rebuild lock a second time. When the incremental diff fails under the lock, the lock holder runs the full `rebuild` directly. It does not go through the `locked_rebuild` fallback of `incremental_reindex`.

Everything else stays: the lock, the post-lock re-check, the public signatures, and the branches of `rebuild_if_stale`.

## Requirements

### Must have
- `locked_rebuild` never drops tables when the index passes `check_integrity` and has a stored HEAD that `diff_paths` can resolve; it reindexes incrementally instead.
- A corrupt index, or an index with no stored HEAD, still gets the full rebuild under the lock.
- A failed diff under the lock ends in the full `rebuild`, not in a second lock acquire. `rebuild_if_stale_waits_for_the_rebuild_lock_when_diff_paths_fails` stays green and unchanged.
- An in-memory index takes no lock, as today, and follows the same incremental-or-full rule.
- Regression test that fails against the old code once: a healthy, stale index with a sentinel row in `_ddb_meta` keeps the sentinel after `locked_rebuild`.

- `rebuild_inner` reads HEAD before `list_doogats` and stores that value. Today it lists first and reads HEAD last, so a commit that lands during the rebuild is recorded as indexed and its documents stay missing until the next edit. Found 2026-12-26 by code reading after CI run 51951804758 (commit 1639c05) failed both `rest::read_tests` with `NotFound`: the actor rebuilds on startup while the test commits. A HEAD that is too old is safe, because the next `rebuild_if_stale` diffs from it.

### Nice to have
- A trace line when a waiter chooses incremental over full rebuild.

## Implementation

### Module: indexer rebuild
- **Location**: `ddb-core/src/indexer/rebuild.rs`
- **Responsibility**: `locked_rebuild` picks incremental reindex over the full rebuild when the index is healthy and a stored HEAD exists; the lock holder never re-enters the lock
- **Exports**: `locked_rebuild()`, `incremental_reindex()`, `stored_head_oid()` (signatures unchanged)

### Module: tests and docs
- **Location**: `ddb-core/src/indexer/tests/mod.rs`, `docs/src/technical/indexer.md`, `docs/src/technical/invariants.md`, `CHANGELOG.md`
- **Responsibility**: the two unit regressions; the rule in the indexer page and in the I10 text of the invariants page; the CHANGELOG entry
- **Exports**: n/a

### Dependencies
- indexer rebuild: No dependencies (foundation)
- tests and docs: Depends on [indexer rebuild]

## Tasks

### Phase 0: Reproduce
- [ ] Write the sentinel-row unit test `locked_rebuild_keeps_the_index_when_a_stored_head_exists` in ddb-core/src/indexer/tests/mod.rs: build an on-disk index, add a doogat commit so the index is stale, insert a sentinel row into `_ddb_meta`, call `locked_rebuild` - Acceptance: the test asserts that the sentinel row is still present and that the new doogat is indexed; it fails against current code because the sentinel is gone.

### Phase 1: Fix
- [ ] In `locked_rebuild`, after the lock and the integrity check, reindex incrementally when `stored_head_oid` returns a HEAD; when the diff fails under the lock, run the full `rebuild` directly (depends on: Phase 0) - Acceptance: the Phase 0 test passes; `cargo test -p ddb-core --lib rebuild_if_stale_waits_for_the_rebuild_lock_when_diff_paths_fails` passes with the test unchanged; a new test `locked_rebuild_runs_the_full_rebuild_when_the_diff_fails_under_the_lock` (on-disk index, stored HEAD that `diff_paths` cannot resolve) returns `Ok` with a rebuilt index and no lock-timeout error; the existing corrupt-index and no-stored-HEAD tests still see a full rebuild.
- [ ] In `rebuild_inner`, read HEAD before `list_doogats` and store that value at the end (no deps) - Acceptance: a new test `rebuild_stores_the_head_it_listed` in ddb-core/src/indexer/tests/mod.rs uses a `DoogatSource` whose HEAD moves after the listing; it fails against the old code, and after the fix `is_stale` returns true and `rebuild_if_stale` indexes the late document.
- [ ] Smoke check: run `cargo build -p ddb-cli`, then run `cargo test -p ddb-e2e concurrent_cold_start` 20 times, each run as its own command (depends on: the fix) - Acceptance: 0 failures. This check does not discriminate: the race is rare and the old code usually passes too, so the sentinel test is the proof. If a run fails, the task fails: put the failing output in the completion notes and do not guess a second fix.

### Phase 2: Docs
- [ ] Update docs/src/technical/indexer.md and the I10 "Current state" text in docs/src/technical/invariants.md with the rule, and add a CHANGELOG `Fixed` entry (depends on: Phase 1) - Acceptance: both pages state that the rebuild lock holder rebuilds fully only for a corrupt or HEAD-less index and reindexes incrementally otherwise; the CHANGELOG entry names concurrent cold starts.

## Success Criteria

- `cargo test-ci` and `cargo clippy --workspace --all-targets` are clean.
- The sentinel-row test fails once against the old code and passes after.
- Tier 2 evidence, pending after the PRD-end push: the next nightly `linux-e2e` run passes. The loop records this as pending and does not wait for it.

## Transport Impact

No transport changes behavior. The rebuild path sits below `DoogatService`, so CLI, GraphQL, REST, PgWire, FFI and NoSQL HTTP get the fix through one code path. No conformance fixture changes.
