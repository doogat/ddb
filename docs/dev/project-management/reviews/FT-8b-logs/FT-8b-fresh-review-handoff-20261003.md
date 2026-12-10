# FT-8b: fresh full review handoff — 2026-10-03

Start a **fresh review session**. The FT-8b build session ended after all
card gates passed. Do not start FT-9a/9b, S3 leftovers, PRD 00206, a release
or the autopilot loop.

## State to verify first (read-only)

- Main checkout `/Users/bob/git/src/github.com/doogat/ddb`: `master` ==
  `origin/master` == `git ls-remote origin refs/heads/master` ==
  `d7867d236ef3d7bd353bbf4c2b72d8ec237946c0`; no tracked changes (the
  untracked `docs/dev/project-management/` mirror is expected, leave it);
  no stashes. If anything moved, stop and report.
- Three worktrees:
  - the main checkout;
  - `dev/local/tmp/worktrees/00204-ft-8b` on `fast-track/ft-8b` at d7867d2,
    holding the uncommitted candidate;
  - `dev/local/tmp/worktrees/00204-ft-8b-baseline`, detached. It is replay
    only: the new tests plus `schema/mod.rs` minus its `.register` line.
    Never commit it; remove it with `git worktree remove --force` after
    review.
- `git diff --binary` in the candidate worktree must match
  `dev/local/tmp/FT-8b-build-candidate.patch` byte for byte. SHA-256
  `e166bc93402c4a5a38d8272f374fc4e22b4f2d98aa45a5d9e1b6d4ad1056e227`: 10
  files, +223/-5.
- No foreign session in the checkout: `ps -eo pid,command | rg -i
  "claude|codex"` plus `lsof -a -p <pid> -d cwd`. At build time, pid 99779
  was the idle FT-8a review driver (since 2026-09-30); confirm it is closed
  or still idle.

## Read

- Card (binding, refreshed): `dev/local/tmp/FT-8b-card.md`, including its
  "Refresh 2026-10-02" drift list.
- PRD: `dev/local/prds/backlog/00204-sync-collision-loser-without-frontmatter-v1.md`
  (Phase 2 and "Deferred work").
- Build evidence: `dev/local/reviews/FT-8b-build.md`, logs in
  `dev/local/reviews/FT-8b-logs/`.
- Implementor prompt: `dev/local/tmp/FT-8b-impl.txt`.
- Roster and exit rules: plan §1, the latest §10 entries, and
  `dev/local/reviews/FT-8a-fast-track-review.md` as the report template.

## Review

Run the complete roster through the §1 manual fallback:

- Rita, Cora, Grace, Toby and Trent.
- Mallory: the security trigger is unlikely to fire (renderers and docs
  only). Record whether you armed it and why.
- Eve.
- Blake: card only, never the diff.
- Bob via codex and Carl via gemini, using the plugin helper scripts. Put
  their context files under `dev/local/tmp/`, not the scratchpad (Carl's
  sandbox cannot read the scratchpad).

Victor verifies every CRITICAL/HIGH. Allow at most one rework by a fresh
implementor; the driver runs all Cargo. Close each confirmed finding with an
independent checker. Record any unavailable lane; never drop one silently.

Points worth attention:

- Card refresh: the allowlist was widened to `schema/mod.rs` (register + the
  test), plus `sync.md:115` and the `server.md` `singletonConflicts*` lines.
  Walkthroughs moved to the driver. Are these faithful to the card's intent?
- Fail-first limit: on baseline, the GraphQL e2e test fails at its CLI leg.
  Its GraphQL leg was only shown red through the schema test.
- No test covers `ddb bundle import` printing a non-empty kept-verbatim list
  (same helper as `sync`).
- The new GraphQL list is non-null `[X!]!`, while `singletonConflicts` is
  nullable. Is that an acceptable public-shape inconsistency?
- I1 got a short paragraph, not one sentence. server.md also gained the two
  nested type lines.
- Walkthrough 00203 was re-recorded from `showboat extract` with three
  fixture/note edits (see the build record). Its failing-A error text
  changed to the YAML error.

## Execution rules if the rework changes sources

- Sequential Cargo, Rust 1.89.0, `--locked`, `--manifest-path
  <worktree>/Cargo.toml`, `--target-dir
  /Users/bob/git/src/github.com/doogat/ddb/target`.
- Run test-ci as its expansion `test --workspace --exclude ddb-e2e --exclude
  ddb-uniffi-bindgen --lib --bins`, with `run_in_background`, as the only
  Cargo process (about 18 minutes).
- For e2e, use `env CARGO_TARGET_DIR=<shared>` after `build -p ddb-cli`. The
  shared `target/debug/ddb` currently holds the candidate.
- Walkthroughs: showboat CLI only. Verify with `dev/bin/safe-showboat-verify`,
  never from the project root.
- Write logs to the scratchpad, then `cp` them. Never run workspace
  `cargo fmt`.

## After a ready review

- Commit with explicit paths as `feat(sync): ...`, keeping the CHANGELOG
  Added line already in the candidate.
- Fast-forward master, push, and verify CI on the exact HEAD (Docs runs too:
  the commit touches `docs/**`).
- Move PRD 00204 to `done/` with its Deferred work. Append a §10 entry and
  clean up both FT-8b worktrees and the branch.
