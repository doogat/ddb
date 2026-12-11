---
catchup: skip
design: skip
source_prd: jink 00033-adopt-ddb-declarative-schema-apply-v1.md
severity: medium
---

# Triage: probe that a quoted string DEFAULT round-trips through schema apply

## Problem

Upstream gap from jink PRD 00033 (jink backlog review 2026-12-10, parked in jink `hold/`). jink declares a string default with an escaped quote, `'Bob''s Battlestation'`. Not verified: a probe decides whether this is a bug.

Why it is suspect, from code reading:

- CREATE TABLE stores a default through `expr_to_string` (`ddb-core/src/sql_engine/helpers/types.rs:193`). Bundled typedefs store defaults unquoted (`ddb-core/src/bundled_types.rs:121`: `default_value: backlog`).
- The desired-schema YAML takes the quoted SQL form (`ddb-core/src/schema_diff/desired.rs:926`: `"'active'"`).
- Apply renders the stored value verbatim (`ddb-core/src/schema_diff/plan.rs:39`: `DEFAULT {default}`).

If the live form is unquoted and the desired form quoted, dry-run may report a spurious change, and a rendered unquoted `Bob's Battlestation` is not valid SQL.

## Triage decision 2026-12-11

Probe run: it fails. `ddb schema apply --dry-run` with a matching desired YAML reports `SCHEMA_UNSUPPORTED_CHANGE: column battle.name: default_value change is unsupported`, because the live typedef stores the default unquoted. Promoted to backlog PRD 00250. Keep as history; do not un-park.

## Solution

Attended triage. A human runs the probe (create a type with `DEFAULT 'Bob''s Battlestation'`, then `ddb schema apply --dry-run` with the matching desired YAML; expect zero ops). A failing probe becomes a backlog PRD with that probe as its regression test; a passing probe closes this stub.

## Requirements

### Must have
- A triage decision: a backlog PRD, or closed with the probe result.

### Nice to have
- None until triage.

## Implementation

### Module: triage
- **Location**: `docs/dev/project-management/prds/hold/`
- **Responsibility**: hold the jink 00033 quoted-default probe until a human triages it
- **Exports**: none

### Dependencies
- triage: No dependencies (foundation)

## Tasks

### Phase 0: Foundation
- [ ] triage: run the probe, then promote to backlog or close - Acceptance: this file is no longer under docs/dev/project-management/prds/hold/

### Phase 1: Core
No implementation tasks until attended triage.

## Success Criteria

- This file is no longer under `docs/dev/project-management/prds/hold/`.
