---
catchup: skip
design: skip
ledger: deferred/202607161128-deferred.json
ledger_key: dbcc514947b7
source_prd: 00174-decouple-maintenance-from-write-actor-v1.md
severity: high
---

# Triage: NoSQL mirror writes can now be silently lost. RedbMirror::with_index (ddb-cor...

## Problem

Deferred finding with no PRD owner when this stub was minted: batch `202607161128`, ledger `deferred/202607161128-deferred.json`, type `cap-overflow`, cycle `2`, consensus `1/4`, raised against `00174-decouple-maintenance-from-write-actor-v1.md`.

Issue: NoSQL mirror writes can now be silently lost. RedbMirror::with_index (ddb-core/src/nosql.rs:261) opens redb with no retry, and nosql_index_doogat discards the error (ddb-core/src/service/write_helpers.rs:254, `let _ =`). A NoSQL read on the write-actor thread holds the exclusive redb handle for its whole rebuild (utility.rs:141; open_nosql_fresh rebuilds on every read). A maintenance-thread mirror write landing in that window fails with DatabaseAlreadyOpen and is dropped. Conversely a read can fail after 200 ms of retries. Single-threading used to make this impossible. Mitigated only because each read rebuilds the whole mirror

## Triage decision 2026-12-12

Closed: fixed in part on 2026-12-12; the rest is owned by backlog PRD 00192. The in-process collision that the stub describes cannot happen today. Mirror writes come only from create, update, batch and delete (`nosql_index_doogat`, `mirror_remove_doogat`), and the server runs those verbs and every NoSQL read on the write-actor thread. The maintenance thread (sync, compact, run_maintenance) makes no mirror write. The collision needs a second process, for example a CLI write during a server NoSQL read. Fixed directly: a failed mirror write or delete is now logged, not dropped. The next read repairs a lost upsert. It does not repair a lost delete, because the per-read rebuild only upserts; backlog PRD 00192 now has a task that makes the rebuild remove such records. Keep as history; do not un-park.

## Solution

Attended triage. A human promotes this finding into a backlog PRD through normal PRD authoring and review, or closes it. Autopilot never drains `docs/dev/project-management/prds/hold/`, and this stub is never auto-promoted.

## Requirements

### Must have
- A triage decision for ledger key `dbcc514947b7`: a backlog PRD, or closed.

### Nice to have
- None until triage.

## Implementation

### Module: triage
- **Location**: `docs/dev/project-management/prds/hold/`
- **Responsibility**: hold ledger key `dbcc514947b7` from `00174-decouple-maintenance-from-write-actor-v1.md` until a human triages it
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
