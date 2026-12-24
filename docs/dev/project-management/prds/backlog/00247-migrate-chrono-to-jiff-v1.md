---
default_model: sonnet
model_tier_rationale: mechanical library swap behind format-pinning tests written first; the pins carry the risk, not the swap
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Migrate ddb's direct chrono use to jiff

**Priority:** P2 (supply-chain hygiene; CI policy) · **Roadmap:** appended 2026-12-10 · **Depends on:** nothing in this backlog.

Source: `docs/dev/project-management/audit-results/backlog-review-2026-12-10.md` ("Follow-up pass", Advisories). Maintainer decision 2026-12-10: ignore RUSTSEC-2026-0543 in `deny.toml` now, and migrate with this PRD, which deletes the ignore.

- New symbols: `time_fmt`, `now_rfc3339`, `rfc3339_utc`, `today_local_ymd`, `jiff`
- New dependency: the jiff crate (in no lockfile yet).

## Overview

### Problem Statement

RUSTSEC-2026-0543 marks `chrono` unmaintained, with no safe upgrade; the advisory recommends `jiff` or `time`. CI's cargo-deny (0.22.2 on 2026-12-10) fails the "Dependency policy" step on `chrono` because ddb depends on it directly; the transitive `chrono` under `pgwire` and `postgres-types` is not flagged. The ignore entry in `deny.toml` keeps CI green until this PRD removes the direct use.

`chrono` writes strings that ddb persists or shows: doogat IDs (local time, `%Y%m%d%H%M%S`), RFC 3339 stamps in node files, bundle manifests, index metadata and the updater state, git commit times, log-entry dates, and compaction names. A library swap that changes one byte of these strings changes stored data or public output. So the strings are the contract, and tests pin them before the swap.

### Target Users

ddb maintainers (CI policy) and every downstream app that reads ddb IDs and timestamps (output must not change).

### Success Metrics

- `chrono` is not a direct dependency of any workspace crate: `cargo tree -i chrono --workspace -e normal,dev --depth 1` lists only `pgwire` and `postgres-types` as dependents.
- The `RUSTSEC-2026-0543` ignore entry is gone from `deny.toml`. Tier 2 evidence, pending after the PRD-end push: the CI "Dependency policy" step passes. The loop records it as pending and does not wait for it.
- Every pinned format test passes before and after the swap with unchanged expected strings.

## Functional Decomposition

### Capability: Format pins

#### Feature: Pinned time strings
- **Description**: tests that fix today's exact `chrono` output for every persisted or public time string, written before the swap.
- **Inputs**: fixed instants (seconds and nanoseconds since the epoch, a fixed UTC offset) so the tests are deterministic.
- **Outputs**: unit tests that pass on the `chrono` code and keep passing, unchanged, on the `jiff` code.
- **Behavior**: pin (1) the RFC 3339 UTC stamp shape that `to_rfc3339()` writes today (expected: offset written as `+00:00`, not `Z`, with chrono's automatic fraction digits (unverified library claim)); (2) the commit-time string from `format_git_time` (`ddb-core/src/git_ops/read.rs:264`) for a commit with a non-zero offset; (3) the ID string `%Y%m%d%H%M%S` and the one-second step in `unique_ids` (`ddb-core/src/sql_engine/mod.rs:136`); (4) the three input formats that `parse_date_to_naive` accepts (`ddb-core/src/indexer/graph/staleness.rs:6`) plus one rejected string; (5) that the `last_sync` parse (`ddb-core/src/sync_manager/mod.rs:719`) and the updater `last_check` parse (`ddb-cli/src/updater.rs:109`) accept both the `+00:00` and the `Z` form.

### Capability: Library swap

#### Feature: Shared time helpers
- **Description**: one small module owns the strings that several call sites write.
- **Inputs**: the current time, or a fixed instant for tests.
- **Outputs**: `now_rfc3339()` (8 call sites), `rfc3339_utc(secs, nanos)` (the deterministic form the pins use), `today_local_ymd()` (3 call sites).
- **Behavior**: the signatures use only `i64`, `u32` and `String`, so the Phase 0 pins call the same functions before and after the swap.

#### Feature: jiff at every call site
- **Description**: replace every direct `chrono` use with `jiff` and drop `chrono` from all three crates.
- **Inputs**: the call sites listed under Structural Decomposition.
- **Outputs**: the same strings and the same date arithmetic results.
- **Behavior**: IDs keep local time (`chrono::Local` becomes jiff's system time zone); `format_git_time` keeps the commit's own offset; the server event `timestamp` field (never read today) becomes a jiff Timestamp.

### Capability: Policy cleanup

#### Feature: Remove the advisory ignore
- **Description**: delete the `RUSTSEC-2026-0543` entry from `deny.toml` once no workspace crate depends on `chrono` directly.
- **Inputs**: the migrated workspace.
- **Outputs**: `deny.toml` without the ignore.
- **Behavior**: delete the entry. cargo-deny is not installed on this host (checked 2026-12-12), so the loop runs no local cargo-deny check. The CI result arrives after the PRD-end push. If CI's cargo-deny then flags the transitive `chrono`, restoring the entry with a `reason` that names the transitive path is a follow-up outside this PRD's loop.

## Structural Decomposition

### Repository Structure

```text
ddb-core/src/time_fmt.rs                       # NEW. Maps to: Shared time helpers
ddb-core/src/lib.rs                            # Maps to: Shared time helpers (module wiring)
ddb-core/src/parser/mod.rs                     # Maps to: jiff at every call site (ID minting)
ddb-core/src/sql_engine/mod.rs                 # Maps to: jiff at every call site (batch ID step)
ddb-core/src/sql_engine/tests.rs               # Maps to: Pinned time strings
ddb-core/src/sync_manager/mod.rs               # Maps to: jiff at every call site
ddb-core/src/indexer/mod.rs                    # Maps to: jiff at every call site
ddb-core/src/indexer/graph/
├── staleness.rs                               # Maps to: jiff at every call site
└── health.rs                                  # Maps to: jiff at every call site
ddb-core/src/indexer/tests/graph_tests.rs      # Maps to: Pinned time strings
ddb-core/src/git_ops/read.rs                   # Maps to: jiff at every call site
ddb-core/src/git_ops/tests.rs                  # Maps to: Pinned time strings
ddb-core/src/bundle/mod.rs                     # Maps to: jiff at every call site
ddb-core/src/compaction/mod.rs                 # Maps to: jiff at every call site
ddb-core/src/service/
├── create.rs                                  # Maps to: jiff at every call site
└── batch.rs                                   # Maps to: jiff at every call site
ddb-core/tests/id_mint_collision.rs            # Maps to: jiff at every call site
ddb-core/tests/raw_create_mint_collision.rs    # Maps to: jiff at every call site
ddb-core/Cargo.toml                            # Maps to: jiff at every call site
ddb-server/tests/graphql_orderby_base_fields_t158.rs  # Maps to: jiff at every call site (a comment names the old crate; reword it)
ddb-server/src/events.rs                       # Maps to: jiff at every call site
ddb-server/src/actor/event.rs                  # Maps to: jiff at every call site
ddb-server/Cargo.toml                          # Maps to: jiff at every call site
ddb-cli/src/updater.rs                         # Maps to: jiff at every call site
ddb-cli/src/main.rs                            # Maps to: jiff at every call site
ddb-cli/Cargo.toml                             # Maps to: jiff at every call site
Cargo.lock                                     # Maps to: jiff at every call site
deny.toml                                      # Maps to: Remove the advisory ignore
```

### Module: time_fmt (ddb-core/src/time_fmt.rs)
- **Maps to capability**: Library swap
- **Responsibility**: write the RFC 3339 UTC stamp and the local `%Y-%m-%d` date that several call sites persist.
- **Exports**:
  - `now_rfc3339()` - the current instant as today's RFC 3339 UTC shape
  - `rfc3339_utc(secs, nanos)` - the same shape for a fixed instant
  - `today_local_ymd()` - today's local date as `%Y-%m-%d`

### Module: call sites (ddb-core, ddb-server, ddb-cli)
- **Maps to capability**: Library swap
- **Responsibility**: ID minting (`ddb-core/src/parser/mod.rs:317`, `ddb-core/src/sql_engine/mod.rs:137`), date math (`ddb-core/src/indexer/graph/health.rs:219`, `ddb-core/src/sync_manager/mod.rs:711`), commit time (`ddb-core/src/git_ops/read.rs:264`), compaction name (`ddb-core/src/compaction/mod.rs:11`), server events (`ddb-server/src/events.rs:18`).
- **Exports**: none new; signatures change only where a `chrono` type was in a private signature (`parse_date_to_naive`, `doogat_event`).
- **Call-site list**: grounded 2026-12-10. Earlier PRDs in this backlog can add or move a use (00199 changes the index stamp). The list that counts is what `rg "chrono::|use chrono" --glob "*.rs"` finds at execution.

### Module: deny policy (deny.toml)
- **Maps to capability**: Policy cleanup
- **Responsibility**: no ignore entry once the direct use is gone.
- **Exports**: none.

## Dependency Graph

### Foundation Layer (Phase 0)
No dependencies - built first.

- **format pins**: the tests that freeze today's strings; written against `chrono`.
- **time_fmt**: the helpers, first implemented with `chrono`.

### Core Layer (Phase 1)
- **call sites**: Depends on [format pins, time_fmt]

### Integration Layer (Phase 2)
- **deny policy**: Depends on [call sites]

## Implementation Phases

### Phase 0: Foundation
**Goal**: today's strings frozen by tests, and the shared helpers in place, all still on `chrono`.

**Tasks**:
- [ ] Add `time_fmt` with `now_rfc3339`, `rfc3339_utc` and `today_local_ymd` (implemented with `chrono`), and route the 8 RFC 3339 call sites and the 3 local-date call sites through them (no deps) - Acceptance: unit tests in `ddb-core/src/time_fmt.rs` pin `rfc3339_utc` for a whole second and for a fractional second to the exact strings `chrono` writes today; `cargo test-ci` passes; `rg "to_rfc3339\(\)" ddb-core/src ddb-cli/src` matches only `ddb-core/src/time_fmt.rs` and `ddb-core/src/git_ops/read.rs`.
- [ ] Pin the remaining strings: `format_git_time` for a commit at a fixed time with offset +01:00 (`ddb-core/src/git_ops/tests.rs`); the `unique_ids` one-second step across a minute boundary (`ddb-core/src/sql_engine/tests.rs`); `parse_date_to_naive` for its three formats and one rejected string, compared through the date's `%Y-%m-%d` text; the `last_sync` and `last_check` parses for both the `+00:00` and the `Z` form (no deps) - Acceptance: every new test passes on the `chrono` code; each assertion compares a literal expected string or a boolean, never a value computed by the library under test.

**Exit Criteria**: the pins pass on `chrono`; Tier 1 green.

### Phase 1: Core
**Goal**: every direct `chrono` use replaced by `jiff`.

**Tasks**:
- [ ] Add `jiff` to the three crates, replace every `chrono` use in production and test code (including the `time_fmt` internals), and remove `chrono` from the three `Cargo.toml` files (depends on: Phase 0) - Acceptance: every Phase 0 pin passes with its expected string unchanged; `cargo build`, `cargo clippy --workspace --all-targets` and `cargo test-ci` pass; `cargo test -p ddb-core --test id_mint_collision --test raw_create_mint_collision` passes (`cargo test-ci` does not run these two integration tests); `rg "chrono::|use chrono" --glob "*.rs"` finds nothing, comments included; `cargo tree -i chrono --workspace -e normal,dev --depth 1` lists only `pgwire` and `postgres-types`.
- [ ] Check the local-time ID against the system clock (depends on: Phase 0) - Acceptance: in a temp directory (never the project root), the first 10 digits of an ID that `target/debug/ddb create` mints equal the output of `date +%Y%m%d%H` read in the same minute; the commands and both values are recorded in the task's completion notes.

**Exit Criteria**: no direct `chrono` use; every pin unchanged and green.

### Phase 2: Integration
**Goal**: the deny policy back to no ignore entries.

**Tasks**:
- [ ] Delete the `RUSTSEC-2026-0543` ignore entry from `deny.toml` (depends on: Phase 1) - Acceptance: `deny.toml` has no `ignore` entry under `[advisories]`; `cargo tree -i chrono --workspace -e normal,dev --depth 1` lists only `pgwire` and `postgres-types`; the completion notes say that the CI "Dependency policy" step is pending Tier 2 evidence.

**Exit Criteria**: no ignore entry and no direct `chrono` dependency. The CI "Dependency policy" result after the push is Tier 2 evidence; a red result is a follow-up, not a reason to keep this PRD open.

## Test Strategy

**Validation:** per-task local gates are `cargo build`, `cargo clippy --workspace --all-targets`, and `cargo test-ci`. The Phase 0 pins are the regression net; they must not be edited in Phase 1. Claude-routed tasks that replace code paths also run `cargo test -p ddb-e2e` (CLAUDE.md).

### Critical Scenarios
- **Happy path**: a node sync writes `last_sync` → the stored string has today's exact shape (pinned by `rfc3339_utc`).
- **Edge case**: `unique_ids` crosses a minute boundary (`...5959` → next minute `...0000`) → the IDs follow the same carry as before.
- **Error case**: `parse_date_to_naive` gets a malformed date → `None`, as today; `last_sync` that does not parse → the existing debug log path, no panic.

## Risks

- **Local time zone lookup differs**: `jiff` finds the system zone in its own way; where it fails it may fall back to UTC (unverified library claim), which would shift new IDs by the UTC offset. Mitigation: the Phase 1 clock check on this host; the per-push CI job runs the ID tests on Linux, and the nightly full-validation jobs run them on macOS and Windows.
- **RFC 3339 shape drift**: `jiff` writes `Z` for UTC by default (unverified library claim), while today's stored stamps use `+00:00`. Mitigation: `rfc3339_utc` writes the pinned shape explicitly; readers keep accepting both forms.
- **Transitive chrono stays**: `pgwire` and `postgres-types` still pull `chrono`. This PRD does not remove it; the Phase 2 task handles a CI policy that still flags it.

## Transport Impact

No transport changes behavior: CLI, GraphQL, REST, PgWire, FFI and NoSQL HTTP return the same IDs and time strings, which the Phase 0 pins prove at the shared helpers and call sites. The server event `timestamp` field is internal (no transport reads it). No conformance fixture changes.
