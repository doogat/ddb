---
catchup: skip
design: skip
source_prd: jink 00033-adopt-ddb-declarative-schema-apply-v1.md
severity: high
---

# Triage: schema apply cannot set or change a type's title_template

## Problem

Upstream gap from jink PRD 00033 (jink backlog review 2026-12-10, parked in jink `hold/`). jink sets a title template with `ALTER TABLE "category-membership" SET TITLE TEMPLATE '...'` (jink `src/schema.rs:90`). Declarative schema apply cannot express it:

- CreateType renders `SINGLETON` but no title template (`ddb-core/src/schema_diff/plan.rs:98`), so a type created by apply loses its declared `title_template`.
- A `title_template` difference on an existing type only lands in `plan.unsupported` (`ddb-core/src/schema_diff/differ.rs:313`), so apply never converges and reports the change on every run.

The SQL engine already supports the change: `re_set_title_template` / `re_drop_title_template` dispatch to `handle_title_template` (`ddb-core/src/sql_engine/mod.rs:193`, `ddb-core/src/sql_engine/ddl/zone_ops.rs:38`). The likely shape is a `PlanOp` beside `SetSearchKey` and `SetSingleton` (`ddb-core/src/schema_diff/plan.rs:62`).

## Triage decision 2026-12-11

Promoted to backlog PRD 00251. Keep as history; do not un-park.

## Solution

Attended triage. A human promotes this finding into a backlog PRD through normal PRD authoring and review, or closes it. Autopilot never drains `docs/dev/project-management/prds/hold/`, and this stub is never auto-promoted.

## Requirements

### Must have
- A triage decision: a backlog PRD, or closed.

### Nice to have
- None until triage.

## Implementation

### Module: triage
- **Location**: `docs/dev/project-management/prds/hold/`
- **Responsibility**: hold the jink 00033 title_template gap until a human triages it
- **Exports**: none

### Dependencies
- triage: No dependencies (foundation)

## Tasks

### Phase 0: Foundation
- [ ] triage: promote to backlog or close - Acceptance: this file is no longer under docs/dev/project-management/prds/hold/

### Phase 1: Core
No implementation tasks until attended triage.

## Success Criteria

- This file is no longer under `docs/dev/project-management/prds/hold/`.
