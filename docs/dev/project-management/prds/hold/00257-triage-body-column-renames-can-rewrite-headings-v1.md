---
catchup: skip
design: skip
ledger: deferred/202607161128-deferred.json
ledger_key: dc7d23c4e1dd
source_prd: 00251-schema-apply-title-template-v1.md
severity: high
---

# Triage: Body-column renames can rewrite headings that share the old name prefix. Desi...

## Problem

Deferred finding with no PRD owner when this stub was minted: batch `202607161128`, ledger `deferred/202607161128-deferred.json`, type `deferred_decision`, cycle `1`, raised against `00251-schema-apply-title-template-v1.md`.

Issue: Body-column renames can rewrite headings that share the old name prefix. Design review dispatch 3 excluded this existing heading-matching defect from the buffered-read fix

## Solution

Attended triage. A human promotes this finding into a backlog PRD through normal PRD authoring and review, or closes it. Autopilot never drains `docs/dev/project-management/prds/hold/`, and this stub is never auto-promoted.

## Requirements

### Must have
- A triage decision for ledger key `dc7d23c4e1dd`: a backlog PRD, or closed.

### Nice to have
- None until triage.

## Implementation

### Module: triage
- **Location**: `docs/dev/project-management/prds/hold/`
- **Responsibility**: hold ledger key `dc7d23c4e1dd` from `00251-schema-apply-title-template-v1.md` until a human triages it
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
