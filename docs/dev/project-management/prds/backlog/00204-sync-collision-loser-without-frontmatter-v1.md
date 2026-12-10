---
catchup: force
design: skip
default_model: sonnet
model_tier_rationale: renderers, tests and docs only; the core fold is on master and a gate-passing candidate patch for this scope exists. catchup forced because earlier PRDs in this backlog touch the same sync render.
---

# Unwedge sync when a collision loser has no frontmatter (render and document the fold)

**Priority:** P1 · **Roadmap:** deferred-ledger tail (assessment 2026-09-06) · **Depends on:** none. Order notes: 00191 and 00197 run earlier in this backlog and touch the same surfaces; see "Order notes" below.

(`design: skip`: the reviewed card and the candidate patch below pin every contract; a design doc adds only ceremony.)

- New symbols: `print_kept_verbatim`, `collisionLosersKeptVerbatim`, `oldId`, `oldPath`, `newPath`, `build_collision_loser_kept_verbatim_type`, `collision_loser_kept_verbatim_type`, `sync_result_exposes_collision_losers_kept_verbatim`, `add_add_collision_with_frontmatterless_loser_converges_in_one_sync`, `graphql_sync_reports_the_same_kept_verbatim_record_as_the_cli`, `bundle_import_prints_kept_verbatim_losers`, `commit_raw`

## Overview

### Problem Statement

An add-add collision whose losing content has no YAML frontmatter used to wedge sync forever. The core fix is on master: the loser is kept verbatim (its bytes land unchanged at the id path derived from its content, in the same merge commit as the winner) and the core sync report lists it.

What is still missing is every user-visible surface. The event is in the core report, but no transport shows it, no interface-level test pins it, and the docs still state the old rule.

**Decision (maintainer, 2026-09-06, settled — do not re-open):** the byte-unchanged fold applies when, and only when, the losing content has no parseable frontmatter block. Any other rewrite failure still aborts the whole merge.

### Already on master (do not rebuild)

- Phases 0 and 1 of the original PRD landed as commit d7867d2 (fast-track item FT-8a; review record `docs/dev/project-management/reviews/FT-8a-fast-track-review.md`).
- The core field exists: `collision_losers_kept_verbatim` (`ddb-core/src/types/doogat.rs:236`).
- The record type exists: `CollisionLoserKeptVerbatim` (`ddb-core/src/types/doogat.rs:242-247`), with the members old_id, old_path and new_path.
- CHANGELOG already holds the Fixed and Changed entries for the core fold. The Fixed entry ends with a note that CLI and GraphQL rendering follows later.
- Walkthroughs are already recorded and already show the output that this PRD implements: `docs/dev/project-management/walkthroughs/00204-sync-collision-loser-kept-verbatim.md` and `docs/dev/project-management/walkthroughs/00203-bundle-import-ref-namespace.md`. Do not edit them.

### Candidate patch (reference implementation)

This scope was built once on 2026-10-03 as fast-track item FT-8b. All gates passed, but the patch was never reviewed or committed.

- Patch: `docs/dev/project-management/reviews/FT-8b-logs/FT-8b-build-candidate.patch` (10 files, +223/-5, built against commit d7867d2).
- Binding card: `docs/dev/project-management/reviews/FT-8b-logs/FT-8b-card.d7867d2.md`.
- Build record: `docs/dev/project-management/reviews/FT-8b-build.md`.
- State on 2026-12-10: a dry run of git apply against master applies every file with line offsets, except the CHANGELOG hunk (context drift; write that entry by hand).

Use the patch as the starting point. The contracts below are copied from it and are binding; where master has moved, the contracts win over the patch text.

### Order notes (re-check at execution)

- 00197 runs earlier. If its serde bridge is on master, the sync value comes from the bridge: then declare the GraphQL field and type and add only the declared name adaptation, and drop the hand-built value hunk of the patch.
- 00191 runs earlier. If its FFI sync record is on master, it already mirrors the eight core fields, this one included. Verify that; add nothing to FFI here.

### Target Users

Operators syncing two or more ddb devices where a `ddb/{id}.md` was hand-authored on two devices under the same id; downstream apps (jink) that call sync and must see what happened.

### Success Metrics

- `ddb sync` and `ddb bundle import` print the kept-verbatim lines exactly as specified below.
- The GraphQL sync mutation returns the same records.
- Three named tests exist and pass (two e2e, one schema test), plus one bundle-import render test.
- The docs state the two-branch rule and the operator recovery steps.

## Functional Decomposition

### Capability: Report the verbatim fold

#### Feature: CLI render for sync and bundle import
- **Description**: one helper prints the kept-verbatim records of a sync report.
- **Inputs**: the core `SyncReport`.
- **Outputs**: nothing when the list is empty. Otherwise the line `  collision losers kept verbatim: N` (two leading spaces, N is the list length), then one line `    {old_path} -> {new_path}` per record (four leading spaces).
- **Behavior**: the helper `print_kept_verbatim` is called at the end of the sync command and after the summary line of bundle import. The old id is not printed. No existing line changes.

#### Feature: GraphQL sync result field
- **Description**: the sync mutation result lists the same records.
- **Inputs**: the same core `SyncReport`.
- **Outputs**: a new object type named `CollisionLoserKeptVerbatim` with three members, each of type String!: `oldId`, `oldPath`, `newPath`. A new field on `SyncResult`: `collisionLosersKeptVerbatim` of type `[CollisionLoserKeptVerbatim!]!`. The value is an empty list when there are no records.
- **Behavior**: the field mirrors the core vector member for member. The new type is built beside the other mutation output types, carried on the mutation output struct as `collision_loser_kept_verbatim_type`, and registered in the schema builder. Purely additive.

### Capability: Prove and document the fold

#### Feature: Interface-level tests
- **Description**: tests that fail without the renders.
- **Inputs**: two-node fixtures from the e2e harness.
- **Outputs**: the four named tests in Implementation Phases.
- **Behavior**: fixture premise (verified in the candidate build): commits made with raw git carry no HLC trailer, so the add-add winner is the side whose full content string is greater (the `lww_pick` content-key fallback). The frontmatter-less side loses only if its bytes sort below the leading `---` of the other side, so start it with `# `. A frontmatter-less file that starts with a letter wins, and then nothing is kept verbatim.

#### Feature: Docs and CHANGELOG
- **Description**: the public docs describe the two-branch rule and the recovery.
- **Inputs**: the doc hunks of the candidate patch.
- **Outputs**: updated `docs/src/technical/sync.md`, `docs/src/technical/invariants.md` (I1), `docs/src/technical/server.md`, and a CHANGELOG Added entry.
- **Behavior**: the sync doc must say all of this: a loser with no frontmatter block is kept verbatim and the merge commits; any other rewrite failure still aborts the whole batch; the original raw bytes land at the derived path; later losers' link rewrites skip verbatim-kept paths; the file is unindexable (and `ddb reindex --strict` fails) until a frontmatter block is added and committed; a body with two `---` lines still takes the rewrite branch (known residual, see Deferred work).

## Structural Decomposition

### Repository Structure

```
ddb-cli/src/commands/
└── sync.rs                    # Maps to: CLI render for sync and bundle import
ddb-server/src/schema/
└── mod.rs                     # Maps to: GraphQL sync result field (register the type; schema test)
ddb-server/src/schema/mutations/
├── operations.rs              # Maps to: GraphQL sync result field (value)
├── types.rs                   # Maps to: GraphQL sync result field (type and field declaration)
└── mod.rs                     # Maps to: GraphQL sync result field (mutation output struct)
tests/e2e/
├── collision.rs               # Maps to: Interface-level tests (two scenarios)
└── integration_bundle_import_ref_namespace.rs  # Maps to: Interface-level tests (bundle import render)
docs/src/technical/
├── sync.md                    # Maps to: Docs and CHANGELOG
├── invariants.md              # Maps to: Docs and CHANGELOG (I1 note)
└── server.md                  # Maps to: Docs and CHANGELOG (sync result block and note)
CHANGELOG.md
```

### Module: ddb-cli sync command (ddb-cli/src/commands/sync.rs)
- **Maps to capability**: Report the verbatim fold
- **Responsibility**: render one core sync report to stdout; holds no policy and re-derives nothing.
- **Exports**: `print_kept_verbatim` (private helper used by the sync and bundle import commands).

### Module: GraphQL mutation outputs (ddb-server/src/schema/mutations/types.rs, ddb-server/src/schema/mutations/operations.rs, ddb-server/src/schema/mutations/mod.rs, ddb-server/src/schema/mod.rs)
- **Maps to capability**: Report the verbatim fold
- **Responsibility**: declare and serialize the new field from the same core report.
- **Exports**: `build_collision_loser_kept_verbatim_type`; the `collisionLosersKeptVerbatim` field.

### Module: e2e scenarios (tests/e2e/collision.rs, tests/e2e/integration_bundle_import_ref_namespace.rs)
- **Maps to capability**: Prove and document the fold
- **Responsibility**: pin the CLI lines, the GraphQL records and the bundle import lines.
- **Exports**: the named tests; the raw-git helper `commit_raw`.

### Module: docs (docs/src/technical/sync.md, docs/src/technical/invariants.md, docs/src/technical/server.md, CHANGELOG.md)
- **Maps to capability**: Prove and document the fold
- **Responsibility**: state the two-branch rule, the recovery and the new field.
- **Exports**: none.

## Dependency Graph

### Foundation Layer (Phase 0)
No dependencies - the core report field is on master.

- **CLI render** and **GraphQL field**: independent of each other.

### Core Layer (Phase 1)
- **Interface-level tests**: depend on [CLI render, GraphQL field].

### Integration Layer (Phase 2)
- **Docs and CHANGELOG**: depend on [CLI render, GraphQL field].

## Implementation Phases

### Phase 0: Foundation
**Goal**: both transports render the records.

**Tasks**:
- [ ] Add the CLI helper `print_kept_verbatim` in `ddb-cli/src/commands/sync.rs` and call it from the sync command and from bundle import, with the exact two line formats from "CLI render for sync and bundle import" (no deps) - Acceptance: `rg -q "fn print_kept_verbatim" ddb-cli/src/commands/sync.rs` exits 0, `rg -c "print_kept_verbatim\(" ddb-cli/src/commands/sync.rs` reports 3 (one definition, two calls), and `cargo clippy --workspace --all-targets` is clean.
- [ ] Add the GraphQL type `CollisionLoserKeptVerbatim` and the `SyncResult` field `collisionLosersKeptVerbatim` of type `[CollisionLoserKeptVerbatim!]!`, register the type in `ddb-server/src/schema/mod.rs`, supply the value (through the 00197 bridge if it is on master, otherwise in the hand-built sync value), and add the schema test `sync_result_exposes_collision_losers_kept_verbatim` to the existing tests module of `ddb-server/src/schema/mod.rs` (no deps) - Acceptance: `cargo test -p ddb-server sync_result_exposes_collision_losers_kept_verbatim` runs 1 test and passes; the test asserts that the SDL contains the field with that exact type and that the object type has exactly the members oldId, oldPath and newPath, each String!.

**Exit Criteria**: `cargo build`, `cargo clippy --workspace --all-targets` and `cargo test-ci` pass.

### Phase 1: Core
**Goal**: the renders are pinned end to end.

**Tasks**:
- [ ] Add the e2e scenario `add_add_collision_with_frontmatterless_loser_converges_in_one_sync` to `tests/e2e/collision.rs`: two nodes commit the same `ddb/{id}.md` with raw git, the losing side without frontmatter and starting with `# `; `ddb sync` on the resolving node exits 0 and prints the count line; the record line names the contested path as the old path; both files exist; the bytes at the new path equal the loser's input bytes; a second `ddb sync` prints neither the kept-verbatim line nor the collisions line (depends on: Phase 0) - Acceptance: `rg -q "fn add_add_collision_with_frontmatterless_loser_converges_in_one_sync" tests/e2e/collision.rs` exits 0 and `cargo test -p ddb-e2e add_add_collision_with_frontmatterless_loser` passes after `cargo build -p ddb-cli`.
- [ ] Add the e2e scenario `graphql_sync_reports_the_same_kept_verbatim_record_as_the_cli` to `tests/e2e/collision.rs`: resolve the collision through `ddb sync` on one node pair and capture the record line; build the identical collision (same bytes, so the same derived path) on a second pair made with `TwoNodeSetup`, start `ServerGuard` on it, run the sync mutation, and assert exactly one record whose oldId is the colliding id and whose oldPath and newPath equal the CLI pair's (depends on: Phase 0) - Acceptance: `rg -q "fn graphql_sync_reports_the_same_kept_verbatim_record_as_the_cli" tests/e2e/collision.rs` exits 0 and `cargo test -p ddb-e2e graphql_sync_reports_the_same_kept_verbatim_record` passes.
- [ ] Add the e2e scenario `bundle_import_prints_kept_verbatim_losers` to `tests/e2e/integration_bundle_import_ref_namespace.rs` (it already holds the two-node bundle fixture, the raw commit helper and the HLC seeding helper): the exporting node adds the colliding path without frontmatter under the strictly lower HLC, the importing node adds it with frontmatter; `ddb bundle import` exits 0 and prints the same two line formats after its summary line (depends on: Phase 0). This closes the one gap that the candidate build recorded (no test covered the bundle import render) - Acceptance: `rg -q "fn bundle_import_prints_kept_verbatim_losers" tests/e2e/integration_bundle_import_ref_namespace.rs` exits 0 and `cargo test -p ddb-e2e bundle_import_prints_kept_verbatim_losers` passes.

**Exit Criteria**: the three scenarios pass locally by name; the full e2e suite stays a Tier 2 CI duty.

### Phase 2: Integration
**Goal**: documented and released.

**Tasks**:
- [ ] Update `docs/src/technical/sync.md` (step 2 of the atomic loser reassignment list, the atomic-abort paragraph and the reporting paragraph become the two-branch rule, the recovery text and the new report member), add the I1 note to `docs/src/technical/invariants.md`, and update the sync result block and the sync note in `docs/src/technical/server.md` (the block also lacks the two singleton members today; add them with the new field) (depends on: Phase 0) - Acceptance: `rg -q "kept verbatim" docs/src/technical/sync.md` exits 0, `rg -q "collisionLosersKeptVerbatim" docs/src/technical/server.md` exits 0, `rg -q "00204" docs/src/technical/invariants.md` exits 0, and `rg -q "reindex --strict" docs/src/technical/sync.md` exits 0.
- [ ] Add the CHANGELOG Added entry "**sync**: `ddb sync`, `ddb bundle import` and the GraphQL `sync` mutation list collision losers kept verbatim (PRD 00204)." and remove the trailing note "(CLI and GraphQL rendering follows in a later change.)" from the existing Fixed entry (depends on: Phase 0) - Acceptance: `rg -q "list collision losers kept verbatim" CHANGELOG.md` exits 0 and `rg -q "rendering follows in a later change" CHANGELOG.md` exits 1; push `master`.

**Exit Criteria**: `cargo build`, `cargo clippy --workspace --all-targets`, `cargo test-ci` all clean; docs and CHANGELOG describe the rendered behavior.

## Test Strategy

**Validation:** per-task local gates are `cargo build`, `cargo clippy --workspace --all-targets`, and `cargo test-ci`, including colocated unit regressions. Author required e2e/integration/conformance scenarios; their heavy execution belongs to Tier 2 CI, not the per-task gate. The three named e2e scenarios are run by name locally (a single filter, not the suite). The two recorded walkthroughs are not edited and not re-recorded here; any verification uses `dev/bin/safe-showboat-verify`, never the project root.

### Critical Scenarios
- **Happy path**: add-add collision, loser has no frontmatter → one sync round; the CLI prints the count line and one record line; the GraphQL mutation returns one record with the same paths.
- **Happy path (unchanged)**: add-add collision, loser HAS frontmatter → no kept-verbatim line, empty GraphQL list.
- **Edge case**: second sync after convergence → no kept-verbatim line and no collisions line.
- **Edge case**: bundle import that resolves the same collision → the same two line formats after the import summary line.
- **Error case**: loser with well-formed delimiters but invalid YAML → the merge still aborts; nothing is printed as kept verbatim (pinned by the existing core tests; not changed here).

## Risks

- **Patch drift**: the candidate was built against d7867d2 and master has moved (the actor plumbing changed, and 00197 may replace the hand-built sync value). Mitigation: the contracts in this PRD are binding; the patch is a starting point; `catchup: force` re-grounds the session.
- **Public shape inconsistency**: the new list is non-null (`[CollisionLoserKeptVerbatim!]!`) while the neighbouring singleton list is nullable. Accepted per the card; the new field is always a list.
- **Recorded SDL output**: the offline-SDL walkthrough from PRD 00186 records the full schema text. Adding a field changes that text; if `dev/bin/safe-showboat-verify` later reports a difference there, re-record it through the showboat CLI.
- **Derived id looks future-dated**: the content-addressed id in the walkthrough (20811107183254) is pre-existing 00167 behavior, not new here.

## Transport Impact

- **CLI**: CHANGED. `ddb sync` and `ddb bundle import` gain the kept-verbatim lines (printed only when the list is non-empty).
- **GraphQL**: CHANGED. The sync mutation result gains `collisionLosersKeptVerbatim`; purely additive.
- **REST**: no change. There is no sync endpoint.
- **PgWire**: no change. Sync is not a SQL verb.
- **FFI**: no change in this PRD. Today the FFI driver has no sync method. After 00191 its sync record mirrors the eight core fields, this one included; verify that at execution and add nothing here.
- **NoSQL HTTP**: no change. No sync surface.
- **Cross-interface conformance plan**: sync is rendered by the CLI and GraphQL. Both read the same core vector with no per-transport field subset; the GraphQL e2e scenario asserts that its record equals the record that the CLI printed for an identical collision.

## Deferred work (FT-8a review, 2026-10-02; not in this PRD)

- **Horizontal-rule residual wedge (maintainer: pin and defer).** `has_frontmatter` follows `find_frontmatter`, which accepts the first `---` line anywhere. A frontmatter-less body with two `---` lines takes the rewrite branch: it still wedges when the text between them is not a YAML map, and it loses every line before the first `---` when it is. Pinned by the test `has_frontmatter_counts_paired_horizontal_rules_as_a_block`. A fix must anchor the opening delimiter to the first non-blank line in the parser and in the predicate together. It needs its own PRD (it changes how every doogat parses).
- **Oversized test files.** The test files of git_ops, sync_manager, bundle, ffi and parser are over 800 lines (all were before FT-8a). Split them together with the FT-7 deferral.
- **False-green independent-resolution test.** The deferred-ledger item about the independent-resolution test in the sync manager tests stays unowned (hold stub 00209).
