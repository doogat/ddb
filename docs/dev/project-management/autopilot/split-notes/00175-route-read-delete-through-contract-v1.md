# Split note: 00175-route-read-delete-through-contract-v1.md
planned=9 prd_tasks=5 expansion=1.80 reasons=module_drift

## Planner findings (2026-12-25, written by hand)

The size is normal (9 tasks for 5 PRD task lines). The gate fired because the
PRD's Repository Structure tree omits files that the work must change:

- `ddb-server/src/actor/event.rs` and `actor/reload_signal.rs`: `ActorHandle::call<R>` needs `IntentEmit` and `ReloadSignal` for `AppOutput<DeleteResult>`. The design says no new impl is needed; that is wrong.
- `ddb-server/src/schema/base_types/schema_object.rs`: two more callers of `ReadPool::get_doogat` (lines 115 and 237).
- `docs/src/guide/building-apps.md`: documents the old delete and read shapes (lines 183, 227, 442, 568-585, 628).
- Optional, not proven necessary: `ddb-core/src/ffi/mod.rs`, `ddb-server/src/schema/tests.rs`, `ddb-core/src/app_contract/mod.rs`, `ddb-core/src/service/mock_index_tests.rs`, `docs/src/technical/walkthrough.md`, the conformance `driver_*_test.rs` files.

Other points for the next plan:

- The design sample of `delete` drops the reindex warnings of `ensure_fresh`; the PRD contract requires them. Take them from the first `ensure_fresh` call.
- A typedef that generates the type name `DeleteResult` or `BrokenBacklink` can replace the new fixed GraphQL type. By reading, `SyncResult` and `SchemaApplyReport` have the same exposure today; not tested.

To resume: add the omitted files to the PRD tree (or set `plan_expansion: allow`
and `rework_cap: 3`), then move the PRD from `hold/` to `backlog/`.

## ddb-core/src/ffi (UNLISTED)

- 2 FFI: read_doogat and delete_doogat return records with warnings; regenerate Swift binding: ddb-core/src/ffi/driver.rs, ddb-core/src/ffi/records.rs, ddb-core/src/ffi/mod.rs, ddb-core/src/ffi/tests.rs

## ddb-server/src/actor (UNLISTED)

- 4 Server: delete returns DeleteResult on the actor, GraphQL and REST: ddb-server/src/actor/mod.rs, ddb-server/src/actor/event.rs, ddb-server/src/actor/reload_signal.rs

## ddb-server/src/schema (UNLISTED)

- 4 Server: delete returns DeleteResult on the actor, GraphQL and REST: ddb-server/src/schema/mod.rs, ddb-server/src/schema/tests.rs
- 5 Server: single-doogat read returns ReadResult on ReadPool, GraphQL and REST: ddb-server/src/schema/queries.rs

## ddb-server/src/schema/base_types (UNLISTED)

- 5 Server: single-doogat read returns ReadResult on ReadPool, GraphQL and REST: ddb-server/src/schema/base_types/schema_object.rs

## docs/src/guide (UNLISTED)

- 8 Docs: read and delete contract shapes and migration guidance: docs/src/guide/building-apps.md

## . (listed)

- 2 FFI: read_doogat and delete_doogat return records with warnings; regenerate Swift binding: CHANGELOG.md
- 3 CLI: read, get and delete render the contract output: CHANGELOG.md
- 4 Server: delete returns DeleteResult on the actor, GraphQL and REST: CHANGELOG.md

## ddb-cli/src/commands (listed)

- 3 CLI: read, get and delete render the contract output: ddb-cli/src/commands/crud.rs, ddb-cli/src/commands/query.rs

## ddb-core/src (listed)

- 2 FFI: read_doogat and delete_doogat return records with warnings; regenerate Swift binding: ddb-core/src/ddb.udl

## ddb-core/src/app_contract (listed)

- 1 Core: contract-routed service read and delete with warnings: ddb-core/src/app_contract/commands.rs, ddb-core/src/app_contract/results.rs, ddb-core/src/app_contract/mod.rs

## ddb-core/src/ffi/tests (listed)

- 2 FFI: read_doogat and delete_doogat return records with warnings; regenerate Swift binding: ddb-core/src/ffi/tests/structured_crud_tests.rs, ddb-core/src/ffi/tests/records_tests.rs

## ddb-core/src/service (listed)

- 1 Core: contract-routed service read and delete with warnings: ddb-core/src/service/read.rs, ddb-core/src/service/delete.rs, ddb-core/src/service/delete_tests.rs, ddb-core/src/service/mock_index_tests.rs

## ddb-server/src (listed)

- 4 Server: delete returns DeleteResult on the actor, GraphQL and REST: ddb-server/src/rest.rs
- 5 Server: single-doogat read returns ReadResult on ReadPool, GraphQL and REST: ddb-server/src/read_pool.rs, ddb-server/src/rest.rs

## ddb-server/src/actor/tests (listed)

- 4 Server: delete returns DeleteResult on the actor, GraphQL and REST: ddb-server/src/actor/tests/events.rs

## ddb-server/src/schema/mutations (listed)

- 4 Server: delete returns DeleteResult on the actor, GraphQL and REST: ddb-server/src/schema/mutations/operations.rs, ddb-server/src/schema/mutations/types.rs, ddb-server/src/schema/mutations/mod.rs

## docs/dev/project-management/walkthroughs (listed)

- 9 Walkthrough: delete surfaces broken-backlink warnings: docs/dev/project-management/walkthroughs/00175-read-delete-through-contract.md

## docs/src/technical (listed)

- 8 Docs: read and delete contract shapes and migration guidance: docs/src/technical/app-contract.md, docs/src/technical/server.md, docs/src/technical/rest-api.md, docs/src/technical/ffi.md, docs/src/technical/conformance-harness.md, docs/src/technical/compatibility-checklist.md, docs/src/technical/invariants.md, docs/src/technical/walkthrough.md

## tests/e2e (listed)

- 3 CLI: read, get and delete render the contract output: tests/e2e/delete_backlinks.rs
- 4 Server: delete returns DeleteResult on the actor, GraphQL and REST: tests/e2e/rest.rs, tests/e2e/serve.rs, tests/e2e/integration_write_recovery.rs, tests/e2e/typed_field_mutations.rs, tests/e2e/subscriptions.rs, tests/e2e/cross_transport_error.rs
- 7 E2E: read shape and delete warning scenarios across transports: tests/e2e/integration_read_delete_contract.rs, tests/e2e/main.rs

## tests/e2e/conformance (listed)

- 4 Server: delete returns DeleteResult on the actor, GraphQL and REST: tests/e2e/conformance/driver_graphql.rs
- 6 Conformance: REST driver and normalized read and delete outcomes: tests/e2e/conformance/driver_rest.rs, tests/e2e/conformance/driver_graphql.rs, tests/e2e/conformance/driver_cli.rs, tests/e2e/conformance/driver_graphql_test.rs, tests/e2e/conformance/driver_cli_test.rs, tests/e2e/conformance/mod.rs, tests/e2e/conformance/fixture.rs, tests/e2e/conformance/workflows.rs, tests/e2e/conformance/cross_driver_crud.rs

## tests/swift/Sources/DoogatDB (listed)

- 2 FFI: read_doogat and delete_doogat return records with warnings; regenerate Swift binding: tests/swift/Sources/DoogatDB/ddb_core.swift

## tests/swift/Tests/DoogatDBTests (listed)

- 2 FFI: read_doogat and delete_doogat return records with warnings; regenerate Swift binding: tests/swift/Tests/DoogatDBTests/DoogatDBTests.swift
