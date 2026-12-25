---
default_model: opus
model_tier_rationale: cross-cutting shape change - AppOutput read/delete across CLI, GraphQL, REST, and FFI
catchup: force
---

# Route read and delete through the app contract

**Priority:** P2 · **Roadmap:** Phase 2 (app contract) · **Depends on:** 00172 (closure-message actor, done)

**Maintainer decision (2026-09-05):** solo-developer beta with no production clients. Replace incompatible interfaces directly in the next release containing this PRD; no legacy entrypoints or deprecation window. Update in-repo callers, fixtures, generated bindings, developer migration guidance, CHANGELOG, and the compatibility checklist in the same change.

**Design:** a reviewed design exists at `docs/dev/project-management/designs/00175-route-read-delete-through-contract-v1-design.md`. Its contracts are binding and are repeated under "Contracts" below. Its line numbers predate the 00183 module splits: use the paths in this PRD (re-grounded 2026-12-10).

## Overview

### Problem Statement
The app contract already defines the read and delete commands and their result DTOs, but nothing consumes them — they are dead code:

- `ReadCommand` (`ddb-core/src/app_contract/commands.rs:47`) and `DeleteCommand` (`ddb-core/src/app_contract/commands.rs:68-72`) exist; the doc comment of the delete command states the service "returns a result that includes any broken backlinks created by the deletion, which transports should surface rather than discard."
- The result DTOs `ReadResult` (`ddb-core/src/app_contract/results.rs:31`), `DeleteResult` (`ddb-core/src/app_contract/results.rs:19`) and `BrokenBacklink` (`ddb-core/src/app_contract/results.rs:12`) are defined but have "no in-tree consumer yet by design" (header comment of the same file).
- Every transport instead binds a concrete service method directly, so the delete warning path (broken backlinks) is dropped and read has no uniform shape:
  - FFI `read_doogat` returns a bare String (`ddb-core/src/ffi/driver.rs:101-103`).
  - FFI `delete_doogat` returns unit and discards the backlinks (`ddb-core/src/ffi/driver.rs:135-140`).
  - GraphQL delete returns Boolean and discards the backlinks (`ddb-server/src/schema/mutations/operations.rs:178-189`).
  - REST delete returns 204 and discards them (`ddb-server/src/rest.rs:557-563`).
  - The actor closure for delete drops them (`ddb-server/src/actor/mod.rs:340-362`).
  - Only the CLI prints a warning line (`ddb-cli/src/commands/crud.rs:124-137`, pinned by `tests/e2e/delete_backlinks.rs`), and it renders the bare tuple list, not the contract shape.
- Read and delete also drop the reindex warnings that `ensure_fresh` returns (`ddb-core/src/service/mod.rs:161`).

This leaves the app-contract posture half-built: transports should decode into a command and render the contract output (value plus warnings, `ddb-core/src/app_contract/output.rs:23-27`), surfacing warnings rather than each transport re-deriving read/delete semantics.

The pattern already ships for schema-apply: see `from_output` in `ddb-core/src/ffi/records.rs:341-364`.

### Target Users
Downstream apps (jink) that read and delete doogats across transports and need one consistent result shape plus reliably surfaced delete warnings (broken backlinks) instead of per-transport drift.

### Success Metrics
- `ReadCommand`/`DeleteCommand` flow `transport → DoogatService → AppOutput<ReadResult|DeleteResult>`; the direct method bindings are retired or thinned to decode-and-render shims.
- A delete that breaks a backlink surfaces a `BrokenBacklink` warning on EVERY delete-capable transport (CLI, GraphQL, REST, FFI) — none silently discards it.
- Read returns the same `ReadResult` shape across CLI/GraphQL/REST/FFI.
- The conformance harness (`tests/e2e/conformance/`, built by PRD 00148 — link-ok: that PRD file was GC'd, the harness is live) asserts read + delete parity (shape + warnings) across CLI, GraphQL, and REST.
- Existing behavioral regressions stay covered; response assertions migrate to the new beta contract. GraphQL delete returns a warning-bearing result, REST DELETE returns 200 with its result envelope, and FFI read/delete return records.

### Contracts (exact, from the reviewed design)
- New symbols: `raw_content`, `BROKEN_BACKLINK`, `ReadResultRecord`, `DeleteResultRecord`, `BrokenBacklinkRecord`, `brokenBacklinks`, `sourceId`, `sourcePath`, `DeleteResponse`, `driver_rest`, `integration_read_delete_contract`
- Service: `read` takes a `ReadCommand` and returns the contract output of `ReadResult`; `delete` takes a `DeleteCommand` and returns the contract output of `DeleteResult`. Both attach the reindex warnings from `ensure_fresh`. Grounded 2026-12-12: pooled server readers skip the stale check (`set_skip_stale_check` in ddb-server/src/read_pool.rs), so a GraphQL or REST read carries no reindex warning until 00190 changes that. Assert the reindex warning on read in core unit tests only; no transport test requires one on a server read.
- `ReadResult` gains the field `raw_content` (a String): the exact bytes of the one file read that also produced the parsed doogat. No second read.
- `DeleteCommand` gains the field `message` (an optional String). When it is absent, the commit message is "delete doogat" followed by the id.
- `DeleteResult` keeps the typed list `broken_backlinks`. Each entry also becomes one warning with the stable code `BROKEN_BACKLINK` and the message "SOURCE_ID (SOURCE_PATH) still references the deleted doogat".
- FFI: `read_doogat` returns `ReadResultRecord` (fields: content, warnings) and `delete_doogat` returns `DeleteResultRecord` (fields: broken_backlinks, warnings). `BrokenBacklinkRecord` has the fields source_id and source_path. Warnings reuse `SchemaWarningRecord`.
- GraphQL: the delete mutation returns the non-null object type DeleteResult with the field `brokenBacklinks` (a non-null list of non-null BrokenBacklink). BrokenBacklink has the fields `sourceId` (ID, non-null) and `sourcePath` (String, non-null). Warnings go through the existing extensions channel (`forward_warnings`).
- REST: DELETE returns 200 with a `DeleteResponse` body: a data object that holds the list broken_backlinks, and a warnings list. Keys are snake_case. GET fills the warnings list that is hardcoded empty today.
- CLI: read prints `raw_content` to stdout. Read and delete print warnings to stderr through `write_warnings`. The hand-written backlink loop is removed, so the warning wording changes: update `tests/e2e/delete_backlinks.rs` to the new wording.

## Functional Decomposition

### Capability: Contract-routed read
#### Feature: Read via ReadCommand → AppOutput<ReadResult>
- **Description**: every transport decodes its read request into `ReadCommand` and renders `AppOutput<ReadResult>`.
- **Inputs**: a doogat `id` from the transport request.
- **Outputs**: `AppOutput<ReadResult> { value, warnings }`.
- **Behavior**: the service builds `ReadResult` from the parsed doogat; transports serialize `value` and surface any `warnings` (e.g. a stale-index or parse warning) rather than dropping them.

### Capability: Contract-routed delete
#### Feature: Delete via DeleteCommand → AppOutput<DeleteResult>
- **Description**: every delete-capable transport decodes into `DeleteCommand` and renders `AppOutput<DeleteResult>`, surfacing broken-backlink warnings.
- **Inputs**: a doogat `id` (+ commit message where the transport supplies one).
- **Outputs**: `AppOutput<DeleteResult> { value, warnings }` where `warnings` carries a `BrokenBacklink` entry per dangling reference.
- **Behavior**: the service deletes, computes broken backlinks, and returns them as `AppWarning`s; transports render them. No transport returns a bare `()`/id that discards the warning.

## Structural Decomposition

### Repository Structure

```
ddb-core/src/app_contract/
├── commands.rs                 # DeleteCommand gains message
├── results.rs                  # ReadResult gains raw_content
└── output.rs                   # warning helpers reused by read
ddb-core/src/service/
├── read.rs                     # Maps to: Read via ReadCommand (build ReadResult, attach warnings)
├── delete.rs                   # Maps to: Delete via DeleteCommand (DeleteResult + BROKEN_BACKLINK warnings)
├── delete_tests.rs             # unit tests for the delete verb
└── tests.rs                    # unit tests for the read verb
ddb-core/src/ffi/
├── driver.rs                   # read_doogat/delete_doogat decode into the command, return records
├── records.rs                  # ReadResultRecord, DeleteResultRecord, BrokenBacklinkRecord
└── tests.rs                    # FFI test module registration
ddb-core/src/ffi/tests/
├── structured_crud_tests.rs    # FFI read/delete record tests
└── records_tests.rs            # from_output tests
ddb-core/src/ddb.udl            # UniFFI interface text. Documentation only: the build ignores it (`uniffi::setup_scaffolding!()`). Mirror the records; an edit here cannot repair a binding error
ddb-server/src/
├── rest.rs                     # REST read/delete handlers render the contract output
└── read_pool.rs                # get_doogat returns the contract output
ddb-server/src/actor/
└── mod.rs                      # delete closure returns the contract output
ddb-server/src/actor/tests/
└── events.rs                   # actor delete assertions
ddb-server/src/schema/
├── queries.rs                  # GraphQL read resolver forwards warnings
└── mod.rs                      # registers the two new object types
ddb-server/src/schema/mutations/
├── operations.rs               # GraphQL delete resolver returns DeleteResult
├── types.rs                    # DeleteResult and BrokenBacklink object types
└── mod.rs                      # mutation wiring
ddb-cli/src/commands/
├── crud.rs                     # CLI read/delete render value + warnings
└── query.rs                    # callers of the read path
tests/e2e/
├── main.rs                     # registers the new scenario module
├── integration_read_delete_contract.rs  # NEW: read shape + delete warning scenarios
├── delete_backlinks.rs         # CLI warning wording
├── rest.rs                     # DELETE 204 -> 200 assertions
├── serve.rs                    # delete response assertions
├── integration_write_recovery.rs  # delete response assertions
├── typed_field_mutations.rs    # deleteDoogat selection set
├── subscriptions.rs            # deleteDoogat selection set
└── cross_transport_error.rs    # delete response assertions
tests/e2e/conformance/
├── driver_rest.rs              # NEW: REST conformance driver
├── mod.rs                      # registers driver_rest
├── fixture.rs                  # read/delete step ops
├── cross_driver_crud.rs        # read + delete parity step
├── workflows.rs                # workflow fixtures that delete
├── driver_graphql.rs           # deleteDoogat selection set
└── driver_cli.rs               # CLI warning parsing
tests/swift/Sources/DoogatDB/ddb_core.swift             # regenerated binding
tests/swift/Tests/DoogatDBTests/DoogatDBTests.swift     # callers of read/delete
docs/src/technical/
├── app-contract.md
├── server.md
├── rest-api.md
├── ffi.md
├── conformance-harness.md
├── compatibility-checklist.md
└── invariants.md
docs/dev/project-management/walkthroughs/
└── 00175-read-delete-through-contract.md  # NEW: showboat walkthrough
CHANGELOG.md
```

### Module: service read/delete (ddb-core/src/service/, ddb-core/src/app_contract/)
- **Maps to capability**: Contract-routed read; Contract-routed delete
- **Responsibility**: accept the command, return `AppOutput<ReadResult|DeleteResult>` with warnings.
- **Exports**:
  - `read(ReadCommand) -> AppOutput<ReadResult>`
  - `delete(DeleteCommand) -> AppOutput<DeleteResult>` (broken backlinks as warnings)

### Module: ffi (ddb-core/src/ffi/, ddb-core/src/ddb.udl, tests/swift/)
- **Maps to capability**: Contract-routed read/delete
- **Responsibility**: decode into the command; return a record that embeds warnings (mirror `from_output` in `ddb-core/src/ffi/records.rs:341-364`).
- **Exports**: `read_doogat`/`delete_doogat` returning records with a `warnings` field.

### Module: application adapters and conformance (ddb-server/src/, ddb-cli/src/commands/, tests/e2e/, tests/e2e/conformance/)
- **Maps to capability**: Contract-routed read; Contract-routed delete
- **Responsibility**: decode commands, render complete values/warnings, and add the REST conformance driver with read/delete parity fixtures.
- **Exports**: replacement beta read/delete responses, CLI rendering, and driver_rest.

### Module: docs and walkthrough (docs/src/technical/, docs/dev/project-management/walkthroughs/, CHANGELOG.md)
- **Maps to capability**: Contract-routed read; Contract-routed delete
- **Responsibility**: describe the new response shapes and prove the delete warning end to end.
- **Exports**: updated guidance, CHANGELOG entry, one showboat walkthrough.

## Dependency Graph

### Foundation Layer (Phase 0)
Depends on 00172 (closure actor, done).

- **service read/delete → AppOutput**: the contract-routed service methods; the shared foundation for every transport.

### Core Layer (Phase 1)
- **transport decode/render**: Depends on [service read/delete] - CLI, GraphQL, REST, FFI decode into the command and render `AppOutput`.

### Integration Layer (Phase 2)
- **conformance + tests + docs + walkthrough**: Depends on [transport decode/render].

## Implementation Phases

### Phase 0: Foundation
**Goal**: make the service speak the contract for read/delete.

**Tasks**:
- [ ] Implement `read(ReadCommand) -> AppOutput<ReadResult>` and `delete(DeleteCommand) -> AppOutput<DeleteResult>` (broken backlinks as `AppWarning`s with the code BROKEN_BACKLINK; contracts per the Contracts section) (depends on: none) - Acceptance: unit tests assert `ReadResult` content (parsed doogat and raw_content from one read) and that a delete breaking a backlink yields a `BrokenBacklink` warning while a clean delete yields none.

**Exit Criteria**: the service returns contract shapes with warnings for read + delete.

### Phase 1: Core
**Goal**: route every transport through the command.

**Tasks**:
- [ ] Route CLI + GraphQL + REST read/delete through the command and render all AppOutput warnings; replace GraphQL's Boolean delete with a result object and REST DELETE 204 with 200 and the canonical REST data/warnings envelope; update existing callers and response fixtures (depends on: Phase 0) - Acceptance: read values and broken-backlink warnings survive on each transport; clean deletes have an empty warnings array; the CLI keeps content on stdout and warnings on stderr, with the warning wording from the shared warning writer; no warning-dropping legacy handler remains.
- [ ] Add FFI `read_doogat`/`delete_doogat` records embedding warnings (mirror `from_output`); regenerate the Swift binding under tests/swift/ (depends on: Phase 0) - Acceptance: an FFI test asserts a delete surfaces a `BrokenBacklink` warning; bindings regenerate clean.

**Exit Criteria**: all read/delete-capable transports render the contract shape with warnings.

### Phase 2: Integration
**Goal**: pin parity, cover, document.

**Tasks**:
- [ ] Extend the conformance harness's existing `StepOp::ReadDoogat`/`StepOp::DeleteDoogat` (`tests/e2e/conformance/fixture.rs:59,61`; a CLI↔GraphQL not-found read is already asserted in `tests/e2e/conformance/cross_driver_crud.rs:101-129`) into a read + delete parity step (shape + warnings) across CLI+GraphQL+REST. NOTE: the harness currently ships CLI + GraphQL drivers only. Building its REST driver (driver_rest, mirroring driver_graphql over the REST routes) is IN SCOPE for this task; later PRDs reuse it (depends on: Phase 1) - Acceptance: driver_rest exists and the harness asserts identical `ReadResult` fields and the same broken-backlink warning across the three. Each driver maps its own response to one normalized outcome before the comparison: for read, the doogat id, title, type and body; for delete, the list of broken-backlink source ids; for both, the warning codes that the transport returned. The CLI and GraphQL drivers fill the outcome warnings from the response (today they hardcode an empty list for these two steps).
- [ ] Author the scenarios in the Rust e2e harness (`tests/e2e/`; the shell harness was removed by 00171) — read shape, delete-with-broken-backlink warning — update `docs/src/technical/app-contract.md` + `server.md` + `rest-api.md` + `ffi.md` + `conformance-harness.md` + CHANGELOG, and add a showboat walkthrough for delete-surfaces-warnings under `docs/dev/project-management/walkthroughs/` (depends on: Phase 1) - Acceptance: e2e scenarios green; docs match; walkthrough authored through showboat; CI verification uses `dev/bin/safe-showboat-verify`.

**Exit Criteria**: conformance + scenarios + docs + walkthrough landed.

## Test Strategy

**Validation:** per-task local gates are `cargo build`, `cargo clippy --workspace --all-targets`, and `cargo test-ci`, including colocated unit regressions. `cargo test-ci` runs lib and bin targets only: a test that a task adds or changes under `ddb-server/tests/` or `ddb-core/tests/` is run by name in that task (`cargo test -p ddb-server --test NAME`, the same form for ddb-core). Author required e2e/integration/conformance scenarios and executable walkthroughs; their heavy execution belongs to Tier 2 CI, not the per-task gate. Retain only CLAUDE.md's conditional e2e run for Claude-routed tasks deleting/replacing code paths. Walkthrough creation uses showboat; any verification uses `dev/bin/safe-showboat-verify`, never the project root. This backlog assumes 00171 has completed the shell-to-Rust harness migration.

### Critical Scenarios
- **Happy path**: read an existing doogat via each transport → Expected: identical `ReadResult`; no warnings.
- **Edge case**: delete a doogat with no inbound references → Expected: `DeleteResult` with an empty `warnings` list on every transport.
- **Error case**: delete a doogat that is the target of a reference → Expected: a `BrokenBacklink` warning is surfaced (not discarded) on CLI, GraphQL, REST, and FFI.

## Risks

- **Public beta response replacement**: old Boolean/204/string/unit results cannot carry the contract. Mitigation: replace them directly under the maintainer decision, document exact old/new requests and responses in developer guidance and CHANGELOG, update conformance fixtures, and name the single-commit revert path.
- **FFI signature replacement**: read/delete change from String/unit to records. Regenerate bindings and migrate in-repo callers in this PRD; local bindgen validates signatures and 00194 owns platform compilation.
- **Direct-binding retirement could drop a caller**: some path may still call the old method. Mitigation: grep call sites; thin the old method to a decode-and-delegate shim rather than deleting blindly; apply CLAUDE.md's conditional e2e deletion safety net in Claude-routed sessions (this replaces existing code paths).

## Transport Impact

- **CLI**: Guaranteed — `ddb read`/`ddb delete` decode into the command and print `value` + any broken-backlink warning. `ddb get` makes the same direct `read_doogat` call (`ddb-cli/src/commands/query.rs:99-104`, verified 2026-12-13) and moves to the command with them.
- **GraphQL**: Guaranteed — the read query and delete mutation render `AppOutput`; warnings in the response envelope.
- **REST**: Guaranteed — `GET`/`DELETE` document routes render `AppOutput` with warnings.
- **FFI**: Guaranteed — `read_doogat`/`delete_doogat` return records embedding warnings (mirroring `from_output`).
- **PgWire**: Specialized — read/delete are expressed as SQL `SELECT`/`DELETE`; the typed command is not its surface.
- **NoSQL HTTP**: read Guaranteed as it is today, with no code change in this PRD: the HTTP handler `get_doogat` (`ddb-server/src/nosql_api.rs:36`) already renders the same document shape as REST. Delete Intentionally absent in this PRD: the NoSQL HTTP surface is read-only today (GET routes only: get/scan/backlinks); PRD 00192 adds its write routes.
- **Cross-interface conformance plan**: the PRD 00148 conformance harness runs read + delete across CLI, GraphQL, and REST and asserts identical `ReadResult`/`DeleteResult` shape and the same `BrokenBacklink` warning; an FFI test pins the FFI record's warning; smoke/integration + e2e cover the delete-warning path. jink impact: one consistent read/delete result shape and reliably surfaced delete warnings, deleting jink's per-transport read/delete glue.
