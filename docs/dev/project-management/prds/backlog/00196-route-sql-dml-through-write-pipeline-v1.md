---
catchup: force
default_model: opus
model_tier_rationale: equivalence obligation - the write-plan extraction must be byte-identical for the service verbs
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Route SQL DML through the unified core write pipeline

**Priority:** P2 (leverage; ends a recurring bug class) · **Roadmap:** appended 2026-07-16 · **Depends on:** 00175 (read/delete routing; runs first in this backlog), 00176 (search routing, done), 00177 (FFI CRUD, done), 00178 (structured fields, done) — the contract write plan must exist before DML compiles into it. 00183 (done) already split the DML file into the directory `ddb-core/src/sql_engine/dml/`. (`catchup: force`: earlier PRDs in this backlog touch the same service files, so re-ground the line refs at execution.)

Source: `docs/dev/project-management/audit-results/evolution-assessment-2026-07-16.md` F4 (lens 7, commit-history mining).

## Overview

### Problem Statement

Typed-write semantics (validation, FK/allowed_values, auto-junction sync, materialization, singleton enforcement) are re-implemented per entry path. The SQL DML handlers (INSERT/UPDATE/DELETE) are a parallel pipeline beside the `DoogatService` create/update/delete verbs. History shows the class: the same junction-sync bug was fixed separately on SQL INSERT (commit be086e2), SQL UPDATE (f231e97), service unset (da9846e), and FFI raw (f26beae, 143b58e); "route typed X through unified helper" recurs per transport (6e3f667, 7b002e7). Every new write-semantic feature ships the same bug N times. The contract block (00175-00178, which lands before this PRD) routes *transports* through the core; nothing routes the SQL-engine DML leg through the same write plan. (`prepare_typed_insert_validate` unified validation only; the write/materialize/junction legs still fork.)

Current write legs (re-grounded 2026-12-10; the divergence is real):

- The service write helper calls `nosql_index_doogat` and `materialize_single` (`ddb-core/src/service/write_helpers.rs:36-43`).
- SQL INSERT starts at `handle_insert` (`ddb-core/src/sql_engine/dml/insert.rs:21`).
- SQL INSERT calls `index_doogat`, `insert_materialized_row` and `populate_junction_tables` itself (`ddb-core/src/sql_engine/dml/insert.rs:252-254`).
- SQL INSERT commits with `commit_files` (`ddb-core/src/sql_engine/dml/insert.rs:302-303`).
- SQL UPDATE starts at `handle_update` (`ddb-core/src/sql_engine/dml/update.rs:26`).
- SQL UPDATE calls `index_doogat`, `update_materialized_row` and `sync_junction_tables_for_columns` itself (`ddb-core/src/sql_engine/dml/update.rs:496-524`).
- SQL DELETE starts at `handle_delete` (`ddb-core/src/sql_engine/dml/update.rs:244`).
- SQL DELETE executes in `delete_rows` (`ddb-core/src/sql_engine/delete.rs:31`).
- That function calls `materialize_single` for edited referrers and commits with `commit_batch` (`ddb-core/src/sql_engine/delete.rs:45-97`).
- Delete planning is already shared: the service path and the SQL path call the same cascade planner (`ddb-core/src/cascade_delete.rs:19`). Only the execution forks.
- No SQL DML leg writes the NoSQL mirror. SQL INSERT and SQL UPDATE do not call the shared materialize helper.
- SQL UPDATE commits with `commit_files` inside `handle_update`.
- The service side has no single plan today (grounded 2026-12-12). ddb-core/src/service/write_helpers.rs holds one shared step (`reindex_and_rematerialize`: parse, index, mirror, materialize), used by the update and batch verbs. The create and delete verbs call `materialize_single` and `nosql_index_doogat` directly. So the plan is a consolidation of several call sites, not a move of one existing body.

Decided 2026-12-12 (backlog review), confirmed by the maintainer on 2026-12-13: the shared plan writes the NoSQL mirror for SQL DML too, best-effort, as the service path does. This is the one accepted difference. NoSQL reads already rebuild the mirror on each call, so read results do not change. Any other divergence that the inventory finds keeps the service-path behavior if the existing SQL tests stay green; if they do not, the task stops and writes the divergence in the inventory note.

### Target Users

Platform maintainers (every write-semantic feature currently costs N implementations); downstream apps using SQL over GraphQL/PgWire.

### Success Metrics

- One core write plan (validate → git write → materialize → junctions) executed by BOTH `DoogatService` verbs and `sql_engine` DML handlers.
- A new write-semantic rule added in one place is enforced on service create, SQL INSERT, and SQL UPDATE by construction — pinned by one three-entry test.
- No public behavior change except the decided mirror write (see Problem Statement): existing sql_engine tests and e2e stay green; the DML files shed their duplicated write legs (measurable line-count drop against the baseline in Risks).

## Functional Decomposition

### Capability: One core write plan

#### Feature: Shared write-plan extraction
- **Description**: the shared write sequence (validate → git write → materialize → junctions → singleton enforcement) extracted into one core function/struct consumed by the service verbs.
- **Inputs**: the validated column values / parsed content the service write helpers already produce.
- **Outputs**: the committed doogat + index/materialization side effects, identical to today's service-verb behavior.
- **Behavior**: behavior-preserving consolidation into `ddb-core/src/service/write_helpers.rs` (the plan lives there; no new file): the existing service verbs (create, update, delete, batch) consume the plan; observable behavior is identical, and the existing tests are the oracle.

#### Feature: DML compiles into the plan
- **Description**: the SQL INSERT/UPDATE/DELETE handlers execute their post-validation legs through the shared plan instead of their own copies.
- **Inputs**: parsed SQL statements; SQL-specific pieces (expression evaluation, WHERE resolution, `DEFAULT NEXT` counters) stay in sql_engine and feed plan inputs.
- **Outputs**: the same SQL results (`SqlResult`) as today; the duplicated write legs in the DML files deleted.
- **Behavior**: `handle_insert`/`handle_update`/`handle_delete` build the same plan inputs the service verbs build, then execute the shared plan; transactional DDL buffering (00161) keeps its explicit boundary around the plan's commit step.

### Capability: Divergence inventory

#### Feature: Write-semantics rule × entry-path table
- **Description**: a Phase 0 inventory naming every write-semantic rule and where each entry path enforces it today.
- **Inputs**: the service verb files (create, update, delete, batch), the DML files, `ddb-core/src/sql_engine/delete.rs`, `ddb-core/src/sql_engine/typed_insert.rs`, the FFI paths.
- **Outputs**: a table in the inventory note (path in Repository Structure) of rule → enforcement point per path, divergences highlighted.
- **Behavior**: read-only analysis; the table drives which legs Phase 1/2 unify and proves nothing is silently dropped.

## Structural Decomposition

### Repository Structure

```text
ddb-core/src/service/
├── write_helpers.rs       # Maps to: Shared write-plan extraction (the plan lives here)
├── create.rs              # Maps to: Shared write-plan extraction (consumer)
├── update.rs              # Maps to: Shared write-plan extraction (consumer)
├── delete.rs              # Maps to: Shared write-plan extraction (consumer)
├── batch.rs               # Maps to: Shared write-plan extraction (consumer)
└── tests.rs               # Maps to: three-entry rule test
ddb-core/src/sql_engine/dml/
├── mod.rs                 # Maps to: DML compiles into the plan
├── insert.rs              # Maps to: DML compiles into the plan (INSERT)
├── update.rs              # Maps to: DML compiles into the plan (UPDATE and the DELETE entry point)
├── validate.rs            # Maps to: validation stays here
└── materialize_row.rs     # Maps to: superseded materialize copies
ddb-core/src/sql_engine/delete.rs        # Maps to: DML compiles into the plan (DELETE execution)
ddb-core/src/sql_engine/typed_insert.rs  # Maps to: Divergence inventory (validation chokepoint, unchanged)
ddb-core/src/sql_engine/tests.rs         # Maps to: existing SQL suites stay green
docs/src/technical/
├── sql-engine.md
└── walkthrough.md
docs/src/architecture/modules.md
docs/dev/project-management/audit-results/00196-write-semantics-inventory.md  # NEW: Divergence inventory table
CHANGELOG.md               # only if a test shows a visible behavior change (target: none)
```

### Module: write plan (ddb-core/src/service/write_helpers.rs)
- **Maps to capability**: One core write plan
- **Responsibility**: own the validate→commit→materialize→junction sequence once.
- **Exports**: the plan entry point the service verbs and DML handlers share (exact signature decided in design; no adapter types).

### Module: dml (ddb-core/src/sql_engine/dml/insert.rs, ddb-core/src/sql_engine/dml/update.rs, ddb-core/src/sql_engine/delete.rs)
- **Maps to capability**: One core write plan
- **Responsibility**: SQL parsing/evaluation only; write execution delegated to the plan.
- **Exports**: `handle_insert`/`handle_update`/`handle_delete` — unchanged signatures, thinner bodies.

### Module: service consumers and validation inventory (ddb-core/src/service/create.rs, ddb-core/src/service/update.rs, ddb-core/src/service/delete.rs, ddb-core/src/service/batch.rs; ddb-core/src/sql_engine/typed_insert.rs)
- **Maps to capability**: One core write plan; Divergence inventory
- **Responsibility**: consume the shared plan and preserve each verb's required semantics, including delete backlinks and transaction boundaries.
- **Exports**: existing service verbs and validation helpers; no concrete adapter construction.

## Dependency Graph

### Foundation Layer (Phase 0)
Depends on 00175-00178 (contract block landed).
- **divergence inventory**: names the legs to unify before code moves.

### Core Layer (Phase 1)
- **write-plan extraction**: depends on [inventory] - pure refactor, service verbs consume it.
- **INSERT leg**: depends on [write-plan extraction].

### Integration Layer (Phase 2)
- **UPDATE/DELETE legs + docs**: depends on [INSERT leg].

## Implementation Phases

### Phase 0: Foundation
**Goal**: the divergences are named before code moves.

**Tasks**:
- [ ] Build the write-semantics rule × entry-path inventory table (service create/update/delete/batch, SQL INSERT/UPDATE/DELETE, FFI execute_sql and structured CRUD) with today's enforcement point for each (no deps) - Acceptance: every rule the tests pin has a row; divergences are explicitly listed; the table lives in `docs/dev/project-management/audit-results/00196-write-semantics-inventory.md`. link-ok: this task creates the file.

**Exit Criteria**: inventory complete; Phase 1 scope is a checklist, not archaeology.

### Phase 1: Core
**Goal**: one plan; INSERT rides it.

**Tasks**:
- [ ] Consolidate the shared write plan in the service write helpers (behavior-preserving); route `service/{create,update,delete,batch}` through it (depends on: Phase 0) - Acceptance: existing service tests green with no test edit, including delete-specific backlink/report behavior and transaction boundaries; a body that moves without a change is diffed the 00156 way (byte-equivalent); each call site that the plan replaces is listed in the inventory note with its old order of steps.
- [ ] Route `handle_insert`'s post-validation legs (git write, materialize, junctions, singleton) through the plan; delete the superseded copies in `ddb-core/src/sql_engine/dml/insert.rs` (depends on: extraction) - Acceptance: existing INSERT tests green; a new three-entry test proves one added rule fires on service create AND SQL INSERT; the line count of that file drops below the count it has when the task starts (328 on 2026-12-12; measure with `wc -l` before the first edit and put both numbers in the completion notes).

**Exit Criteria**: INSERT and service writes share one plan; three-entry test green for create+INSERT.

### Phase 2: Integration
**Goal**: UPDATE/DELETE ride it; documented.

**Tasks**:
- [ ] Route `handle_update`/`handle_delete` legs through the plan; delete their superseded copies; extend the three-entry test to SQL UPDATE (depends on: Phase 1) - Acceptance: existing UPDATE/DELETE + transactional-DDL tests green; the three-entry test covers create/INSERT/UPDATE.
- [ ] Update `docs/src/technical/sql-engine.md`, `docs/src/architecture/modules.md` and `docs/src/technical/walkthrough.md`; apply CLAUDE.md's conditional e2e deletion safety net in Claude-routed sessions (deletes/replaces code paths per CLAUDE.md); CHANGELOG only if any behavior changed (target: none) (depends on: Phase 1) - Acceptance: docs match; e2e green.

**Exit Criteria**: Tier 1 + e2e green; duplicated write legs gone.

## Test Strategy

**Validation:** per-task local gates are `cargo build`, `cargo clippy --workspace --all-targets`, and `cargo test-ci`, including colocated unit regressions. `cargo test-ci` runs lib and bin targets only: a test that a task adds or changes under `ddb-server/tests/` or `ddb-core/tests/` is run by name in that task (`cargo test -p ddb-server --test NAME`, the same form for ddb-core). Author required e2e/integration/conformance scenarios and executable walkthroughs; their heavy execution belongs to Tier 2 CI, not the per-task gate. Retain only CLAUDE.md's conditional e2e run for Claude-routed tasks deleting/replacing code paths. Walkthrough creation uses showboat; any verification uses `dev/bin/safe-showboat-verify`, never the project root. This backlog assumes 00171 has completed the shell-to-Rust harness migration.

### Critical Scenarios
- **Happy path**: existing sql_engine INSERT/UPDATE/DELETE suites pass unchanged against the plan-routed handlers.
- **Edge case**: the three-entry rule test — one write-semantic rule added once fires on service create, SQL INSERT, and SQL UPDATE.
- **Error case**: transactional DDL (00161) COMMIT failure inside a plan-routed write → same rollback/cleanup behavior as today (pinned by the existing transaction tests).

## Risks

- **DML size**: baseline 2026-12-12 is 1471 lines across the five files under ddb-core/src/sql_engine/dml/ (mod 102, insert 328, update 554, validate 212, materialize_row 275) plus 116 in ddb-core/src/sql_engine/delete.rs. Earlier PRDs in this backlog can change these numbers; measure again at execution. Mitigation: 00183 (done) already split the file; one handler per task keeps each diff reviewable.
- **Transactional DDL interaction**: the buffer boundary around the plan's commit step must stay explicit. Mitigation: the existing 00161 transaction tests are the oracle; the boundary is named in the plan's design.
- **Hidden semantic differences between the legs**: the Phase 0 inventory exists precisely to surface them before unification; any genuine behavioral divergence found becomes a named decision, not a silent pick.

## Transport Impact

SQL behavior is preserved on GraphQL executeSql, PgWire, CLI ddb query, and FFI execute_sql. REST/NoSQL CRUD consumes the same service plan but has no separate SQL endpoint. Cross-interface conformance plan: existing SQL regressions cover all four SQL-bearing interfaces; the three-entry rule test pins shared enforcement, and delete-specific behavior remains covered.
