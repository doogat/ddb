---
catchup: force
default_model: opus
model_tier_rationale: concurrency - the outcome depends on the interleaving of two writer processes
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Commit a new document only under a free ID

Source: agoge report of 2026-12-25 (docs/dev/project-management/audit-results/agoge-2026-12-25.md), finding 1 (CRITICAL, verified). No discovery document: the finding states the problem, the evidence and the fix.
Scope: repo

## Problem

Two processes that create a document in the same second get the same 14-digit ID. Both report success, and the later commit overwrites the earlier document. In the agoge run, 5 pairs of parallel `ddb create` left 5 files for 10 commits, and a CLI create replaced a REST create in 5 of 6 rounds. The cause is the order of the steps. `unique_id` (`ddb-core/src/service/write_helpers.rs:244`) reads the taken IDs before the write lock is held. `generate_unique_id` (`ddb-core/src/parser/mod.rs:311`) remembers the last ID of its own process only. The commit then takes the lock and writes the path without a check. PRD 00164 unified where the taken IDs come from; it did not make the check and the commit one step. The same window lets two creates pass the UNIQUE check of a type, because only a SINGLETON type runs its create in one immediate transaction.

## Solution

Check the new IDs again inside the write lock, against the HEAD that the commit builds on. When an ID is taken, release the lock, mint again and retry. Run a create into a type with `unique_together` groups in the same immediate transaction as a SINGLETON create, as the update path does since FT-1.

## Requirements

### Must have
- One function commits new documents: inside the write lock it reads HEAD, returns "taken" when a file stem below `ddb/` equals one of the new IDs, and else commits.
- All paths that mint an ID use it: service create, batch create, raw create without an ID, bundled type install, SQL INSERT, CREATE TABLE, and the COMMIT of a SQL transaction for the documents that the transaction created.
- A taken ID leads to a new ID, never to an error for the user, in the paths that commit at once. The number of tries is limited to 5; then the create fails with a conflict error.
- The COMMIT of a SQL transaction fails with a conflict error and writes nothing when an ID was taken meanwhile. The statements already used the ID, so a silent change is not possible.
- Two parallel creates with the same UNIQUE value: one succeeds, the other gets `UNIQUE_VIOLATION`.
- The lock order stays SQLite first, git lock innermost. No sleep happens while the git lock is held.

### Nice to have
- None.

### Transport impact
CLI, GraphQL, REST, FFI and PgWire writes all reach the changed core paths. No request or response shape changes. NoSQL HTTP has no create today.

## Implementation

### Module: git_ops new-document commit
- **Location**: `ddb-core/src/git_ops/repo_core.rs`, `ddb-core/src/git_ops/trait_impls.rs`, `ddb-core/src/traits.rs`
- **Responsibility**: check and commit in one hold of the write lock
- **Exports**: `commit_new_documents`
- **New symbols**: `commit_new_documents`

### Module: create paths
- **Location**: `ddb-core/src/service/create.rs`, `ddb-core/src/service/batch.rs`, `ddb-core/src/service/discovery.rs`, `ddb-core/src/service/write_helpers.rs`, `ddb-core/src/service/tests.rs`
- **Responsibility**: mint, build, commit; repeat on a taken ID; open the immediate transaction for a type with `unique_together`
- **Exports**: unchanged verbs

### Module: SQL create paths
- **Location**: `ddb-core/src/sql_engine/dml/insert.rs`, `ddb-core/src/sql_engine/ddl/create.rs`, `ddb-core/src/sql_engine/transaction.rs`, `ddb-core/src/sql_engine/mod.rs`, `ddb-core/src/sql_engine/tests.rs`
- **Responsibility**: the same for INSERT, CREATE TABLE and COMMIT
- **Exports**: unchanged handlers

### Module: proof and docs
- **Location**: `tests/e2e/concurrent_writes.rs`, `docs/src/technical/invariants.md`, `CHANGELOG.md`
- **Responsibility**: a two-process test; the text of invariant I3
- **Exports**: none
- **New symbols**: `parallel_creates_in_one_second_keep_both_documents`

### Dependencies
- git_ops new-document commit: No dependencies (foundation)
- create paths: Depends on [git_ops new-document commit]
- SQL create paths: Depends on [git_ops new-document commit]
- proof and docs: Depends on [create paths, SQL create paths]

## Tasks

### Phase 0: Foundation
- [ ] Add the new-document commit to `ddb-core/src/git_ops/repo_core.rs` and to the git trait - Acceptance: a unit test commits an ID, then asks for the same ID in another folder: the result is "taken", HEAD does not move, and no file is written.

### Phase 1: Core
- [ ] Use it in the service create paths with the retry (depends on: Phase 0) - Acceptance: a unit test commits a rival document between the mint and the commit; both documents exist after the call, with different IDs. The test fails on the old code.
- [ ] Open the immediate transaction for creates into a type with `unique_together` (depends on: Phase 0) - Acceptance: two service handles on one repository create the same UNIQUE value; exactly one gets `UNIQUE_VIOLATION` and one file holds the value.
- [ ] Use it in SQL INSERT, CREATE TABLE and COMMIT (depends on: Phase 0) - Acceptance: a unit test for INSERT as above, and one where a rival takes the ID before COMMIT: COMMIT returns a conflict error and HEAD does not move.

### Phase 2: Integration
- [ ] Add the e2e test `parallel_creates_in_one_second_keep_both_documents`, which starts two `ddb create` processes 5 times; correct I3 in `docs/src/technical/invariants.md`; add the CHANGELOG entry (depends on: Phase 1) - Acceptance: the test finds 10 files for 10 successful creates.

## Success Criteria

- `parallel_creates_in_one_second_keep_both_documents` passes, and it fails on the code before this PRD.
- `cargo build`, `cargo clippy --workspace --all-targets` and `cargo test-ci` pass.
