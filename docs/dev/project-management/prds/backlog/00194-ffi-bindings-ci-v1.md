---
design: skip
default_model: sonnet
model_tier_rationale: CI wiring only; packaging row
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# FFI Bindings CI

Depends on: 00191

(`design: skip`: CI wiring on the minimal template; no implementation design to review.)

Source: `docs/dev/project-management/audit-results/2026-07-13-goal-gap-analysis.md` (gap G3).

## Problem

No GitHub workflow references uniffi, swift, kotlin, xcframework, or android: the Swift/Kotlin bindings are never generated in CI, the XCFramework/.aar builds run only via local scripts (`dev/bin/build-xcframework`, `dev/bin/build-android`), and the bindings-level test projects that already exist (`tests/swift` — SwiftPM; `tests/kotlin` — Gradle) are never executed. Releases ship only desktop artifacts (the `ddb` binary plus `libddb_core.{so,dylib}` per target, `.github/workflows/release.yml:120-128`); no mobile artifact is ever built. The mobile surface — the distribution moat that 00191 turns into a full git replica — can rot silently between local builds. Sequencing note: numerically this runs after 00191 (the numeric-order contract has no free slot below it, and 00191 validates local binding generation; this PRD owns platform builds on CI runners); this PRD locks in the continuous protection from then on.

## Solution

One CI leg (a job set in `full-validation.yml`; the toolchains are heavy, so it does not run per-push) that: generates Swift and Kotlin bindings via `ddb-uniffi-bindgen`; builds the XCFramework on a macOS runner and the Android .aar on a Linux runner (pinned NDK + cargo-ndk) using the existing `dev/bin` scripts; runs the `tests/swift` and `tests/kotlin` suites against the freshly generated bindings; uploads both artifacts as short-retention CI artifacts for inspection. Publishing (SwiftPM/CocoaPods/Maven, release attachment) stays out of scope — building is what catches rot.

Trigger facts (grounded 2026-12-10): `full-validation.yml` has no schedule of its own. It is a reusable workflow with a manual dispatch trigger (`.github/workflows/full-validation.yml:3-5`). The nightly schedule calls it (`.github/workflows/nightly.yml:39-42`) and the release workflow calls it (`.github/workflows/release.yml:62-65`). So the new jobs run nightly, on manual dispatch, and in the release pre-check.

Script fact (grounded 2026-12-10): line 48 of dev/bin/build-android passes the macOS library name (libddb_core.dylib) to the binding generator. On the Linux runner the host library is libddb_core.so. Make the script pick the host library name; keep the local macOS behavior.

CI prerequisites (grounded 2026-12-12; each one is a job step, not an assumption):
- dev/bin/build-android needs cargo-ndk, kotlinc and bash 4 or later (it uses an associative array). Install kotlinc on the Linux runner. Verified 2026-12-13: it also calls jar and zip, stops when ANDROID_NDK_HOME is not set, and stops when a Rust Android target is missing; the job sets the variable and runs rustup target add for aarch64-linux-android and x86_64-linux-android (the two targets that tests/kotlin/README.md names).
- The kotlinc step of dev/bin/build-android hides a compile failure and falls back to a sources-only jar. In CI a kotlinc failure must fail the job; the local fallback stays.
- tests/swift resolves the XCFramework at out/swift/DoogatDB.xcframework (tests/swift/Package.swift). The Swift test step runs after the XCFramework build, on the same runner or from its uploaded artifact.
- tests/kotlin uses the Kotlin JVM plugin 2.3.10 (tests/kotlin/build.gradle.kts). The build file pins JVM target 23 (line 12 of tests/kotlin/build.gradle.kts), so the job installs JDK 23 or later. It puts the generated Kotlin sources and the host library where tests/kotlin/README.md says; that README names the macOS library only, and on the Linux runner the host library is libddb_core.so. Corrected 2026-12-13: the generated bindings are tracked in git (tests/kotlin/src/main/kotlin/uniffi/ddb_core/ddb_core.kt and tests/swift/Sources/DoogatDB/ddb_core.swift). The job overwrites them with fresh output and does not commit them.
- Found 2026-12-24: .gitignore names both generated files (its lines for tests/swift/Sources/DoogatDB/ddb_core.swift and tests/kotlin/src/main/kotlin/uniffi/), but both are tracked, so the copies in git go out of date (on 2026-12-23 the tracked Kotlin file had no FieldValue type). The two READMEs tell the developer to generate them. This PRD removes both files from the git index.

## Requirements

### Must have
- Bindings generation step for both languages; a generation error fails the job.
- XCFramework build on macOS runner and .aar build on Linux runner via the existing `dev/bin` scripts (scripts adapted only if CI paths require it; behavior parity with local runs).
- Premise: `tests/swift` and `tests/kotlin` are runnable binding-level suites (both carry READMEs and build manifests). Re-check at execution; if either turns out to be scaffolding, reduce that leg to generate+build plus a minimal load-the-library smoke assertion, and report the reduction.
- Jobs wired into `full-validation.yml` (reached by the nightly schedule, manual dispatch and the release pre-check); failures surface like the other Tier 2 legs.
- Artifacts uploaded with short retention; explicitly NOT attached to releases.

### Nice to have
- Toolchain/cargo/Gradle caching to keep the nightly runtime reasonable.

## Implementation

### Module: bindings-ci workflow
- **Location**: `.github/workflows/full-validation.yml` (new jobs), `dev/bin/build-android` (host library name), `dev/bin/build-xcframework` (only if CI paths require it), `docs/src/technical/ffi.md`, `tests/kotlin/src/main/kotlin/uniffi/ddb_core/ddb_core.kt` and `tests/swift/Sources/DoogatDB/ddb_core.swift` (removed from the git index only)
- **Responsibility**: generate bindings, build platform artifacts, run bindings-level suites, upload artifacts
- **Exports**: n/a (CI configuration)

### Dependencies
- bindings-ci workflow: No code dependency on 00191's features (it builds whatever FFI surface exists); Depends-on 00191 is sequencing — 00191 checks local bindgen only; pinned CI toolchains here provide continuous platform-artifact verification.

## Tasks

### Phase 0: Foundation
- [ ] Add bindings-generation jobs (Swift + Kotlin) to `full-validation.yml` - Acceptance: both `ddb-uniffi-bindgen` invocations succeed in CI and fail the job on error.
- [ ] Pin toolchains (Xcode version on macOS runner; NDK + cargo-ndk on Linux) - Acceptance: versions recorded in the workflow, not floating.

### Phase 1: Core
- [ ] XCFramework + .aar build jobs via `dev/bin/build-xcframework` / `dev/bin/build-android` (depends on: Phase 0) - Acceptance: both artifacts produced and uploaded with short retention; the new jobs are added to `mark-validated.needs` (the job near the end of .github/workflows/full-validation.yml; find it by name, the line numbers move) so a red bindings leg blocks the validated stamp. These CI builds are the ONLY verification of the platform artifacts: 00191 verifies bindgen locally and defers the xcframework/.aar builds here (decided 2026-09-05 — this host has no Xcode/NDK/cargo-ndk/kotlinc).
- [ ] Run `tests/swift` and `tests/kotlin` suites against generated bindings (depends on: Phase 0) - Acceptance: suites execute and pass in CI, or the premise-reduction path is taken and reported.
- [ ] Docs note in `docs/src/technical/ffi.md` (depends on: Phase 1 builds) - Acceptance: states that CI guards binding generation and platform builds nightly.
- [ ] Remove the two generated binding files from the git index with `git rm --cached` (`tests/kotlin/src/main/kotlin/uniffi/ddb_core/ddb_core.kt` and `tests/swift/Sources/DoogatDB/ddb_core.swift`); `tests/swift/Sources/DoogatDB/Exports.swift` stays tracked (depends on: the bindings-generation jobs of Phase 0) - Premise: `git ls-files` lists both files, and `git check-ignore --no-index -v` prints a `.gitignore` line for each. Re-check at execution; if the premise fails for a file, skip that file and report. Acceptance: `git ls-files tests/kotlin/src/main/kotlin/uniffi tests/swift/Sources/DoogatDB/ddb_core.swift` prints nothing; both files still exist on disk; the docs note in `docs/src/technical/ffi.md` says that the two files are generated and not tracked.

## Success Criteria

**Validation:** per-task local gates are `cargo build`, `cargo clippy --workspace --all-targets`, and `cargo test-ci`, including colocated unit regressions. `cargo test-ci` runs lib and bin targets only: a test that a task adds or changes under `ddb-server/tests/` or `ddb-core/tests/` is run by name in that task (`cargo test -p ddb-server --test NAME`, the same form for ddb-core). Author required e2e/integration/conformance scenarios and executable walkthroughs; their heavy execution belongs to Tier 2 CI, not the per-task gate. Retain only CLAUDE.md's conditional e2e run for Claude-routed tasks deleting/replacing code paths. Walkthrough creation uses showboat; any verification uses `dev/bin/safe-showboat-verify`, never the project root. This backlog assumes 00171 has completed the shell-to-Rust harness migration.

- Headless acceptance for the unattended loop (it cannot wait for a GitHub runner): (1) the workflow file parses as YAML: `ruby -ryaml -e "YAML.load_file('.github/workflows/full-validation.yml')"` exits 0 (system ruby; checked on this host 2026-12-12); (2) each new job name is in the needs list of mark-validated: one `rg -n` call per job name on the workflow file shows the name both as a job key and inside that needs list; (3) local binding generation succeeds for Swift and Kotlin: run `cargo build -p ddb-core`, then `cargo run -p ddb-uniffi-bindgen --bin uniffi-bindgen -- generate --library target/debug/libddb_core.dylib --language swift --out-dir DIR`, then the same command with `--language kotlin`, where DIR is a scratch directory outside the repo (the form in docs/src/technical/ffi.md). Where a task says "in CI", the first CI run after the push is the platform proof; the loop records that this run is pending and does not block on it.
- Nightly CI fails when binding generation, the XCFramework build, or the .aar build breaks.
- The existing Swift/Kotlin test suites run in CI (or the documented smoke fallback per the premise re-check).
- No publishing side effects: release artifacts unchanged.

## Transport Impact

FFI only, and build-infrastructure only — no runtime behavior change on any transport. CLI/GraphQL/REST/PgWire/NoSQL HTTP: no impact. Conformance plan: not applicable (no behavior surface); the FFI behavioral parity leg is 00193.
