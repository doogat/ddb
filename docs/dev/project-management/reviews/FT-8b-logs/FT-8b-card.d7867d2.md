# FT-8b render kept-verbatim collision losers on CLI and GraphQL

## Goal

After FT-8a is reviewed and committed, make the verbatim fold visible on every
interface that renders `SyncReport`, prove it end to end, and document it.

1. `ddb sync` prints `  collision losers kept verbatim: N` only when the list
   is non-empty, then one `    {old_path} -> {new_path}` line per record.
   `ddb bundle import` prints the same lines through the same helper.
2. The GraphQL `sync` mutation result gains `collisionLosersKeptVerbatim:
   [CollisionLoserKeptVerbatim!]!` with `{ oldId, oldPath, newPath }`,
   mirroring the core vector field for field.
3. An e2e scenario proves one-round convergence through the CLI and the same
   record through GraphQL.
4. sync.md, invariants.md I1 and the CHANGELOG describe the two-branch rule;
   walkthrough 00203 (whose failing A used a frontmatter-less loser) is
   re-recorded, and a 00204 walkthrough shows the fold.

Scope source: PRD 00204 Phase 2. Prepared 2026-09-30 at a3e2dbc; re-based
2026-10-02 onto d7867d2 (FT-8a landed). Card-refresh drift is listed at the
end under "Refresh 2026-10-02".

## Tests

`tests/e2e/collision.rs` (module already registered):

- add_add_collision_with_frontmatterless_loser_converges_in_one_sync: two
  nodes commit the same `ddb/{id}.md`, the losing side without frontmatter.
  `ddb sync` on the resolving node exits 0 and prints the verbatim lines;
  both files exist; the frontmatter-less bytes on disk are unchanged; a
  second `ddb sync` reports nothing new.
- graphql_sync_reports_the_same_kept_verbatim_record_as_the_cli: within this
  one test, resolve the collision through `ddb sync` on one node pair and
  capture the printed `{old_path} -> {new_path}` line; build the identical
  collision (same bytes, so the same derived path) on a second pair, resolve
  it through the GraphQL `sync` mutation, and assert exactly one
  `collisionLosersKeptVerbatim` entry whose `oldId`/`oldPath`/`newPath`
  equal the CLI pair's. `ServerGuard::start` takes a `&DdbTestRepo`, so the
  GraphQL pair uses `TwoNodeSetup` (its `node1` is a `DdbTestRepo`; see
  `server_mutations.rs::sync_mutation_with_remote`); commit both sides before
  starting the server.

Collision setup premise (both e2e tests): commits made with raw `git` carry
no HLC trailer, so the add-add winner is the side whose full content string
is greater (`lww_pick` content-key fallback, `ddb-core/src/sync_manager/mod.rs:135-146`).
The frontmatter-less side only loses if its bytes sort below the
frontmatter side's leading `---`, e.g. start it with `# ` (0x23 < 0x2D). A
frontmatter-less file starting with a letter WINS and nothing is kept
verbatim.

`ddb-server` colocated test, in the existing `#[cfg(test)] mod tests` of
`ddb-server/src/schema/mod.rs` (no test module exists under
`schema/mutations/`):

- sync_result_exposes_collision_losers_kept_verbatim: `build_schema(..)` SDL
  exposes `collisionLosersKeptVerbatim: [CollisionLoserKeptVerbatim!]!` on
  `SyncResult`, and the object type has `oldId`, `oldPath`, `newPath`, each
  `String!`.

Rendering contract the tests pin (from the card's goal): `ddb sync` prints
`  collision losers kept verbatim: N` only when the list is non-empty, then
one `    {old_path} -> {new_path}` line per record; `ddb bundle import`
prints the same lines through the same helper. The GraphQL `sync` result
gains `collisionLosersKeptVerbatim: [CollisionLoserKeptVerbatim!]!` with
`{ oldId, oldPath, newPath }`, mirroring the core vector field for field.

Fail-first replay (driver): run both e2e scenarios and the schema test
against master d7867d2 (FT-8a, no renderers); they must fail on the missing
CLI line / GraphQL field, not on a compile or setup error.

## Allowlist

- ddb-cli/src/commands/sync.rs (one render helper used by `sync` and bundle
  import)
- ddb-server/src/schema/mutations/operations.rs (sync field object)
- ddb-server/src/schema/mutations/types.rs (the new object type)
- ddb-server/src/schema/mutations/mod.rs (only: carry the new type on
  `MutationOutput` and build it)
- ddb-server/src/schema/mod.rs (only: one `.register(..)` line for the new
  type, and the named test in its existing tests module)
- tests/e2e/collision.rs
- docs/src/technical/sync.md (the "Atomic loser reassignment" subsection,
  :110-123: step 2 at :115 and the atomic-abort paragraph at :121 become the
  two-branch rule, plus the operator recovery: what is printed, where the
  file lands, that it stays unindexable until frontmatter is added)
- docs/src/technical/invariants.md (one sentence under I1)
- docs/src/technical/server.md (only: the `SyncResult` block at :292-298 and
  the `sync` note at :323; the block already lacks `singletonConflicts*`, so
  add those two with the new field)
- CHANGELOG.md (driver-owned: the driver writes the one `### Added` line from
  "Docs and CHANGELOG"; FT-8a's Fixed/Changed lines stay)

Docs content the recovery text must carry (FT-8a review leftovers): a
verbatim-kept file is unindexable (and `ddb reindex --strict` fails) until
frontmatter is added; a body with two `---` lines still takes the rewrite
branch (known residual, its own follow-up); the verbatim branch lands the
loser's ORIGINAL blob (raw bytes); later losers' link rewrites skip
verbatim-kept paths. The phrase "kept verbatim" appears in sync.md.

Driver-owned, not the implementor's (they need a built `ddb`): walkthrough
00203 re-record (`dev/local/walkthroughs/00203-bundle-import-ref-namespace.md`,
failing A moved to the YAML-invalid loser) and the new
`dev/local/walkthroughs/00204-sync-collision-loser-kept-verbatim.md`, both
through the showboat CLI only.

## Read-only context

- AGENTS.md
- CLAUDE.md
- agent_docs/showboat-walkthroughs.md
- ddb-core/src/types/doogat.rs
- ddb-core/src/sync_manager/mod.rs
- ddb-core/src/git_ops/merge.rs
- ddb-server/src/actor/mod.rs
- ddb-core/src/crdt_resolver.rs (`lww_pick`)
- tests/e2e/common.rs
- tests/e2e/server_mutations.rs
- tests/e2e/integration_bundle_import_ref_namespace.rs (YAML-invalid loser
  fixture)
- dev/local/prds/backlog/00204-sync-collision-loser-without-frontmatter-v1.md
- docs/src/architecture/design-decisions.md

## Constraints

Transports adapt the core `SyncReport`; they hold no policy and re-derive
nothing. The GraphQL field serializes the same vector; no field subset, no
second core type. Purely additive: no existing CLI line or GraphQL field
changes shape. No runtime change in ddb-core; any core defect goes back to a
bounded FT-8a correction and a fresh review.

Tests first; the implementor runs no Cargo, no `ddb` and no showboat (the
driver records the walkthroughs through the showboat CLI in temp dirs and
verifies them only with `dev/bin/safe-showboat-verify`).
Never run `ddb` in the checkout. No FFI record or `sync` method (FFI has none
today; do not invent one). No actor/.kiro edits, no FT-9 work, no S3
leftovers, no PRD 00206, no release.

## Gate

Driver, sequential, Rust 1.89.0, `--locked`, `--manifest-path
<worktree>/Cargo.toml`, `--target-dir /Users/bob/git/src/github.com/doogat/ddb/target`:

- build
- clippy --workspace --all-targets -- -D warnings
- test-ci expansion (run_in_background, no other Cargo meanwhile)
- test -p ddb-server sync_result_exposes_collision_losers_kept_verbatim
- test -p ddb-core --test sync_test
- build -p ddb-cli
- `env CARGO_TARGET_DIR=...` test -p ddb-e2e --test e2e collision
- `env CARGO_TARGET_DIR=...` test -p ddb-e2e --test e2e bundle
- `env CARGO_TARGET_DIR=...` test -p ddb-e2e (batch end)
- dev/bin/safe-showboat-verify on both walkthroughs
- mdbook build, touched-file rustfmt, git diff --check

Nonzero selected count per filter. Logs under dev/local/reviews/FT-8b-logs/.

## Docs and CHANGELOG

sync.md, invariants.md I1, server.md sync fields as allowed above; the phrase
"kept verbatim" appears in sync.md. CHANGELOG `### Added`: **sync**: `ddb
sync`, `ddb bundle import` and the GraphQL `sync` mutation list collision
losers kept verbatim (PRD 00204). After review and CI, move PRD 00204 to
done/.

FT-8a review leftovers this item must cover (see PRD 00204 "Deferred work"):
the sync.md recovery text says a verbatim-kept file is unindexable (and
`reindex --strict` fails) until frontmatter is added, and that a body with
two `---` lines still takes the rewrite branch (known residual, own PRD).
Since d7867d2 the verbatim branch lands the loser's ORIGINAL blob (raw bytes),
and later losers' link rewrites skip verbatim-kept paths.

## Transport impact

- CLI: `ddb sync` and `ddb bundle import` print the kept-verbatim lines.
- GraphQL: `sync` gains `collisionLosersKeptVerbatim`; additive.
- FFI: no sync method; `import_bundle` returns `()`. No change, no parity
  claim (pre-existing gap in the 00168 deferred ledger).
- REST: no sync endpoint; no change.
- PgWire: sync is not a SQL verb; no change.
- NoSQL HTTP: read-only; no change.

Conformance: CLI and GraphQL read the same `SyncReport` vector; the e2e pair
asserts the same record on both.

## Model

sonnet

Fresh implementor receives Tests, Allowlist, Constraints and Read-only
context. Build session ends after gates; a fresh session reviews.

## Refresh 2026-10-02 (driver, base d7867d2)

Re-checked against master d7867d2. Held: `sync.rs:18-20` pattern and bundle
import at `:100-107` (same file, one helper fits); `operations.rs` sync field
`:326-409` (pattern now `:360-402`); `types.rs` `SyncResult` `:40-69`;
`SyncReport.collision_losers_kept_verbatim` and `CollisionLoserKeptVerbatim
{ old_id, old_path, new_path }` at `types/doogat.rs:236-247`; `sync.md:121`
still states the unconditional abort; FFI has no sync method. Drift fixed:

1. Registration: the type list lives in `MutationOutput` (`mutations/mod.rs`)
   but `.register(..)` happens in `schema/mod.rs:59-73`, which was not
   allowlisted. Added (one line).
2. Server test home: no test module under `schema/mutations/`; the named test
   goes into `schema/mod.rs`'s existing tests (they already assert on SDL).
3. Walkthroughs need a built `ddb`, and the implementor runs none: moved to
   the driver.
4. Collision premise: raw-git commits have no HLC, so the content key picks
   the winner; a frontmatter-less loser must sort below `---`. Added.
5. GraphQL e2e: `ServerGuard` needs a `DdbTestRepo` (use `TwoNodeSetup`), and
   two tests cannot share printed output, so the GraphQL test runs its own
   CLI pair. Clarified.
6. Docs: `sync.md:115` (step 2, always `rewrite_id_field`) is also stale;
   `server.md:292-298` already misses `singletonConflicts*`. Allowlist widened
   to those exact spots.
7. The implementor sees only Tests/Allowlist/Constraints/Read-only context,
   so the CLI/GraphQL strings (from Goal) were copied into Tests and the
   FT-8a docs leftovers into Allowlist; CHANGELOG is driver-owned (as FT-8a).
   The PRD is gitignored: the implementor reads it at its main-checkout path.
