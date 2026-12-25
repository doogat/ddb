# Split note: 00252-harden-unique-together-evolution-v1.md
planned=5 prd_tasks=6 expansion=0.83 reasons=module_drift

## Planner findings (2026-12-25, written by hand)

The size is normal (5 tasks for 6 PRD task lines; the REST task is skipped
because `driver_rest.rs` does not exist). The gate fired because the PRD's
Repository Structure tree omits files the reviewed design must change:

- `ddb-core/src/sql_engine/{mod.rs,transaction.rs}` and `ddl/{rename.rs,drop.rs,alter.rs}`: commit-time re-check and the DDL guards. Without them a transaction can publish a violated constraint.
- `ddb-core/src/service/sql.rs`: `begin_transaction` must refresh the index, and one existing test changes its setup.
- `ddb-core/src/indexer/materialize/{mod.rs,schema_helpers.rs}`: the check reuses the materializer's value function.

The PRD premise is wrong in one place: the rebuild writes with `INSERT OR
REPLACE`, so a duplicate does not fail it. It silently drops a row from the
index. The design is at
`docs/dev/project-management/designs/00252-harden-unique-together-evolution-v1-design.md`.
Its three dispatch-3 blockers are fixed in the text but were not re-reviewed.

To resume: add the files above to the PRD tree (or set `plan_expansion: allow`
and `rework_cap: 3`), then move the PRD from `hold/` to `backlog/`.

## ddb-core/src/indexer/materialize (UNLISTED)

- 2 Check ADD UNIQUE against effective document values: ddb-core/src/indexer/materialize/mod.rs, ddb-core/src/indexer/materialize/schema_helpers.rs

## ddb-core/src/service (UNLISTED)

- 1 Write failing unique_together regression tests: ddb-core/src/service/unique_evolution_tests.rs, ddb-core/src/service/mod.rs
- 2 Check ADD UNIQUE against effective document values: ddb-core/src/service/unique_evolution_tests.rs
- 3 Keep added constraints safe inside transactions: ddb-core/src/service/sql.rs, ddb-core/src/service/unique_evolution_tests.rs

## ddb-core/src/sql_engine (UNLISTED)

- 2 Check ADD UNIQUE against effective document values: ddb-core/src/sql_engine/mod.rs
- 3 Keep added constraints safe inside transactions: ddb-core/src/sql_engine/mod.rs, ddb-core/src/sql_engine/transaction.rs

## ddb-core/src/sql_engine/ddl (UNLISTED)

- 2 Check ADD UNIQUE against effective document values: ddb-core/src/sql_engine/ddl/unique_ops.rs, ddb-core/src/sql_engine/ddl/rename.rs
- 3 Keep added constraints safe inside transactions: ddb-core/src/sql_engine/ddl/unique_ops.rs, ddb-core/src/sql_engine/ddl/rename.rs, ddb-core/src/sql_engine/ddl/drop.rs, ddb-core/src/sql_engine/ddl/alter.rs

## . (listed)

- 5 Document the raw unique statements and the guarantee: CHANGELOG.md

## docs/src/technical (listed)

- 5 Document the raw unique statements and the guarantee: docs/src/technical/schema-apply.md, docs/src/technical/sql-engine.md

## tests/e2e (listed)

- 4 Add CLI smoke for raw ADD UNIQUE rejection: tests/e2e/smoke_sql.rs
