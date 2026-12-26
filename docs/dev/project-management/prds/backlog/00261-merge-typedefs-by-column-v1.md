---
catchup: force
default_model: opus
model_tier_rationale: invented merge rule that must give the same bytes on every device
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Merge type definitions by column

Source: agoge report of 2026-12-25 (docs/dev/project-management/audit-results/agoge-2026-12-25.md), findings 2 (CRITICAL) and 12 (HIGH), both verified. No discovery document: the findings state the problem, the evidence and the fix.
Scope: repo

## Problem

Two devices that change one table offline lose the table at the next sync. Device A adds column x, device B adds column y, sync reports a resolved conflict, and then `no such table`. The merged type definition is corrupt on both devices and `ddb fix` does not repair it. The cause: `yaml_to_map` (`ddb-core/src/crdt_resolver/frontmatter.rs:282`) turns each list item into a string, also when the item is a map. `map_to_yaml` (`ddb-core/src/crdt_resolver/frontmatter.rs:322`) then writes the string back in quotes, so a column definition is text and not a map. Each other list of maps in a document has the same defect. A second case: two devices create the same table offline. Sync keeps two type definitions with one title, and writes accept the columns of only one of them.

## Solution

Keep list items that are maps or lists as YAML values through the merge. Merge the `columns` list of a type definition by column name, attribute by attribute, with a three-way rule. After a merge, join type definitions that have the same title into the one with the lowest ID.

## Requirements

### Must have
- A list item that is a map or a list keeps its structure in the merged document, for each frontmatter key and each document type.
- In a document of type `_typedef`, `columns` merges by `name`: a column that one side added stays, a column that one side dropped and the other side did not change goes, and a change of one attribute on one side stays.
- When both sides changed the same attribute of a column, or both added a column with the same name and different attributes, the existing pick rule decides (`lww_pick`, `ddb-core/src/crdt_resolver/lww.rs:34`). When one side dropped a column that the other side changed, the changed column stays.
- Column order: the order of the merge base, then the added columns by name. The result is the same on both devices, also with the sides exchanged.
- After the merge, type definitions with one title become one: the lowest ID stays, it gets the columns that it does not have, and the other files are removed in the same commit. For a column that both define, the definition of the lowest ID stays.
- The sync result names each joined type definition in a warning.

### Nice to have
- None.

### Out of scope
- The repair of a type definition that an older version already corrupted. Git history holds the good version.

### Transport impact
CLI sync, GraphQL sync, FFI sync and bundle import use the same resolver and the same sweep. The added warning uses the existing warning list of the sync result. REST, PgWire and NoSQL HTTP have no sync verb.

## Implementation

### Module: structured frontmatter merge
- **Location**: `ddb-core/src/crdt_resolver/frontmatter.rs`, `ddb-core/src/crdt_resolver/mod.rs`, `ddb-core/src/crdt_resolver/tests.rs`
- **Responsibility**: structured list items; the column merge for type definitions
- **Exports**: `merge_frontmatter`

### Module: typedef join
- **Location**: `ddb-core/src/consistency/typedef_sweep.rs`, `ddb-core/src/consistency/mod.rs`, `ddb-core/src/sync_manager/mod.rs`
- **Responsibility**: join type definitions with one title after a merge, before the singleton sweep
- **Exports**: `typedef_sweep`
- **New symbols**: `typedef_sweep`

### Module: proof and docs
- **Location**: `tests/e2e/integration_typedef_merge.rs`, `tests/e2e/main.rs`, `docs/src/technical/crdt-resolver.md`, `docs/src/technical/sync.md`, `CHANGELOG.md`
- **Responsibility**: the two-device workflows end to end
- **Exports**: none
- **New symbols**: `integration_two_devices_add_columns_offline`, `integration_two_devices_create_one_table_offline`

### Dependencies
- structured frontmatter merge: No dependencies (foundation)
- typedef join: Depends on [structured frontmatter merge]
- proof and docs: Depends on [typedef join]

## Tasks

### Phase 0: Foundation
- [ ] Keep maps and lists as YAML values in the list merge - Acceptance: a unit test merges a document with a list of maps, one item added on each side; the result parses, and each item is a map. The test fails on the old code. The existing tests for tags stay green without an edit.

### Phase 1: Core
- [ ] Merge `columns` by name (depends on: Phase 0) - Acceptance: unit tests for each rule of "Must have", each one also with the sides exchanged and with equal output.
- [ ] Join type definitions with one title after a merge (depends on: Phase 0) - Acceptance: a unit test with two definitions and overlapping columns gives one file with the union; a second run changes nothing.

### Phase 2: Integration
- [ ] Add the e2e tests `integration_two_devices_add_columns_offline` and `integration_two_devices_create_one_table_offline`; update the docs and the CHANGELOG (depends on: Phase 1) - Acceptance: after sync, INSERT and SELECT with the columns of both devices work on both devices.

## Success Criteria

- Both e2e tests pass, and they fail on the code before this PRD.
- `cargo build`, `cargo clippy --workspace --all-targets` and `cargo test-ci` pass.
