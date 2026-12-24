---
catchup: force
default_model: opus
model_tier_rationale: invented algorithm - type mapping and deterministic rendering; catchup forced because 00183 splits base_types.rs
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Rust type codegen from typedefs

**Priority:** P3 · **Roadmap:** Phase 3 (downstream enablement) · **Depends on:** 00186 (offline SDL export / typedef introspection; its code is on master, the PRD file waits in wip for its review) — sequence AFTER it

- New symbols: `SchemaAction::Codegen`, `render_rust`, `rust_typedef_codegen`, `schema_codegen`

## Overview

### Problem Statement
Downstream Rust apps hand-mirror every ddb typedef as structs plus selection-set strings, and they guess the generated GraphQL accessor names by probing. The mirror drifts from the served schema, and the guesswork is fragile.

Evidence (jink):

- `jink: src/graphql/types.rs:64-414` hand-mirrors the 7 ddb typedefs as ~15 `SimpleObject`/`InputObject` structs — `Link` (line 66), `Category` (160), `CategoryMembership` (286), `Quote` (318), `SavedSearch` (360), `PinnedResult` (378), `AppConfig`/jink-config (402), plus input structs. (link-ok: cross-repo citation, jink)
- `LINK_FIELDS`-style selection-set consts live per mutation module: `LINK_FIELDS` (`jink: src/graphql/mutations/link.rs`), `SAVED_SEARCH_FIELDS` (`jink: src/graphql/mutations/saved_search.rs`), `QUOTE_FIELDS` (`jink: src/graphql/mutations/quote.rs`). (link-ok: cross-repo citation, jink)
- Accessor-name guesswork: `jink: src/graphql/mutations/saved_search.rs:35-36` — "The typed nested accessor on createDoogat for `saved-search` is the camelCase form `savedSearch` (probed against ddb 0.2.5+dev)." A hand-probed name that codegen should emit deterministically. (link-ok: cross-repo citation, jink)

### Target Users
Downstream Rust apps (jink) that model ddb typedefs in Rust and want generated, schema-accurate structs + selection sets + accessor names committed to their repo.

### Success Metrics
- `ddb schema codegen --lang rust` emits, from the installed typedefs: one Rust struct per typedef (typed fields with correct nullability), a `{TYPE}_FIELDS` selection-set const per type, and the correct camelCase nested-accessor name per type (removing the probing).
- The generated code compiles and matches the schema for a fixture typedef set.
- Regenerating on an unchanged schema is byte-stable (no diff) — deterministic ordering.
- Covers jink's `jink: src/graphql/types.rs` mirror structs, per-module `{TYPE}_FIELDS` consts, and accessor guesswork so jink can delete them (jink-side work, not verified in this repo).

## Functional Decomposition

### Capability: Rust typedef codegen
#### Feature: Struct generation
- **Description**: a Rust struct per typedef.
- **Inputs**: the installed typedefs (`DoogatService::list_type_schemas()`, ddb-core/src/service/utility.rs:49 — the same `TableSchema` source 00186's SDL uses).
- **Outputs**: a struct with one field per column, typed and nullability-correct.
- **Behavior**: generate read types from the served GraphQL field shape/nullability, using TableSchema plus the shared schema builder/naming rules. ColumnDef.required governs write requirements, not read nullability: currently even required typed scalar columns may be nullable in GraphQL. Expand REFERENCES object/list/raw-ID fields exactly as served.

#### Feature: Selection-set const generation
- **Description**: a `{TYPE}_FIELDS` const per type.
- **Inputs**: the type's fields.
- **Outputs**: a space-separated GraphQL selection string (as jink hand-writes today).
- **Behavior**: emit a valid served GraphQL selection alongside the matching deserializable read struct; REFERENCES selects the documented object/list subfields or raw-ID fields with the required nested selections, using shared schema names.

#### Feature: Nested-accessor name emission
- **Description**: the camelCase accessor name for each type.
- **Inputs**: the typedef name (including hyphenated names like `saved-search`, `category-membership`).
- **Outputs**: the exact accessor identifier the server exposes (e.g. `savedSearch`).
- **Behavior**: REUSE the server's naming: `sanitize_type_name` (`ddb-server/src/schema/base_types/naming.rs:51`), `sanitize_field_name` (`ddb-server/src/schema/base_types/naming.rs:80`) and `pluralize_preserving_case` (`ddb-server/src/schema/base_types/naming.rs:33`). All three are crate-private, and so are the two re-export sites (`ddb-server/src/schema/base_types/mod.rs:14-17`, `ddb-server/src/schema/mod.rs:10-12`). This PRD widens visibility at all three sites (a `pub` re-export or a small naming facade) so a generated name equals the served name — no reimplementation, no probing. Grounded 2026-12-12: the same widening covers every other helper that the generated names or types depend on (`strip_id_suffix` and `pluralize` in the same file; `column_to_gql_type` in ddb-server/src/schema/base_types/schema_object.rs). The parent modules are private, so the public path is a `pub use` re-export.

#### Feature: Deterministic output
- **Description**: stable, diff-free regeneration.
- **Inputs**: the typedef set.
- **Outputs**: identical bytes across runs on an unchanged schema.
- **Behavior**: sort by type name (the table name of each `TableSchema`; the schema has no id field and the listing has no fixed order) and keep the declared column order; no `HashMap`-iteration-order leakage.

### Capability: Input and shape coverage
#### Feature: Input-struct generation
- **Description**: emit create/update input structs, not just read structs.
- **Inputs**: the typedef's writable columns.
- **Outputs**: a `Create{Type}Input` struct (mirroring jink's hand-written `CreateLinkInput`, `jink: src/graphql/types.rs:147`). (link-ok: cross-repo citation, jink)
- **Behavior**: generate separate create/update input structs from the writable `TableSchema` columns. The server has no per-type input types: it serves one generic `CreateDoogatInput` and one generic `UpdateDoogatInput` with an untyped JSON fields member (`ddb-server/src/schema/type_defs.rs:428-472`), so each generated struct serializes into that fields member. Preserve required-create versus omitted-update versus explicit-null/unset behavior. Do not reuse read-wire Option mapping as the write contract.

#### Feature: Zone-aware field typing
- **Description**: a column's zone informs its Rust type.
- **Inputs**: `ColumnDef::effective_zone()` + `data_type` + `required`.
- **Outputs**: the Rust type matching the served field, including Option for nullable read scalars even when the write column is required; zone and input requirements are mapped separately.
- **Behavior**: map zone + type + nullability consistently so the struct matches the served object shape.

#### Feature: Provenance header
- **Description**: generated files declare they are generated.
- **Inputs**: the codegen run.
- **Outputs**: a `// @generated by ddb schema codegen` header + the source version.
- **Behavior**: stamp a stable header (no timestamp, to preserve byte-stability) so reviewers and tools recognize the file.

## Structural Decomposition

### Repository Structure

```
ddb-cli/src/main.rs                 # Maps to: SchemaAction::Codegen with lang and out
ddb-cli/src/commands/
└── schema.rs                       # Maps to: schema() handles Codegen, emits Rust
ddb-cli/src/codegen/
├── mod.rs                          # NEW: module root
└── rust.rs                         # NEW: TableSchema to Rust rendering
ddb-server/src/capabilities.rs      # Maps to: rust_typedef_codegen flag
ddb-server/src/schema/mod.rs        # Maps to: public re-export of the naming helpers
ddb-server/src/schema/base_types/
├── mod.rs                          # Maps to: re-export of the naming helpers
└── naming.rs                       # Maps to: the single naming source
ddb-server/tests/graphql_capabilities.rs  # Maps to: pinned flag order
ddb-core/src/types/schema.rs        # Maps to: TableSchema, the codegen input
tests/e2e/
├── main.rs                         # Maps to: registers the new scenario module
├── health_capabilities.rs          # Maps to: pinned flag order
└── schema_codegen.rs               # NEW: CLI codegen e2e
docs/src/guide/building-apps.md     # Maps to: codegen section
docs/src/technical/server.md        # Maps to: schema docs
docs/dev/project-management/walkthroughs/
└── 00189-rust-typedef-codegen.md   # NEW: showboat walkthrough
CHANGELOG.md
```

### Module: codegen::rust (ddb-cli/src/codegen/rust.rs)
- **Maps to capability**: Rust typedef codegen
- **Responsibility**: render `TableSchema` → Rust structs + `{TYPE}_FIELDS` consts + accessor names.
- **Exports**: `render_rust(schemas: &[TableSchema]) -> String`

### Module: schema command (ddb-cli/src/commands/schema.rs)
- **Maps to capability**: Rust typedef codegen
- **Responsibility**: `ddb schema codegen --lang rust [--out]` wires `list_type_schemas()` into the renderer.
- **Exports**: `SchemaAction::Codegen` handling

### Module: server naming (ddb-server/src/schema/base_types/naming.rs, re-exported via base_types/mod.rs and schema/mod.rs)
- **Maps to capability**: Rust typedef codegen
- **Responsibility**: the single naming source; widen `sanitize_*`/`pluralize_preserving_case` from `pub(crate)` to a `pub` surface so codegen and the served schema cannot diverge.
- **Exports**: shared naming helpers (made `pub` for the ddb-cli consumer)

### Module: CLI dispatch and schema input (ddb-cli/src/main.rs; ddb-core/src/types/schema.rs)
- **Maps to capability**: Rust typedef codegen; Input and shape coverage
- **Responsibility**: declare the codegen CLI action and consume existing TableSchema metadata alongside served schema shapes.
- **Exports**: SchemaAction::Codegen; existing TableSchema remains the source metadata.

### Module: capability publication (ddb-server/src/capabilities.rs)
- **Maps to capability**: Rust typedef codegen
- **Responsibility**: publish rust_typedef_codegen from the existing 00186 registry and verify its declared interface/build scope.
- **Exports**: the registry entry and matching handshake fixtures.

## Dependency Graph

### Foundation Layer (Phase 0)
Depends on 00186 (offline typedef/SDL introspection).

- **naming reuse + TableSchema→Rust mapping**: the render logic + shared naming.

### Core Layer (Phase 1)
- **`ddb schema codegen --lang rust`**: Depends on [Phase 0 renderer + 00186 offline path].

### Integration Layer (Phase 2)
- **compile/match/stability tests + docs**: Depends on [the codegen command].

## Implementation Phases

### Phase 0: Foundation
**Goal**: schema-accurate rendering + shared naming.

**Tasks**:
- [ ] Implement `render_rust(&[TableSchema])` (structs + `{TYPE}_FIELDS` + accessor names) reusing the server's `sanitize_*`/`pluralize_preserving_case` so names match the served schema; deterministic ordering (depends on: 00186) - Acceptance: unit tests — a fixture `TableSchema` renders the expected struct + FIELDS const + accessor, and the names equal the server's for the same typedef.

**Exit Criteria**: the renderer is correct + name-accurate, unit-tested.

### Phase 1: Core
**Goal**: the CLI command.

**Tasks**:
- [ ] Add `SchemaAction::Codegen { lang, out }` → `ddb schema codegen --lang rust`, feeding `list_type_schemas()` into `render_rust`; write to `--out` or stdout (depends on: Phase 0) - Acceptance: the command emits Rust for a fixture typedef set; re-running on an unchanged schema is byte-identical.

**Exit Criteria**: codegen runs from installed typedefs, deterministically.

### Phase 2: Integration
**Goal**: prove it compiles + matches, document it.

**Tasks**:
- [ ] Compile generated output, execute its generated selection against the real schema, and deserialize the actual response into generated read types (depends on: Phase 1) - Acceptance: fixtures include a required scalar with served nullable shape and REFERENCES object/list/raw-ID expansion; the selection validates and its response deserializes, create/update input requirements are checked independently, shared names match, and repeated generation is byte-stable. Mechanism (pinned 2026-12-12): no test starts a nested cargo build. The generated module for the fixture typedef set is checked in under tests/e2e/ and compiled as part of the e2e crate; one test asserts that the command reproduces that file byte for byte, and the selection and deserialization tests use the checked-in module.
- [ ] Author an e2e test under `tests/e2e/` that runs `ddb schema codegen --lang rust` against a fixture typedef repo and asserts the emitted Rust matches the served schema (new user-facing CLI behavior requires an e2e per the DoD; compile/stability tests alone do not exercise the CLI binary) (depends on: Phase 1) - Acceptance: e2e authored and green.
- [ ] Add a walkthrough (new CLI command) + docs (`docs/src/guide/building-apps.md` codegen section, schema docs) + CHANGELOG; the CLI scenario obligation is covered by the Phase-2 e2e task above (the shell harness was removed by 00171 — no smoke leg exists) (depends on: Phase 1) - Acceptance: walkthrough authored for safe CI verification; docs describe the command + type-mapping table. Include the `rust_typedef_codegen` registry addition (appended, see Capability registry) and update the two literal pinned-order tests (see Capability registry); Acceptance also requires the flag to match compiled availability and the implemented workflow.

**Exit Criteria**: compile + match + stability tests + e2e + scenarios + docs landed.

## Test Strategy

**Validation:** per-task local gates are `cargo build`, `cargo clippy --workspace --all-targets`, and `cargo test-ci`, including colocated unit regressions. `cargo test-ci` runs lib and bin targets only: a test that a task adds or changes under `ddb-server/tests/` or `ddb-core/tests/` is run by name in that task (`cargo test -p ddb-server --test NAME`, the same form for ddb-core). Author required e2e/integration/conformance scenarios and executable walkthroughs; their heavy execution belongs to Tier 2 CI, not the per-task gate. Retain only CLAUDE.md's conditional e2e run for Claude-routed tasks deleting/replacing code paths. Walkthrough creation uses showboat; any verification uses `dev/bin/safe-showboat-verify`, never the project root. This backlog assumes 00171 has completed the shell-to-Rust harness migration.

### Critical Scenarios
- **Happy path**: codegen on a fixture typedef set emits structs + `{TYPE}_FIELDS` + accessor names; the generated code compiles.
- **Edge case**: regenerating an unchanged schema produces zero diff (deterministic ordering).
- **Error case**: a hyphenated type (`category-membership`) yields a valid Rust identifier + the correct camelCase accessor; a column with `allowed_values` (the ENUM and SET SQL forms) or with `references` maps to a documented Rust type (never a panic).

## Risks

- **Naming drift vs the served schema**: the #1 risk — this is exactly the bug jink's "probed" comment reflects. Mitigation: reuse the server's `sanitize_*`/`pluralize_preserving_case` (ddb-server/src/schema/base_types/naming.rs:33) as the single naming source; a test asserts generated names equal the served SDL names (00186).
- **Type-mapping completeness**: publish distinct read-wire and write-input tables for ENUM/SET/REFERENCES/body-zone columns. Match actual served JSON and selection structure; do not replace a structured response with String merely to make generated code compile.
- **Language scope**: `--lang rust` only. Mitigation: scope to Rust; the SDL export (00186) already unblocks TypeScript via graphql-codegen, so TS is out of scope here.
- **Determinism**: `HashMap` iteration or column reordering would churn diffs. Mitigation: sort by type name + declared column order; a stability test pins it.
- **Sequencing on 00186**: codegen reads the same offline typedef introspection SDL export uses. Mitigation: land after 00186 and reuse its schema path.

**Capability registry (from 00186, on master):** append rust_typedef_codegen to the FLAGS list in `ddb-server/src/capabilities.rs`, after the last flag present at execution (earlier PRDs in this backlog also append flags; do not hard-code a count or a line number). The list is in stable insertion order, not sorted. Two tests pin the exact order with a literal `EXPECTED_FLAGS` list: the unit test in `ddb-server/src/capabilities.rs` and `tests/e2e/health_capabilities.rs`. Extend both. `ddb-server/tests/graphql_capabilities.rs` compares the served flags with the registry and needs no edit (grounded 2026-12-12). Also append the flag to the literal example in `docs/src/technical/server.md` (the paragraph that starts with `Ready response includes`); no test pins that example. Publish the flag only with this implemented surface; document the applicable interface/workflow and compile-time availability. Internal refactors and tests are not separate flags.

## Transport Impact

Tooling PRD; framed as which ddb interface the tool consumes/produces.

- **CLI**: Guaranteed — `ddb schema codegen --lang rust` (new subcommand) produces Rust source from typedefs.
- **GraphQL / REST / PgWire / FFI / NoSQL HTTP**: Intentionally absent — codegen is a build-time tool that consumes the offline typedef introspection (00186) and emits source; it is not a runtime transport.
- **Cross-interface conformance plan**: the conformance surface is generated-types-compile + names-match-served-SDL (tied to 00186) + regeneration-stability (zero diff). No runtime interface surface is added.
