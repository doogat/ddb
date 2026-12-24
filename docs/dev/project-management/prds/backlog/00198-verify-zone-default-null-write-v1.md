---
catchup: force
default_model: sonnet
model_tier_rationale: verification matrix with a named regression pin; the classifier escalates a REAL-branch fix; catchup forced because 00183 splits dml.rs and helpers.rs
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Verify (fix or retract) the zone-default literal-NULL write defect

**Priority:** P2 (suspected silent corruption — UNVERIFIED; small) · **Roadmap:** appended 2026-07-16 · **Depends on:** 00178 (done; the null rule), 00175, 00192 and 00193 (the REST, NoSQL, PgWire and FFI conformance drivers; all run earlier in this backlog).

Source: `docs/dev/project-management/audit-results/evolution-assessment-2026-07-16.md` F17 (lens 5); the AGENTS.md file of the jink repo, line 101 on 2026-12-10.

- New symbols: `typed_create_null_handling`

## Overview

### Problem Statement

jink documents, from operating a deployed ddb binary: "TEXT and REFERENCES columns default to the wrong zone and silently write literal `NULL`; add `ALTER TABLE t SET ZONE frontmatter FOR <col>` after CREATE TABLE. INTEGER/REAL/BOOLEAN/VARCHAR(N) default correctly." If real at HEAD, this is a silent-corruption class ddb's backlog does not cover. The 2026-07-16 assessment could NOT reproduce it by code reading at 430cb13: every traced SQL NULL path collapses to an empty string (the traced paths are listed below this paragraph, re-grounded 2026-12-10). Either the defect was fixed since jink observed it (the 00122-era nullable handling, historical PRD since GC'd — link-ok: prose reference), or it triggers via an untraced path — the FFI raw path or CLI/REST typed create; NOT the GraphQL fields JSON null case: 00178 (done) made the object form accept null with the decided rule (omit on create, unset on update, never written), and the GraphQL cell of the matrix verifies THAT rule. Update (2026-08-14 backlog review): jink HEAD 7b4cd56 (2026-07-17) moved zone declarations inline into its type definitions and deleted the `SET ZONE` migrations, so jink no longer carries the per-table workaround — the gotcha survives only as an AGENTS.md note (line 101 in jink's working tree on 2026-12-10). The literal-NULL question itself is still unverified and still worth the matrix.

Traced paths (re-grounded 2026-12-10):

- SQL INSERT maps a NULL value to an empty string and records the column as null (`ddb-core/src/sql_engine/dml/insert.rs:187-198`).
- SQL UPDATE with an evaluated expression does the same (`ddb-core/src/sql_engine/dml/update.rs:409-416`).
- `expr_to_string` returns an empty string for a NULL literal (`ddb-core/src/sql_engine/helpers/eval.rs:94-96`).
- `extract_default` handles the DDL default (`ddb-core/src/sql_engine/helpers/types.rs:152-197`).
- GraphQL decodes the fields argument in `decode_fields_value` (`ddb-server/src/schema/input.rs:68`).
- The create rule for a null field is in `normalize_create_fields` (`ddb-core/src/app_contract/fields_normalize.rs:13`).
- Tests already pin the 00178 null rule in tests/e2e/integration_structured_fields_input.rs (`graphql_null_field_omits_on_create_and_unsets_on_update`, `rest_null_field_omits_on_create_and_unsets_on_update`, `ffi_unset_field_removes_key_on_update`), and line 61 of docs/src/technical/data-model.md documents it.
- Lead for the matrix: `value_to_sql` renders a NULL literal as the SQL text NULL (`ddb-core/src/sql_engine/helpers/eval.rs:23-36`). That text is input for SQL evaluation. The matrix must show whether it can reach a written document.

### Target Users

jink's historical report motivates verification; its current typedefs use inline zones and no longer carry per-table workaround migrations.

### Success Metrics

- A reproduction verdict: defect REAL at HEAD (with the exact code path) or STALE (only when a fixing commit range is proven), otherwise NOT REPRODUCED in the exact tested versions — recorded in the findings report (`docs/dev/project-management/audit-results/00198-zone-default-null-findings.md`). link-ok: this PRD creates the file.
- If real: fixed at the conversion boundary + a regression test that fails on the old code. If stale: the exact jink `AGENTS.md` correction (the gotcha near line 101, including the fixed-version range) is RECORDED in the findings report for the maintainer to apply jink-side — this session never writes outside the ddb repo — and the behavior is pinned by a conformance case so it cannot regress unnoticed.
- Under every verdict: a `typed_create_null_handling` conformance fixture (typed create with absent and null values per zone) lands in the harness.

## Functional Decomposition

### Capability: Reproduction matrix

#### Feature: Cross-entry-path repro
- **Description**: reproduce (or fail to reproduce) the literal-NULL write across every create entry path, against both the deployed binary and HEAD.
- **Inputs**: a temp-dir repo (NEVER the project root); `CREATE TABLE` with un-zoned TEXT + REFERENCES columns; row creation via SQL INSERT (value absent, and explicit NULL), GraphQL `createDoogat` (field absent, and object-form `null` per 00178's rule), REST typed create, CLI create, FFI structured create (the current public export after 00177), NoSQL HTTP create, and PgWire INSERT; binaries: a HEAD build, plus a released build ONLY when a released ddb binary is already installed on PATH and starts (record its exact version).
- **Binary rule (decided 2026-12-10)**: the loop does not download a binary from GitHub releases or any other network source. If no released binary is installed, or it does not start, record every released-binary cell as NOT RUN with the reason. The verdict is then bounded to HEAD.
- **Outputs**: a matrix of (entry path × value case × binary) → observed `.md` content, checked for literal `NULL`/`"NULL"` text in body/reference zones.
- **Behavior**: every cell observed and recorded; no cell inferred. The matrix and the verdict live in the findings report.

### Capability: Fix or retract

#### Feature: Verdict-driven resolution
- **Description**: act on the matrix verdict.
- **Inputs**: the matrix verdict (REAL, proven STALE, or bounded NOT REPRODUCED).
- **Outputs**: REAL → boundary fix and regression; proven STALE → proposed jink guidance correction with the demonstrated fixed range; NOT REPRODUCED → bounded evidence report naming tested versions without claiming a fixing commit. No cross-repo edits.
- **Behavior**: execute only the evidence-supported branch: fix a real defect, record a proven historical correction, or report NOT REPRODUCED with tested versions and no invented fixing commit; always add the conformance pin.

#### Feature: Conformance pin
- **Description**: the null/absent-value handling per zone becomes a pinned conformance case.
- **Inputs**: the harness (`tests/e2e/conformance/`) and the drivers present at execution (CLI and GraphQL today; REST from 00175; NoSQL HTTP from 00192; PgWire and FFI from 00193).
- **Outputs**: a `typed_create_null_handling` fixture asserting the written document never contains literal NULL text for absent/null values.
- **Behavior**: fixture runs on available drivers; documents the intended semantics (absent → omitted; explicit null → omitted on create / unset on update, the 00178 rule decided 2026-09-05).

## Structural Decomposition

### Repository Structure

```text
tests/e2e/conformance/
├── workflows.rs            # Maps to: Conformance pin (typed_create_null_handling workflow)
├── cross_driver_crud.rs    # Maps to: Conformance pin (runs the workflow on each driver)
└── mod.rs                  # Maps to: module wiring
ddb-core/src/sql_engine/dml/
├── insert.rs               # Maps to: Verdict-driven resolution (only if REAL)
└── update.rs               # Maps to: Verdict-driven resolution (only if REAL)
ddb-core/src/sql_engine/helpers/
└── eval.rs                 # Maps to: Verdict-driven resolution (only if REAL)
ddb-core/src/sql_engine/builders/
└── data_doogat.rs          # Maps to: Verdict-driven resolution (only if REAL; it places column values into document zones)
ddb-core/src/app_contract/fields_normalize.rs  # Maps to: Verdict-driven resolution (only if REAL)
ddb-server/src/schema/input.rs                 # Maps to: Verdict-driven resolution (only if REAL)
docs/src/technical/data-model.md               # Maps to: Conformance pin (absent/null rule)
docs/dev/project-management/audit-results/00198-zone-default-null-findings.md  # NEW: matrix, verdict, proposed jink wording (no cross-repo write)
CHANGELOG.md                # only if REAL
```

### Module: conformance fixture (tests/e2e/conformance/)
- **Maps to capability**: Fix or retract
- **Responsibility**: assert absent/null typed-create values never write literal NULL text.
- **Exports**: the `typed_create_null_handling` workflow fixture.

### Module: repro workspace (temp dirs only)
- **Maps to capability**: Reproduction matrix
- **Responsibility**: hold the throwaway repos; nothing lands in the source tree (AGENTS.md gotcha: never run `ddb` in the project root).
- **Exports**: none; the matrix goes to the findings report.

## Dependency Graph

### Foundation Layer (Phase 0)
No dependencies - built first.
- **reproduction matrix**: the verdict everything else branches on.

### Core Layer (Phase 1)
- **verdict-driven resolution**: depends on [matrix].

### Integration Layer (Phase 2)
- **conformance pin + docs**: depends on [resolution].

## Implementation Phases

### Phase 0: Foundation
**Goal**: an observed verdict.

**Tasks**:
- [ ] Run the reproduction matrix in temp repos against a HEAD build and, per the Binary rule, a released binary only if one is already installed and starts (no network download; otherwise those cells are NOT RUN), recording exact versions in the findings report: GraphQL typed create and executeSql, REST typed create, CLI create/SQL, FFI structured create/execute_sql, PgWire INSERT, and NoSQL HTTP create; cross un-zoned TEXT/REFERENCES with absent/present/explicit-null cases supported by each interface (no deps) - Acceptance: every intended cell records actual Markdown or an observed unsupported-input result; old-release rejection is not corruption, equivalent CLI/FFI null input uses documented unset/absence semantics, and verdict is REAL, proven STALE, or NOT REPRODUCED in these versions without an invented fixing range.

**Exit Criteria**: verdict recorded with evidence.

### Phase 1: Core
**Goal**: the verdict acted on.

**Tasks**:
- [ ] Execute the evidence-supported resolution: REAL → boundary fix, failing-before regression, and CHANGELOG; proven STALE → exact proposed jink guidance correction with demonstrated fixed range; NOT REPRODUCED → bounded evidence report and proposed wording without claiming a fixing commit (depends on: Phase 0) - Acceptance: the chosen branch and evidence are recorded in the findings report; other branches are not applicable; no cross-repo file is edited.

**Exit Criteria**: real defect fixed, historical correction proven, or non-reproduction bounded to tested versions; evidence supports exactly the reported conclusion.

### Phase 2: Integration
**Goal**: pinned forever.

**Tasks**:
- [ ] Add the `typed_create_null_handling` conformance fixture (the drivers present at execution; absent + explicit-null cases per zone using each interface's supported contract) and confirm that `docs/src/technical/data-model.md` states the intended semantics for both the absent and the null case (line 61 already states the 00178 null rule; extend it only if the absent case is missing) (depends on: Phase 1) - Acceptance: after `cargo build -p ddb-cli`, `cargo test -p ddb-e2e typed_create_null_handling` passes on the drivers present and its summary reports at least one test run (a filter that matches no test also exits 0, so the test function name must contain typed_create_null_handling); docs state the absent/null rule.

**Exit Criteria**: fixture in tree; Tier 1 green.

## Test Strategy

**Validation:** per-task local gates are `cargo build`, `cargo clippy --workspace --all-targets`, and `cargo test-ci`, including colocated unit regressions. `cargo test-ci` runs lib and bin targets only: a test that a task adds or changes under `ddb-server/tests/` or `ddb-core/tests/` is run by name in that task (`cargo test -p ddb-server --test NAME`, the same form for ddb-core). Author required e2e/integration/conformance scenarios and executable walkthroughs; their heavy execution belongs to Tier 2 CI, not the per-task gate. Retain only CLAUDE.md's conditional e2e run for Claude-routed tasks deleting/replacing code paths. Walkthrough creation uses showboat; any verification uses `dev/bin/safe-showboat-verify`, never the project root. This backlog assumes 00171 has completed the shell-to-Rust harness migration.

### Critical Scenarios
- **Happy path**: typed create with all values present → document unchanged from today (regression net: existing typed-create suites).
- **Edge case**: value absent for an un-zoned TEXT column → written document contains no literal NULL text; column reads back empty/absent.
- **Error case**: explicit JSON `null` in GraphQL object-form `fields` → the 00178 rule applies (omitted on create / unset on update); never the string "NULL" in the document.

## Risks

- **Running the binary pollutes cwd**: all repro strictly in temp dirs (AGENTS.md gotcha).
- **Deployed-binary availability**: the loop has no network download step (Binary rule). A released binary is used only when it is already installed and starts; record exactly which version ran, or NOT RUN, in the findings report.
- **REST/NoSQL legs**: REST typed create (post-00149 `fields`) is included in the matrix; NoSQL HTTP create exists after 00192 (earlier in this backlog) and is exercised. If it is absent at execution, record the cell as unsupported.

## Transport Impact

The matrix and standing conformance fixture cover CLI, GraphQL, REST, PgWire, FFI, and NoSQL HTTP using the public interfaces present after 00192/00193; old released binaries record unsupported cells explicitly. Current FFI uses structured CRUD, and SQL-bearing paths include FFI execute_sql. No driver is silently omitted.
