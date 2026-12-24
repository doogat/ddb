---
design: run
catchup: force
default_model: sonnet
model_tier_rationale: deletions and a gated migration with named regression tests; the classifier escalates contract edits; catchup forced because 00183 splits crdt_resolver.rs and git_ops/mod.rs
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Prune dead abstractions and close small fail-loud gaps

**Priority:** hygiene · **Roadmap:** appended 2026-07-16 (last) · **Depends on:** none (each requirement independent; 00183 is done and the line refs below were re-grounded 2026-12-10). (`design: run` since the 2026-12-12 backlog review: the `updated_at` item needs a named mechanism, see its Module block. The other items are independent micro-fixes; the design gives each one line.)

Source: `docs/dev/project-management/audit-results/evolution-assessment-2026-07-16.md` F13, L4-L9 (lenses 1, 2, 6).

- New symbols: `data_key_plural`

## Problem

The assessment's simplification and safety lenses surfaced a cluster of small, independent items: dead abstractions, a trust-destroying auto-migration behavior (`GitRepo::open` commits a migration file into ANY repo it is pointed at — the stray `.ddb-version` at ddb's own source root is the proof), duplicated micro-helpers, and silent-failure edges. None justifies its own PRD; together they are one session of cleanup that removes ~120 LOC and closes three fail-loud gaps.

## Solution

One pass of independent, individually-tested fixes: gate the auto-migration on positive ddb-repo evidence, delete the two dead traits, make the corrupt-config path fail loud, settle the `updated_at` semantics, dedupe the micro-helpers, and document the gitfile-layout lock limitation.

## Requirements

### Must have

- `GitRepo::open` (`ddb-core/src/git_ops/repo_core.rs:67-136`, with its version check and migration helpers) performs the v0→v1 auto-migration ONLY when the repo shows positive ddb evidence (`ddb/` present in HEAD); opening a non-ddb git repo performs no write and no error on read paths. Premise: `.ddb-version` at ddb's source root is auto-migration pollution, not a live marker (it was cleaned in commit 28a37ea and auto-recommitted in e3306a3; it is tracked at the source root on 2026-12-10) — re-check at execution; after the gate lands, remove the stray file. Regression test: opening a non-ddb repo writes nothing; a genuine v0 ddb repo (has `ddb/` in HEAD, no `.ddb-version`) still migrates.
- Dead trait `TypedMaterializationPort` deleted (zero consumers, both methods already on `IndexPort`):
  - trait: `ddb-core/src/traits.rs:336-355`
  - pass-through impl: `ddb-core/src/indexer/ports.rs:328-344`
  - docs that list it, to update: `docs/src/architecture/modules.md:13-14,74`
- Dead trait `ConflictResolver` and never-constructed `DefaultResolver` deleted:
  - trait: `ddb-core/src/traits.rs:397-404`
  - struct and impl: `ddb-core/src/crdt_resolver/mod.rs:23-34`
  - docs rows to update: `docs/src/architecture/modules.md:13,74,79`
  - also grounded 2026-12-12: the trait bullet in docs/src/technical/walkthrough.md and the module comment at the top of ddb-core/src/indexer/ports.rs name the removed traits; update both. Remove the imports that the deletions orphan (the clippy gate shows them).
  - The sole production caller uses the free function `resolve_conflicts` (`ddb-core/src/sync_manager/mod.rs:551`).
- `set_auto_maintenance` stops silently replacing a corrupt config (`ddb-core/src/service/ops.rs:62-63`): the default-on-error config load there propagates the TOML parse error instead. Unit test with malformed TOML.
- `SearchResult.updated_at` DECIDED (2026-09-05 backlog review): derive it from the git commit time of the file's last change, resolved at index time. A unit test pins that an externally committed edit sets the value to that commit's time; document the semantic and the reindex cost (one revwalk per file) in `docs/src/technical/indexer.md` + `docs/src/guide/building-apps.md`; CHANGELOG `Changed` (public field semantic on every hit-serving transport). Current state (re-grounded 2026-12-10):
  - The index stamps the current time at index time (`ddb-core/src/indexer/mod.rs:287`).
  - It stores that value in the `updated_at` column (`ddb-core/src/indexer/mod.rs:292`).
  - Search reads it back (`ddb-core/src/indexer/search/mod.rs:460`).
  - The reusable building block is `revision_date` (`ddb-core/src/git_ops/read.rs:214`).
  - `resolve_last_date` (`ddb-core/src/indexer/graph/staleness.rs:24-39`) is NOT reusable for this: it is private to the graph module and takes the stored value as its last fallback.
  - The same stored value also feeds the materialized type tables (`ddb-core/src/indexer/materialize/rows.rs:126-135`).
  - The same stored value is read by `lookup_updated_at` (`ddb-core/src/indexer/resolve.rs:21`).
  - `docs/src/technical/data-model.md:186` documents the field as the last-indexed timestamp. Update that text.
  - Fallback (decided 2026-12-10): when the file has no commit yet, keep the index time.

### Nice to have

- Micro-dedupe: keep one `capitalize` per crate or move to core (`ddb-server/src/schema/base_types/naming.rs:3` vs `capitalize_first` at `ddb-core/src/consistency/mod.rs:354`); rename `pluralize` → `data_key_plural` with a contract comment (its "boxs" English is load-bearing for stored data keys — do NOT fix the English; `pluralize_preserving_case` stays the display pluralizer). Note `pluralize`/`capitalize` live in ddb-server, `capitalize_first` in ddb-core.
- Dropped item (grounding 2026-08-14): the previously-listed CLI duplicate date defaulting does not exist. Date defaulting lives only in core (`ddb-core/src/service/create.rs:232`, `ddb-core/src/service/batch.rs:345`).
- Document the gitfile-layout lock limitation in a new "Known limitations" section of `docs/src/technical/git-ops.md` (the file has no such section today). The limitation: `write_lock::acquire` is layout-agnostic since commit f9c1e26, but the repo write path (`ddb-core/src/git_ops/repo_core.rs:230-234`) passes `<repo>/.git` as the lock dir, and creating that directory fails when `.git` is a gitfile; worktree/submodule checkouts fail loud on every write.
- While touching the lock code, check whether the fs2 crate can be replaced by its maintained fork fs4 as a drop-in (unverified library claim), and switch only if it is. The loop adds no dependency that is not already in the local cargo registry cache; if fs4 is not available offline, retain fs2 and record why.

## Implementation

### Module: git_ops open/migration (ddb-core/src/git_ops/repo_core.rs)
- **Location**: `ddb-core/src/git_ops/repo_core.rs`, `ddb-core/src/git_ops/tests.rs`, the stray `.ddb-version` file at the source root, `CHANGELOG.md`
- **Responsibility**: evidence-gated auto-migration; no writes into non-ddb repos.
- **Exports**: `GitRepo::open` (same signature, gated behavior).

### Module: dead-trait removal (ddb-core/src/traits.rs, ddb-core/src/indexer/ports.rs, ddb-core/src/crdt_resolver/mod.rs)
- **Location**: `ddb-core/src/traits.rs`, `ddb-core/src/indexer/ports.rs`, `ddb-core/src/crdt_resolver/mod.rs`, `docs/src/architecture/modules.md`
- **Responsibility**: pure deletions; no behavior change (nothing consumes them).
- **Exports**: none added; `TypedMaterializationPort`, `ConflictResolver`, `DefaultResolver` removed.

### Module: ops + docs (ddb-core/src/service/ops.rs, docs/src/technical/)
- **Location**: `ddb-core/src/service/ops.rs`, `docs/src/technical/git-ops.md`, `docs/src/technical/indexer.md`, `docs/src/technical/data-model.md`, `docs/src/guide/building-apps.md`
- **Responsibility**: fail-loud config load; `updated_at` + gitfile-limitation documentation.
- **Exports**: `set_auto_maintenance` (error-propagating).

### Module: updated_at derivation (ddb-core/src/indexer/mod.rs)
- **Location**: `ddb-core/src/indexer/mod.rs`, `ddb-core/src/indexer/rebuild.rs`, `ddb-core/src/indexer/tests/mod.rs`, `ddb-core/src/service/write_helpers.rs` (only if the index call needs the repo handle)
- **Responsibility**: stamp the stored value from the git commit time, with the index-time fallback.
- **Mechanism facts (grounded 2026-12-12)**: `index_doogat` takes the parsed doogat only; it has no repo handle. It is a trait method with an implementation in ddb-core/src/indexer/ports.rs, a mock in ddb-core/src/service/mock_index_tests.rs and about 30 production call sites. On the write paths the file was committed just before the index call, so the index time already equals the commit time to the second. The paths that index a file committed earlier are the rebuild and reindex paths in ddb-core/src/indexer/rebuild.rs, and they hold the repo. The design names the mechanism; the candidate is to look up the commit time on those paths only and leave the trait method unchanged. If the design changes the trait method, it lists every caller and adds those files to this Location.
- **Exports**: no new public symbol.

### Module: micro-dedupe and e2e (optional items and scenarios)
- **Location**: `ddb-server/src/schema/base_types/naming.rs`, `ddb-core/src/consistency/mod.rs`, `ddb-core/Cargo.toml`, `tests/e2e/main.rs`, `tests/e2e/integration_hygiene_fixes.rs` (new), `docs/dev/project-management/walkthroughs/00199-hygiene-fixes.md` (new, written through showboat)
- **Responsibility**: behavior-preserving dedupe; authored e2e scenarios and the walkthrough.
- **Exports**: `data_key_plural` (renamed from `pluralize`).

### Dependencies
- git_ops gate: no dependencies (foundation; the stray-file removal depends on the gate landing first).
- dead-trait removal, ops fail-loud, micro-dedupe, docs: independent of each other and of the gate.

## Tasks

### Phase 0: Foundation
- [ ] Gate `GitRepo::open` auto-migration on `ddb/` present in HEAD; regression tests both directions (non-ddb repo untouched; genuine v0 ddb repo still migrates); CHANGELOG `Fixed` - Acceptance: both tests pass, the non-ddb test fails on old code.
- [ ] Re-check the source-root .ddb-version premise after the gate lands; remove it only if present and verified as pollution, otherwise skip and report (depends on: the gate) - Acceptance: a fresh open of a non-ddb fixture writes nothing; the note records whether the source-root marker was absent, removed as pollution, or retained with evidence of legitimate use.

### Phase 1: Core
- [ ] Re-check consumers/constructors of TypedMaterializationPort, ConflictResolver, and DefaultResolver at execution; delete only still-unused abstractions and update modules.md (no deps) - Acceptance: workspace builds and existing behavior is preserved; rg confirms no removed-symbol consumers; any newly used abstraction is retained with the changed premise reported.
- [ ] Propagate the config parse error in `set_auto_maintenance`; unit test with malformed TOML - Acceptance: corrupt config errors loudly instead of being replaced; test fails on old code.
- [ ] Derive `SearchResult.updated_at` from git commit time at index time; document the semantic + reindex cost; CHANGELOG `Changed` - Acceptance: a test pins that an externally committed edit sets `updated_at` to that commit's time; a second test pins the index-time fallback for a file with no commit; docs state the semantic and the cost.
- [ ] Update indexer/building-apps guidance and compatibility notes for updated_at, document non-ddb open and corrupt-config failures, and author e2e scenarios plus a showboat walkthrough for these user-facing fixes (depends on: their implementation tasks) - Acceptance: documentation and executable demo describe actual behavior; e2e scenarios are authored for CI, and semantic changes are recorded in CHANGELOG.

### Phase 2: Integration
- [ ] Optional micro-dedupe (capitalize, pluralizer rename with contract comment) - Acceptance: behavior-preserving; existing suites green; the data-key contract comment explains why "boxs" stays.
- [ ] Optional gitfile-limitation docs + fs2/fs4 equivalence check; change the dependency only if build/locking behavior is proven equivalent, otherwise retain fs2 and record why; apply CLAUDE.md's conditional e2e deletion safety net in Claude-routed sessions (this PRD deletes code paths per CLAUDE.md) - Acceptance: docs landed; fs decision recorded; e2e green.

## Success Criteria

**Validation:** per-task local gates are `cargo build`, `cargo clippy --workspace --all-targets`, and `cargo test-ci`, including colocated unit regressions. `cargo test-ci` runs lib and bin targets only: a test that a task adds or changes under `ddb-server/tests/` or `ddb-core/tests/` is run by name in that task (`cargo test -p ddb-server --test NAME`, the same form for ddb-core). Author required e2e/integration/conformance scenarios and executable walkthroughs; their heavy execution belongs to Tier 2 CI, not the per-task gate. Retain only CLAUDE.md's conditional e2e run for Claude-routed tasks deleting/replacing code paths. Walkthrough creation uses showboat; any verification uses `dev/bin/safe-showboat-verify`, never the project root. This backlog assumes 00171 has completed the shell-to-Rust harness migration.

- Opening a non-ddb repo never writes; the stray `.ddb-version` is gone and stays gone.
- Two dead traits removed with zero behavior change; corrupt config fails loud; `updated_at` derived from git commit time and documented; optional micro-dedupe and lock/dependency work completed or explicitly skipped with rationale.
- Tier 1 green; e2e green.

## Transport Impact

No public wire SHAPE changes on CLI/GraphQL/REST/PgWire/FFI/NoSQL HTTP; `SearchResult.updated_at` changes MEANING (git commit time instead of index stamp) on every hit-serving transport — additive semantic change, CHANGELOG'd. The same stored value also reaches the materialized type-table column, read results that carry it, and the staleness fallback, so those change meaning together (see the current-state list in Requirements). The other observable behavior changes are the fixes themselves: opening a non-ddb repo now performs no write (CLI-adjacent, CHANGELOG'd); a corrupt maintenance config now errors instead of being silently replaced (CLI-facing, CHANGELOG'd). Cross-interface conformance plan: not applicable — no new capability surface; the regression tests above are the guard.
