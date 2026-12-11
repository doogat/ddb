---
catchup: skip
design: skip
ledger: deferred/202607161128-deferred.json
ledger_key: 00c56f368ea3
source_prd: 00174-decouple-maintenance-from-write-actor-v1.md
severity: high
---

# Triage: R1 resolved (configured `[remote] timeout_secs` now reaches `sync_with_timeou...

## Problem

Deferred finding with no PRD owner when this stub was minted: batch `202607161128`, ledger `deferred/202607161128-deferred.json`, type `cap-overflow`, cycle `2`, consensus `1/4`, raised against `00174-decouple-maintenance-from-write-actor-v1.md`.

Issue: R1 resolved (configured `[remote] timeout_secs` now reaches `sync_with_timeout` -> `fetch`/`push` -> `map_remote_error`), but nothing tests the plumbing. `ActorHandle::sync` could go back to `DEFAULT_REMOTE_TIMEOUT` and every test would still pass. The e2e stall test runs at the 30s default, which equals the hard-coded constant. Add a test with a short configured timeout (for example `ActorHandle::spawn(.., 2s)` or `ServerGuard` with `[remote] timeout_secs=2` against `stalled_remote()`) that asserts `REMOTE_TIMEOUT` well under 30s.

## Triage decision 2026-12-11

Promoted to backlog PRD 00249 (Phase 0, the configured-timeout test). Keep as history; do not un-park.

## Solution

Attended triage. A human promotes this finding into a backlog PRD through normal PRD authoring and review, or closes it. Autopilot never drains `docs/dev/project-management/prds/hold/`, and this stub is never auto-promoted.

## Requirements

### Must have
- A triage decision for ledger key `00c56f368ea3`: a backlog PRD, or closed.

### Nice to have
- None until triage.

## Implementation

### Module: triage
- **Location**: `docs/dev/project-management/prds/hold/`
- **Responsibility**: hold ledger key `00c56f368ea3` from `00174-decouple-maintenance-from-write-actor-v1.md` until a human triages it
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
