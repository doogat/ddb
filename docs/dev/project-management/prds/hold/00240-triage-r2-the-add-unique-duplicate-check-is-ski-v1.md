---
catchup: skip
design: skip
ledger: deferred/202607161128-deferred.json
ledger_key: 9745845330b9
source_prd: 00184-schema-apply-v2-index-evolution-ffi-zone-parity-v1.md
severity: high
---

# Triage: [R2] The add-unique duplicate check is skipped whenever any tuple column is g...

## Problem

Deferred finding with no PRD owner when this stub was minted: batch `202607161128`, ledger `deferred/202607161128-deferred.json`, type `cap-overflow`, cycle `2`, consensus `1/3`, op_id `9e10ac6d43d5-dd2`, raised against `00184-schema-apply-v2-index-evolution-ffi-zone-parity-v1.md`.

Issue: [R2] The add-unique duplicate check is skipped whenever any tuple column is genuinely new (live_probe_column returns None); the typedef is then committed to git before the unique index is built at commit-time rematerialize, so a failing rebuild leaves git declaring a constraint the index does not enforce, surfacing as a raw SQLite error rather than UNIQUE_VIOLATION (ddb-core/src/sql_engine/ddl/unique_ops.rs:86)

## Triage decision 2026-12-12

Promoted to backlog PRD 00252. Still present: the check is skipped when any tuple column is not on the live table (`ddb-core/src/sql_engine/ddl/unique_ops.rs`), and `handle_commit` writes git before it rebuilds the table (`ddb-core/src/sql_engine/transaction.rs`). Keep as history; do not un-park.

## Solution

Attended triage. A human promotes this finding into a backlog PRD through normal PRD authoring and review, or closes it. Autopilot never drains `docs/dev/project-management/prds/hold/`, and this stub is never auto-promoted.

## Requirements

### Must have
- A triage decision for ledger key `9745845330b9`: a backlog PRD, or closed.

### Nice to have
- None until triage.

## Implementation

### Module: triage
- **Location**: `docs/dev/project-management/prds/hold/`
- **Responsibility**: hold ledger key `9745845330b9` from `00184-schema-apply-v2-index-evolution-ffi-zone-parity-v1.md` until a human triages it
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
