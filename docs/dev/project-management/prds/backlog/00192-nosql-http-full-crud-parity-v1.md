---
catchup: force
default_model: opus
model_tier_rationale: cross-cutting shape change - three new NoSQL verbs on the contract plus a read-store guarantee
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# NoSQL HTTP full CRUD parity

**Priority:** P2 · **Roadmap:** Phase 3 (parity gaps; MUST land after the app-contract block 00172-00178) · **Depends on:** 00172-00178 (app contract complete — this PRD is also its acceptance test; all done except 00175, which runs first in this backlog), 00173 (done; unified error policy), 00187 (the existed indicator on create), 00190 (the consistency contract page), 00186 (capability registry, on master) · **Source:** maintainer decision 2026-07-13 ("no specialization exceptions; attack the six-implementations problem at the root"), `docs/dev/project-management/audit-results/2026-07-12-purpose-fit-critique.md` §5

- New symbols: `nosql_http_crud`, `driver_nosql`, `nosql_crud_parity`, `integration_nosql_crud`, `rebuild_skips_a_listed_file_without_an_id`, `read_reads_no_document_when_head_is_unchanged`, `read_refreshes_after_head_changes`, `read_rebuilds_when_no_head_is_recorded`

## Overview

### Problem Statement
The NoSQL HTTP API is read-only — `GET /{id}`, `GET /?type=|?tag=`, `GET /{id}/backlinks` (`ddb-server/src/nosql_api.rs:29-34`) — which violates the AGENTS.md baseline that CRUD is the minimum Guaranteed capability for every public application interface. The maintainer explicitly declined the specialization exception (2026-07-13): the interface stays public and Guaranteed, so the missing verbs are a parity gap to close.

The sequencing is the point. Closing this gap BEFORE the app contract lands would hand-plumb a seventh write path — the exact disease 00172-00178 cure. Closing it AFTER doubles as the acceptance test for that cure: if each NoSQL verb is more than a thin adapter over `AppCommand → DoogatService → AppOutput`, the contract is still half-built and that finding goes back into the contract work.

A second inconsistency rides along: NoSQL reads are served from the redb mirror, which is best-effort by contract, while every other transport reads the SQLite index (re-grounded 2026-12-10):

- The mirror port is `NoSqlMirrorPort` (`ddb-core/src/traits.rs:357-370`).
- CRUD dual-writes the mirror and discards the result (`ddb-core/src/service/write_helpers.rs:253-254`, `ddb-core/src/service/delete.rs:90`).
- Every NoSQL read calls `open_nosql_fresh` (`ddb-core/src/service/utility.rs:139-145`).
- That call re-indexes every document into the mirror (`ddb-core/src/nosql.rs:145-164`), in one transaction since 2026-12-22. It upserts; it does not remove stale entries.
- Cost of that rebuild, measured 2026-12-22 (macOS, debug build, 21 documents, e2e test `integration_nosql_get_stays_bounded_while_compact_runs`): one read took 168 ms with one disk flush per document and takes 87 ms with one flush per rebuild. The cost grows with the number of documents (about 4 ms for each document in that measurement; one repository size only). The server runs NoSQL reads one at a time on the write-actor thread: 20 queued reads took 3.3 s before and 1.8 s after. On the Windows CI runner the 20 reads exceeded the 5 s limit of that test (nightly 49820103437). With one flush per rebuild the test passes on that runner (nightly 51306610353 and 51565850129, commit 5b83de5), so it has no ignore mark for Windows; the Windows time of each read is not known, because cargo hides the output of a test that passes.
- The input of the rebuild depends only on the HEAD commit: `list_doogats` reads the HEAD tree (`ddb-core/src/git_ops/repo_core.rs:323-337`) and `read_file` reads a blob of the HEAD tree (`ddb-core/src/git_ops/read.rs:25-37`).
- A listed file with no id makes the rebuild fail, so each NoSQL read fails (verified 2026-12-22 with the CLI scan command: the error is "validation: doogat has no id"). Such a file has a name that is not an id and no id in its frontmatter, for example a file notes.md in the ddb directory. This is against the rule that one bad file never fails the batch (`docs/src/technical/invariants.md`). The unit test `rebuild_commits_all_documents_or_none` in `ddb-core/src/nosql.rs` uses that failure as its trigger.

A Guaranteed interface backed by a best-effort store is parity drift in disguise. DECIDED (2026-09-05 backlog review): KEEP the redb mirror as the NoSQL read store and give it a defined, tested guarantee (rejected alternative: serve NoSQL reads from the SQLite index and retire the mirror's serving role); this PRD records that decision and implements the guarantee.

### Target Users
Downstream apps choosing the document-shaped HTTP interface (the positioning's "each downstream picks its access shape") that today silently cannot write through it; ddb maintainers who need a concrete measure of whether the app contract actually made transports cheap.

### Success Metrics
- `POST /nosql`, `PUT /nosql/{id}`, `DELETE /nosql/{id}` exist, route through the app contract, and pass the same golden CRUD workflow the other interfaces pass.
- Adapter thinness measured and recorded: each new verb's transport-layer code is a thin mapping (target: one screenful per verb, no business logic, no re-decided errors/warnings); a written note records the actual line counts as contract feedback.
- Error and warning shapes derive from the unified policy (00173) — byte-identical codes/redaction with REST for the shared error set.
- The read-store decision (keep the redb mirror, rejected alternative: the core index — decided 2026-09-05) is recorded in `design-decisions.md` with rationale, and NoSQL's freshness/consistency guarantee (write-then-read exact; the mirror write on the NoSQL write path is no longer best-effort) appears on the consistency contract page (00190).
- The CRUD conformance suite includes the NoSQL leg alongside CLI/GraphQL/REST.
- A NoSQL read with an unchanged HEAD reads no document from git (unit test `read_reads_no_document_when_head_is_unchanged`), and each of the 20 queued reads of `integration_nosql_get_stays_bounded_while_compact_runs` returns within 2 s.

## Functional Decomposition

### Capability: NoSQL write verbs
#### Feature: Create (POST /nosql)
- **Description**: create a doogat from a JSON document.
- **Inputs**: JSON body (type, fields, body content) matching the document shape the GET routes already serve.
- **Outputs**: 201 with the created document (canonical core result type serialized), warnings included per AppOutput.
- **Behavior**: map JSON → the same `CreateCommand` the REST/GraphQL adapters use (`ddb-core/src/app_contract/commands.rs:35`; there is no single command enum, each verb has its own command struct); no NoSQL-specific business logic; ID minting, locking, indexing all happen in core.

#### Feature: Update (PUT /nosql/{id})
- **Description**: update fields/body of an existing document.
- **Inputs**: id path param; JSON body of changed fields.
- **Outputs**: 200 with the updated document + AppOutput warnings; 404 via the unified policy when absent.
- **Behavior**: thin map to the contract update command; partial-update semantics identical to REST's update (same core command, same result).

#### Feature: Delete (DELETE /nosql/{id})
- **Description**: delete a document.
- **Inputs**: id path param.
- **Outputs**: HTTP 200 with the canonical DeleteResult/warnings envelope on success; 404 through the unified policy when absent. Broken-backlink warnings are preserved.
- **Behavior**: thin map to the contract delete command (00175's routed delete).

### Capability: Read-store coherence
#### Feature: Decide and align the NoSQL read store
- **Description**: the decision is made (keep the redb mirror as the NoSQL read store; 2026-09-05 backlog review); this feature records it and defines the guarantee: a NoSQL write is visible to the next NoSQL read (write-then-read exact), the mirror write on the NoSQL write path is no longer best-effort (a failed mirror write fails the request; this rule applies only to requests that arrive over NoSQL HTTP, and writes from every other transport keep the best-effort mirror write: the dual-write code is shared core today, so the design names how the NoSQL closure asks core for the strict rule), and a read no longer rebuilds the whole mirror each time (maintainer decision 2026-12-22, after the measurement in the Problem Statement). The mirror records the HEAD commit that its content reflects. A read compares that commit with the current HEAD. When they are equal, the read does no rebuild. When they differ, or when no commit is recorded, the read refreshes the mirror and records the new HEAD in the transaction of the refresh. The design chooses how to refresh after a change: only the changed paths from `diff_paths`, or a full rebuild; a full rebuild is the fallback when the diff fails. This is the freshness rule of the SQLite index (`rebuild_if_stale`), so a commit from another process or from outside ddb is visible at the next read, as it is today. A refresh skips a listed file that has no id and logs it; it does not fail the read. A refresh also removes mirror records whose source document is gone (today the rebuild only upserts), so a mirror delete that failed or never ran (a best-effort delete from another transport, a write from another process, or a commit made outside ddb) is repaired by the next read (hold stubs 00231 and 00232, triaged 2026-12-12).
- **Inputs**: mirror behavior today (best-effort dual-write, a full rebuild on each read), the 00190 consistency contract.
- **Outputs**: a `design-decisions.md` entry (decision, rationale, rejected alternative: serving from the SQLite index); the implementation aligned to it; the consistency page updated.
- **Behavior**: Phase 0 task records the decision + guarantee. Premise (re-grounded 2026-12-10): the redb mirror serves the three GET routes and the CLI scan command (`ddb-cli/src/commands/query.rs:106-120`), and it is best-effort. The guarantee covers both consumers. Re-check this at execution time; if other consumers have appeared, the guarantee must cover them (skip-and-report on a failed premise, never force).

### Capability: Cross-interface CRUD conformance
#### Feature: NoSQL leg of the golden CRUD workflow
- **Description**: the same create→read→update→delete workflow the other interfaces pass, executed against the NoSQL API.
- **Inputs**: the golden workflow definition used by existing conformance/parity tests.
- **Outputs**: a passing NoSQL conformance test; parity failures block, not warn.
- **Behavior**: drive the four verbs over HTTP; assert result fields against the canonical core result type; assert error/warning parity with REST for the shared set.

## Structural Decomposition

### Repository Structure

```
ddb-server/src/
├── nosql_api.rs        # Maps to: NoSQL write verbs (new POST/PUT/DELETE routes, thin adapters)
├── http_error.rs       # Maps to: NoSQL write verbs (unified policy rendering, already shared)
├── lib.rs              # Maps to: route registration under the auth middleware
└── capabilities.rs     # Maps to: nosql_http_crud flag
ddb-server/src/actor/
└── mod.rs              # Maps to: NoSQL write closures
ddb-server/tests/
├── nosql_crud_parity.rs       # NEW. Maps to: Cross-interface CRUD conformance (NoSQL leg)
├── error_parity.rs            # Maps to: error parity with REST
└── graphql_capabilities.rs    # Maps to: pinned flag order
ddb-core/src/nosql.rs   # Maps to: Read-store coherence (mirror serving role per the decision)
ddb-core/src/traits.rs  # Maps to: Read-store coherence (NoSqlMirrorPort contract per the decision)
ddb-core/src/service/
├── write_helpers.rs    # Maps to: mirror write becomes must-succeed on the NoSQL write path
├── delete.rs           # Maps to: mirror delete becomes must-succeed on the NoSQL write path
├── create.rs           # Maps to: NoSQL create path
└── utility.rs          # Maps to: NoSQL read entry points
tests/e2e/
├── main.rs             # Maps to: registers the new scenario module
├── health_capabilities.rs     # Maps to: pinned flag order
├── integration_nosql_during_compact.rs  # Maps to: Read-store coherence (limit of the queued NoSQL reads)
└── integration_nosql_crud.rs  # NEW: NoSQL CRUD over HTTP
tests/e2e/conformance/
├── driver_nosql.rs     # NEW: NoSQL HTTP conformance driver
├── mod.rs              # Maps to: registers driver_nosql
└── cross_driver_crud.rs       # Maps to: NoSQL leg of the golden workflow
docs/src/architecture/design-decisions.md  # Maps to: Read-store coherence (recorded decision)
docs/src/technical/
├── server.md               # Maps to: NoSQL API docs (verbs, shapes, consistency)
├── nosql.md                # Maps to: NoSQL index doc (API + Server Integration sections gain the write verbs)
├── consistency.md          # Maps to: NoSQL row of the consistency contract (page from 00190)
└── conformance-harness.md  # Maps to: module table + NoSQL driver row
docs/dev/project-management/audit-results/00192-nosql-adapter-thinness.md  # NEW: thinness measurement note
docs/dev/project-management/walkthroughs/
└── 00192-nosql-http-crud.md   # NEW: showboat walkthrough
CHANGELOG.md
```

### Module: nosql_api (ddb-server/src/nosql_api.rs)
- **Maps to capability**: NoSQL write verbs
- **Responsibility**: HTTP encoding only — JSON ↔ AppCommand/AppOutput; zero business logic, zero re-decided errors.
- **Exports**: the router with GET (existing) + POST/PUT/DELETE (new).

### Module: nosql + traits (ddb-core/src/nosql.rs, traits.rs)
- **Maps to capability**: Read-store coherence
- **Responsibility**: implement the defined redb guarantee (mirror kept as the read store; the NoSQL write path's mirror write becomes must-succeed).
- **Exports**: `RedbIndex`/`NoSqlMirrorPort` as decided.

### Module: conformance tests (ddb-server/tests/)
- **Maps to capability**: Cross-interface CRUD conformance
- **Responsibility**: pin the NoSQL leg of the golden workflow and error/warning parity.
- **Exports**: the `nosql_crud_parity` test suite.

### Module: capability publication (ddb-server/src/capabilities.rs)
- **Maps to capability**: NoSQL write verbs
- **Responsibility**: publish nosql_http_crud from the existing 00186 registry and verify its declared interface/build scope.
- **Exports**: the registry entry and matching handshake fixtures.

## Dependency Graph

### Foundation Layer (Phase 0)
No dependencies within this PRD (external: 00172-00178 + 00173; 00175, 00187 and 00190 run earlier in this backlog).

- **Read-store decision record**: the guarantee the write verbs must keep (redb mirror kept, decided 2026-09-05).

### Core Layer (Phase 1)
- **write verbs (POST/PUT/DELETE)**: Depends on [read-store decision] — writes must land in whatever store serves reads.

### Integration Layer (Phase 2)
- **conformance suite + docs + thinness note**: Depends on [write verbs].

## Implementation Phases

### Phase 0: Foundation
**Goal**: the read-store question is decided, not inherited.

**Tasks**:
- [ ] Record the read-store decision (keep the redb mirror; rejected alternative: the SQLite index) and its guarantee (write-then-read exact; mirror write no longer best-effort on the NoSQL write path) in `design-decisions.md`; re-check the premise that the mirror serves the three GET routes and the CLI scan command only (no deps) - Acceptance: decision entry exists with rationale, rejected alternative, and the stated guarantee; premise re-checked at execution time.

**Exit Criteria**: recorded decision; Phase 1 knows its target store.

### Phase 1: Core
**Goal**: the three write verbs, thin.

**Tasks**:
- [ ] Add POST/PUT/DELETE routes mapping JSON ↔ the contract commands/outputs, registered under the existing auth middleware; errors/warnings via the unified policy (depends on: Phase 0) - Acceptance: each verb works end to end; transport-layer diff per verb is a thin adapter (no business logic); error codes byte-match REST for the shared set; DELETE returns 200 with all broken-backlink warnings, and a clean delete carries an empty warnings array.
- [ ] Align the read path to the Phase 0 decision (retain redb and implement its defined write-then-read guarantee) so a NoSQL write is immediately visible to a NoSQL read (depends on: Phase 0) - Acceptance: write-then-read over NoSQL returns the write; the consistency guarantee is stated and tested; if git commits but mirror refresh fails, return a structured partial-progress failure identifying the committed write, preserve authoritative data, and make retry/read recovery explicit rather than implying the write never happened.
- [ ] Make the mirror rebuild remove records whose source document is gone: after the upsert pass, delete every mirror record whose id is not in the listed documents (depends on: Phase 0) - Acceptance: a unit test in the inline tests of `ddb-core/src/nosql.rs` indexes a document, removes it from the source, runs the rebuild, and then reads no record for that id and finds it in no type or tag scan; a record whose document still exists stays.
- [ ] Make the mirror rebuild skip a listed file that has no id: log it with `tracing::warn!` and continue, as the rebuild already skips a file that it cannot read or parse (depends on: Phase 0) - Acceptance: unit test `rebuild_skips_a_listed_file_without_an_id` in the inline tests of `ddb-core/src/nosql.rs`: a source with one document and one listed file with no id gives a rebuild that succeeds, indexes the document, and stores no record for the file. Remove the test `rebuild_commits_all_documents_or_none` in this task: its failure trigger is gone.
- [ ] Stop the full mirror rebuild on each NoSQL read: record the HEAD commit that the mirror reflects, do no rebuild when it equals the current HEAD, refresh when it differs or when none is recorded, and record the new HEAD in the transaction of the refresh (depends on: the two rebuild tasks above) - Acceptance: unit tests in the inline tests of `ddb-core/src/nosql.rs` with a source that counts its `read_file` calls: `read_reads_no_document_when_head_is_unchanged` (the second of two reads makes no `read_file` call), `read_refreshes_after_head_changes` (a document that the source gains with a new HEAD is returned by the next read, and a document that the source loses is gone), `read_rebuilds_when_no_head_is_recorded`. In `tests/e2e/integration_nosql_during_compact.rs` lower the limit of each of the 20 queued reads from 5 s to 2 s; the test `integration_nosql_get_stays_bounded_while_compact_runs` passes with that limit. If that test has an ignore mark for Windows with the reason "PRD 00192", remove the mark. Update the paragraph on the read rebuild in `docs/src/technical/nosql.md` and the sentence "every read re-indexes all documents" in `docs/src/technical/server.md`.

**Exit Criteria**: full CRUD over NoSQL HTTP, coherent with its read store.

### Phase 2: Integration
**Goal**: parity pinned, thinness measured, docs landed.

**Tasks**:
- [ ] Add the NoSQL leg to the CRUD conformance suite (golden workflow + error/warning parity with REST). This includes building the harness's NoSQL HTTP driver (`tests/e2e/conformance/`; the REST driver is added by 00175, earlier in this backlog) (depends on: Phase 1) - Acceptance: conformance green; parity asserted, not eyeballed; the NoSQL create honors `on_conflict` and returns the `existed` indicator identically to REST (the 00187 capability rides the shared `CreateCommand` — pinned, not assumed).
- [ ] Record the adapter thinness measurement (lines per verb, any business logic found) as contract feedback in `docs/dev/project-management/audit-results/00192-nosql-adapter-thinness.md`; if any verb exceeded a thin adapter, record the finding against the contract work in the same note (depends on: Phase 1) - Acceptance: the note exists with actual numbers; each overrun is a named finding in the note, not swallowed. No GitHub issue is created by the loop.
- [ ] Author the scenarios in the Rust e2e harness (`tests/e2e/`; the shell harness was removed by 00171) covering NoSQL CRUD over HTTP, a showboat walkthrough for the NoSQL API, docs updates (`server.md` + consistency page NoSQL row), and a CHANGELOG entry (depends on: Phase 1) - Acceptance: e2e scenarios + walkthrough + docs + CHANGELOG landed; push `master`. Include the `nosql_http_crud` registry addition (appended, see Capability registry) and update the two literal pinned-order tests (see Capability registry); Acceptance also requires the flag to match compiled availability and the implemented workflow.

**Exit Criteria**: conformance + measurement + scenarios + docs landed.

## Test Strategy

**Validation:** per-task local gates are `cargo build`, `cargo clippy --workspace --all-targets`, and `cargo test-ci`, including colocated unit regressions. `cargo test-ci` runs lib and bin targets only: a test that a task adds or changes under `ddb-server/tests/` or `ddb-core/tests/` is run by name in that task (`cargo test -p ddb-server --test NAME`, the same form for ddb-core). Author required e2e/integration/conformance scenarios and executable walkthroughs; their heavy execution belongs to Tier 2 CI, not the per-task gate. Retain only CLAUDE.md's conditional e2e run for Claude-routed tasks deleting/replacing code paths. Walkthrough creation uses showboat; any verification uses `dev/bin/safe-showboat-verify`, never the project root. This backlog assumes 00171 has completed the shell-to-Rust harness migration.

### Critical Scenarios
- **Happy path**: POST a document, GET it, PUT a field, GET again, DELETE, GET → Expected: 201/200/200/200/200/404, results matching the canonical core type at every step.
- **Edge case**: PUT to a nonexistent id and POST with an invalid type → Expected: 404 and validation error respectively, codes and redaction byte-identical to REST's for the same inputs.
- **Error case**: a write that produces core warnings (e.g. unknown field per current policy) → Expected: the warning surfaces in the NoSQL response exactly as AppOutput carries it — never dropped.

## Risks

- **Contract not actually thin**: the verbs might need real logic in the adapter, revealing 00172-00178 gaps. Mitigation: that is a designed-for outcome — measure, file against the contract, do not absorb the logic into the transport.
- **Mirror consistency trap**: keeping redb as the read store (decided) makes write-then-read coherence depend on the dual-write — so the dual-write stops being best-effort on the NoSQL write path. Mitigation: the write-then-read test; the HEAD comparison on each read (`open_nosql_fresh`) is the cross-process freshness floor.
- **A wrong HEAD record gives stale reads with no error**: the read trusts the recorded commit. Mitigation: the refresh writes the documents and the recorded commit in one transaction; a mirror write on a write path does not move the recorded commit unless the design proves that the mirror then reflects the new HEAD; the three unit tests of the task pin the unchanged, changed and unrecorded cases.
- **Experimental-label expectations**: the API is labeled experimental (`ddb-cli/src/main.rs:444,449,458`); adding writes changes its weight. Mitigation: docs task states the interface's status explicitly after this PRD (drop or keep the label deliberately).

**Capability registry (from 00186, on master):** append nosql_http_crud to the FLAGS list in `ddb-server/src/capabilities.rs`, after the last flag present at execution (earlier PRDs in this backlog also append flags; do not hard-code a count or a line number). The list is in stable insertion order, not sorted. Two tests pin the exact order with a literal `EXPECTED_FLAGS` list: the unit test in `ddb-server/src/capabilities.rs` and `tests/e2e/health_capabilities.rs`. Extend both. `ddb-server/tests/graphql_capabilities.rs` compares the served flags with the registry and needs no edit (grounded 2026-12-12). Also append the flag to the literal example in `docs/src/technical/server.md` (the paragraph that starts with `Ready response includes`); no test pins that example. Publish the flag only with this implemented surface; document the applicable interface/workflow and compile-time availability. Internal refactors and tests are not separate flags.

## Transport Impact

- **CLI**: Guaranteed — unchanged; shares the contract commands.
- **GraphQL**: Guaranteed — unchanged; parity reference for warnings.
- **REST**: Guaranteed — unchanged; parity reference for error shapes.
- **PgWire**: Guaranteed — unchanged.
- **FFI**: Guaranteed — unchanged (00177 owns its contract routing).
- **NoSQL HTTP**: Guaranteed — gains create/update/delete; reaches the CRUD baseline; consistency guarantee documented.
- **Cross-interface conformance plan**: the golden CRUD workflow runs on CLI, GraphQL, REST, and NoSQL with the same assertions; error/warning parity NoSQL↔REST pinned in tests; the thinness measurement feeds back into the contract work. jink impact: none directly today (jink uses GraphQL); the platform stops carrying a public interface that silently cannot write.
