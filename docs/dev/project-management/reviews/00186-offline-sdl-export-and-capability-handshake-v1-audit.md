# Decision Audit Log: 00186-offline-sdl-export-and-capability-handshake-v1

PRD: `00186-offline-sdl-export-and-capability-handshake-v1.md`
Started: 2026-12-25T03:31:31Z
Completed: 2026-12-25T03:31:31Z
Autonomous: 17  |  Deferred: 11  |  Doubts: 0

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: 00186 design: offline SDL export + capability handshake implementation approach

**Choice**: reuse build_schema(..., reloader: None) via a new render_sdl helper for ddb schema sdl; single capabilities module (flat flag-name array) backing /health and a new GraphQL capabilities{version,flags} field

**Rationale**: 3 review dispatches (codex sandboxed/unavailable both times, Claude fallback used both times) fixed one blocker: capabilities parent field illegally resolved a non-null GraphQL type to Null, now resolves to a real GqlValue::Object matching discovery_queries.rs precedent. Open non-blockers/questions recorded in the design doc Review log: reloader:None schemas are SDL-only-safe not query-safe; ActorHandle::spawn cold-start rebuild race is pre-existing tracked debt (00169), not newly introduced; /health capabilities ships as a flat array rather than the PRD prose object-of-booleans shape (explicit decision, no downstream consumer yet to contradict it).

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: /health.capabilities shape: the 00186 design chose an array, the PRD requires an object of flag: true

**Choice**: follow the PRD: object on /health, GraphQL flags stays a list

**Rationale**: the PRD owns requirements and nothing is released, so the change is free now

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: rework design: how generated GraphQL names yield to the capabilities handshake

**Choice**: rename the handshake type to ServerCapabilities, move colliding list fields to <plural>_list, keep the PRD 00139 double-collision error

**Rationale**: keeps ddb serve starting and keeps typed access; codex blocker on the double-collision order rejected because its fix breaks a pinned test; edits after dispatch 3 had no further review

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: `render_sdl` reads typedefs from the SQLite index without refreshing it (`list_type_schemas` never calls `ensure_fresh`), so on a fresh clone or CI checkout (no `.ddb/`) it exits 0 with base SDL and no typed schema, and after a `git pull` it prints stale SDL; the server rebuilds first. Call `svc.rebuild_if_stale()` before `list_type_schemas()` as other CLI reads do, and add a regression test that deletes `.ddb/` before rendering (verified by reading, not run)

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: Redundant or unfailable tests: near-miss, first-three and registry-agreement repeat the exact-set pin; the "fresh vec" test is guaranteed by the owned return type; the `ptr::eq` test is trivially true and calls `remove_var` in a multithreaded test binary. Keep the flag pin, the `capabilities()` equality test and one version test

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: The new `Query.capabilities` field is not reserved against typedef names: a typedef named `capability` (plural field) or a singleton typedef named `capabilities` makes `build_schema` panic with "Field `capabilities` already exists" (both reproduced, exit 101), so by the same code path an existing repo with such a type crashes `ddb serve` at startup after upgrade and kills the schema reload task

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: A non-singleton typedef named `capabilities` silently replaces the new `Capabilities { version flags }` object with the user's typed object (reproduced: the SDL shows `type Capabilities { id title ... }` behind `capabilities: Capabilities!`), which destroys the handshake with no error or warning

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: `/health.capabilities` is a JSON array of strings, but the spec requires an object `{ "<flag>": true, ... }` whose keys match the GraphQL `flags`; a consumer reading `capabilities.offline_sdl` gets undefined, and the unit test, e2e test (which rejects an object), docs and CHANGELOG all pin the wrong shape

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: The conformance tests never compare against the served schema: the "live" side calls `build_schema` over the same un-refreshed `DoogatService::open().list_type_schemas()` on a warm index (or compares `build_schema` with itself), never `run()`/actor type loading or introspection, so the fresh-clone divergence passes green

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: Stdout adds a newline through `outln!` while `--out` writes raw SDL. Write identical bytes to both destinations and replace the trimmed comparison with byte equality and an empty-stdout assertion.

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: The walkthrough recursively deletes a fixed shared directory without establishing ownership. Use a unique `mktemp` directory and clean up only that directory.

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: No test exercises degraded readiness. Force index failure and assert HTTP 503, degraded status, unchanged version and the complete capability array.

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: The new `Capabilities` object enters `dynamic_types` while `known_types` starts empty. Build schemas with ordinary and singleton typedefs named `capabilities`, then execute the handshake and typed queries to check for duplicate registration, shadowing or lost fields.

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: Pat runner sonnet-run.sh exits 1: nested claude cannot refresh the Keychain OAuth token

**Choice**: run Pat as a native agent (worker-opus wrapper, model sonnet, high effort) for the rest of this pass

**Rationale**: global rule: a blocked route does not block the model family; native Claude is an authorized route

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: Fallback order can fail the schema build for singleton typedefs capabilities_singleton then capabilities (review R2)

**Choice**: discarded

**Rationale**: accepted in the rework design Risks, documented in server.md:407 and :409, both orders pinned with tags and tags_singleton

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: ddb schema sdl commits a format migration in a non-ddb git repo (review R1)

**Choice**: kept as the cycle 1 settled deferral

**Rationale**: same defect as cycle 1 R6: GitRepo::open runs the migration for every CLI verb, outside this PRD

### [autonomous] 2026-12-25T03:31:31Z

**Decision**: 16 medium and low findings of cycle 2

**Choice**: 14 discarded, 2 deferred, no tail sweep

**Rationale**: every row is single-voice in the consolidated table; R16 was checked and holds; the two same-defect groups raised by two reviewers are deferred as R7 and R17

### [deferred] 2026-12-25T03:31:31Z

**Decision**: `render_sdl` reads typedefs from the SQLite index without refreshing it (`list_type_schemas` never calls `ensure_fresh`), so on a fresh clone or CI checkout (no `.ddb/`) it exits 0 with base SDL and no typed schema, and after a `git pull` it prints stale SDL; the server rebuilds first. Call `svc.rebuild_if_stale()` before `list_type_schemas()` as other CLI reads do, and add a regression test that deletes `.ddb/` before rendering (verified by reading, not run)

**Choice**: fix task created in cycle 1 rework

**Rationale**: audit record of a CRITICAL raised in cycle 1; the fix runs in the rework of the same cycle

### [deferred] 2026-12-25T03:31:31Z

**Decision**: The new `Query.capabilities` field is not reserved against typedef names: a typedef named `capability` (plural field) or a singleton typedef named `capabilities` makes `build_schema` panic with "Field `capabilities` already exists" (both reproduced, exit 101), so by the same code path an existing repo with such a type crashes `ddb serve` at startup after upgrade and kills the schema reload task

**Choice**: fix task created in cycle 1 rework

**Rationale**: audit record of a CRITICAL raised in cycle 1; the fix runs in the rework of the same cycle

### [deferred] 2026-12-25T03:31:31Z

**Decision**: A non-singleton typedef named `capabilities` silently replaces the new `Capabilities { version flags }` object with the user's typed object (reproduced: the SDL shows `type Capabilities { id title ... }` behind `capabilities: Capabilities!`), which destroys the handshake with no error or warning

**Choice**: fix task created in cycle 1 rework

**Rationale**: audit record of a CRITICAL raised in cycle 1; the fix runs in the rework of the same cycle

### [deferred] 2026-12-25T03:31:31Z

**Decision**: `/health.capabilities` is a JSON array of strings, but the spec requires an object `{ "<flag>": true, ... }` whose keys match the GraphQL `flags`; a consumer reading `capabilities.offline_sdl` gets undefined, and the unit test, e2e test (which rejects an object), docs and CHANGELOG all pin the wrong shape

**Choice**: fix task created in cycle 1 rework

**Rationale**: audit record of a CRITICAL raised in cycle 1; the fix runs in the rework of the same cycle

### [deferred] 2026-12-25T03:31:31Z

**Decision**: The read-only export writes to git history: run in a non-ddb git repo with one commit (`--repo` defaults to "."), `ddb schema sdl` exits 0 with base SDL, commits "migrate: add .ddb-version (v0 → v1)" and leaves an untracked `.ddb/` (reproduced; with no initial commit it errors but still stages `.ddb-version`)

**Choice**: deferred

**Rationale**: deferred by review-close

### [deferred] 2026-12-25T03:31:31Z

**Decision**: Repository, index and actor initialization failures all become validation errors. Preserve their original error categories through rendering and restrict validation errors to invalid schema input.

**Choice**: deferred

**Rationale**: deferred by review-close

### [deferred] 2026-12-25T03:31:31Z

**Decision**: The resolver test recursively searches unrelated Rust files, including comments and tests. It can accept an unused registry call and reject unrelated literals. Remove the source scan and retain the runtime registry agreement tests.

**Choice**: deferred

**Rationale**: deferred by review-close

### [deferred] 2026-12-25T03:31:31Z

**Decision**: The walkthrough hardcodes one developer's executable path and records the entire schema, exceeding the file-size limit and coupling verification to unrelated schema changes. Regenerate through Showboat using the workspace binary from PATH, a byte comparison and focused output extracts.

**Choice**: deferred

**Rationale**: deferred by review-close

### [deferred] 2026-12-25T03:31:31Z

**Decision**: The capability documentation omits the distinction between compiled availability and runtime configuration, and leaves the relation-negation probe implicit. Document the flag semantics and the three downstream probe mappings.

**Choice**: deferred

**Rationale**: deferred by review-close

### [deferred] 2026-12-25T03:31:31Z

**Decision**: The new capability-object tests repeat the exact flag roster and restore the redundant near-miss checks removed under R2. Compare the object against `EXPECTED_FLAGS` and assert every value is true.

**Choice**: deferred

**Rationale**: deferred by review-close

### [deferred] 2026-12-25T03:31:31Z

**Decision**: The six-flag health object is written out twice here (also at ddb-server/src/lib.rs:392) and again at tests/e2e/health_capabilities.rs:38, beside `EXPECTED_FLAGS` in that same file. Each later flag PRD must edit every copy. Compare with `capabilities_object()` in the lib tests, because capabilities.rs already pins the exact shape, and build the e2e object from `EXPECTED_FLAGS`.

**Choice**: deferred

**Rationale**: deferred by review-close
