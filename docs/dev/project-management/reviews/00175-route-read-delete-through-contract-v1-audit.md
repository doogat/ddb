# Decision Audit Log: 00175-route-read-delete-through-contract-v1

PRD: `00175-route-read-delete-through-contract-v1.md`
Started: 2026-12-26T13:04:38Z
Completed: 2026-12-26T13:04:38Z
Autonomous: 12  |  Deferred: 2  |  Doubts: 0

### [autonomous] 2026-12-26T13:04:38Z

**Decision**: GraphQL `Doogat.type` changed from "" to null for an untyped doogat on every path that uses `doogat_to_value` (commit 5a52c29, breaking). The PRD does not ask for it, and task 5 says "The GraphQL and REST value shapes of a read do not change". Restore the "" wire value (to_gql.rs and its test), map "" to Null in the GraphQL conformance driver, and remove the matching text from CHANGELOG.md, docs/src/technical/server.md and docs/src/guide/building-apps.md

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-26T13:04:38Z

**Decision**: Delete emits false BROKEN_BACKLINK entries and warnings, because `broken` is collected before the cascade plan and the reference edits are applied. Reproduced twice with target/debug/ddb: (a) deleting a parent with an ON DELETE CASCADE child removes both, yet warns that the deleted child "still references the deleted doogat"; (b) a survivor whose only link is a reference-zone line has that line stripped in the same commit and is still reported. The existing cascade tests ignore the delete output. Report only sources that survive the plan and still hold a link after the edits; add tests for both cases

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-26T13:04:38Z

**Decision**: Delete does not report real broken links. Backlinks are queried by the bare id of the root only, so there is no entry and no warning for (a) a surviving doogat that links to a cascade-deleted descendant, and (b) a body link in path form, `[[ddb/<id>.md]]`, to the deleted doogat. Both reproduced. The PRD requires one BrokenBacklink entry per dangling reference. Query every id and path of the plan with `backlinks_by_target`, one entry per surviving source; add tests for both cases

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-26T13:04:38Z

**Decision**: `get_doogat_parsed` repeats the resolve, read, parse and `updated_at` steps of the new `read`, but the PRD describes it as a decode-and-delegate shim. Replace its body with `Ok(self.read(ReadCommand { id: id.to_string() })?.value.doogat)`. `read_doogat` returns raw text without a parse, so it must stay able to return a malformed file

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-26T13:04:38Z

**Decision**: The `AppWarning` to `SchemaWarningRecord` closure appears three times (schema apply, read, delete). Add one `impl From<AppWarning> for SchemaWarningRecord` and use it in the three `from_output` functions

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-26T13:04:38Z

**Decision**: Invariant I7 is still wrong after this edit. It says "GAP (00172, 00176-00178)", that the search command DTOs are dead code, that FFI CRUD takes raw markdown and cannot surface warnings, and it describes the actor as twin enums, but PRDs 00172 and 00176-00178 are done

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-26T13:04:38Z

**Decision**: The new `read_delete_parity` function is 51 lines, over the 50-line limit. Move the `RD_NOTE` schema literal to module scope

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-26T13:04:38Z

**Decision**: GraphQL Doogat.type is null instead of an empty string for an untyped doogat (R1)

**Choice**: revert to the empty string; the conformance driver maps it to null

**Rationale**: The PRD does not ask for this breaking change and it lets each driver normalize its response. Undo: restore commit 5a52c29

### [autonomous] 2026-12-26T13:04:38Z

**Decision**: The walkthrough hardcodes the checkout path and debug binary (R9)

**Choice**: discarded

**Rationale**: Repository convention: eight earlier walkthroughs use the same absolute target/debug path, and safe-showboat-verify runs from another directory

### [autonomous] 2026-12-26T13:04:38Z

**Decision**: Single-voice medium and low findings R10-R17, R19-R21, R23, and the file sizes of R8

**Choice**: discarded

**Rationale**: Single-voice rule of the decision gate; R8 files were over the limit before this PRD. Texts are in the review ledger

### [autonomous] 2026-12-26T13:04:38Z

**Decision**: `execute_delete_plan` is 82 lines (limit 50). It was already over the limit before this rework, which added a backlink loop nested four deep. Move that loop into `surviving_backlinks(&self, plan) -> Result<Vec<(String, String)>>` and call it at the same point inside the savepoint, after the edits are indexed. A `BTreeSet` of planned ids, as `reference_edits` uses, can replace the linear `plan.iter().any`

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-26T13:04:38Z

**Decision**: Single-voice medium and low findings R2-R11 of review cycle 2

**Choice**: discarded

**Rationale**: Single-voice rule of the decision gate. R2 is covered by the R1 fix; R7 was run and passed. Texts are in the review ledger

### [deferred] 2026-12-26T13:04:38Z

**Decision**: The compatibility checklist lacks the PRD 00175 revert path that the PRD risk mitigation requires

**Choice**: fixed at done gate (d26022d)

**Rationale**: deferred by review-close

### [deferred] 2026-12-26T13:04:38Z

**Decision**: Dynamic typedefs can collide with the fixed GraphQL types `DeleteResult` and `BrokenBacklink`. The PRD defers the whole collision class (also `SyncResult` and `SchemaApplyReport`) and asks for one deferred item at PRD end

**Choice**: deferred

**Rationale**: deferred by review-close
