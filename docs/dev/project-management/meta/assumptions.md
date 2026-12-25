# Assumptions ledger

## Task 3 - Add capabilities to /health and a GraphQL capabilities field

- Tess: The e2e crate (`tests/Cargo.toml`) does not depend on ddb-server, so the e2e tests pin the six flag strings themselves (copied from `FLAGS`) and check the version against `env!("CARGO_PKG_VERSION")` (both crates are 0.2.7 today). They also compare `/health` with GraphQL on the same server, instead of calling `ddb_server::capabilities` directly.
- Tess: `/health/ready` shares the `health_ready` handler, so it is expected to carry `capabilities` too.
- Tess: The "existing integration test harness" for `/health` is the e2e `ServerGuard`, used by `serve.rs`.
- Devon: The intended field types are non-null (`String!`, `[String!]!`); the tests themselves never state so directly.
- Tess (strengthen): The resolver calls the qualified paths `capabilities::version()` and `capabilities::capabilities()`; a bare `use` plus unqualified call would fail the source-scan assertions.
- Ivan: `capabilities()` returns items that can be turned into strings via `.to_string()`; `version()` returns `&str`.

## Task 4 - Conformance test: offline SDL equals served SDL

- Ivan: `SchemaReloader::new(ActorHandle, ReadPool)` signature used as the dispatch described, confirmed by compilation.
- Ivan: "Normalized equality" satisfied by exact string equality on the two `.sdl()` outputs (stricter than normalization).
- Ivan: "Valid base SDL" means both `type Query {` and `type Mutation {` are present.
- Reviewer finding dismissed: Pat flagged that the new unit test builds the "offline" side via `build_schema(..., None)` rather than calling the real `render_sdl` function. Dismissed because the task's own Contract text says "render_sdl-equivalent offline construction", every other colocated unit test in this file follows the same `build_schema(None)` convention, and the real `render_sdl` path is independently covered end-to-end by the pre-existing integration test `ddb-server/tests/render_sdl_offline.rs::render_sdl_matches_live_server_schema_for_all_typedefs` (added by task 2).

## Task 5 - e2e coverage, docs, CHANGELOG, walkthrough

- The e2e scenarios this task's acceptance criteria named (ddb schema sdl CLI, /health capabilities, GraphQL capabilities) were already authored and registered by tasks 2 and 3 (tests/e2e/schema_sdl.rs, tests/e2e/health_capabilities.rs); no new e2e scenario files were added.
- Ivan: the walkthrough calls the freshly built target/debug/ddb binary by absolute path rather than the PATH ddb, which may be an older install.
- Ivan: the schema-apply YAML shape used in the walkthrough (types: -> name/columns: -> name/data_type) was discovered by trial against the CLI's own error messages, not by reading schema-apply source (out of allowlist).
- dev/local/walkthroughs/ is globally gitignored in this environment (00001-structured-fields-input.md is also untracked), so the new walkthrough file is a local artifact, not committed.

## Task 6 - Refresh the index before rendering offline SDL (rework cycle 1)

- Tess: the service lowercases typedef names, so the `bookMark` / `book-mark` test renames the title in the file and commits with git.
- Tess: a damaged but current index makes `render_sdl` return `Err`; an implementation that repairs the index would fail that test. The test finds the `.db` file in `.ddb/` and needs the column `doogats.path`.
- Tess: the rebuild error text is the OS cause (`Is a directory`); it names neither the lock file nor the repo.
- Reviewer finding dismissed: Pat (LOW) noted five tests beyond the five listed cases. They come from the adversarial round (step 2.9) and stay.

## Task 7 - Keep generated query field names off fixed fields (rework cycle 1)

- Tess: typedef `tag` gives list name `tags` and type `Tag`; singletons `search` and `sql` have types `Search` and `Sql`.
- Tess: row tests use `VARCHAR(50)`, because a `TEXT` column read back as null with the fixture's frontmatter column.
- Tess: `ALTER TABLE bookmarks SET SINGLETON` after the insert is a valid way to seed a singleton row.
- Tess, open: typedef `search` generates a type `SearchConnection`, the same name as the type of the fixed `search` field. Not tested. It predates this PRD, and the rework design reserves no name beyond its nine (Contract 3).
- Ivan: `table_name` is unique in `type_schemas`; task 8 removes duplicates before this code runs.
- Ivan: when both aggregate names are taken, the error has the same form as the list error. No test covers it.
- Reviewer finding noted, not fixed: Pat (LOW) `type_name_owned` in `register_per_type_singleton_field` is a needless local. The line predates this task.

## Task 8 - Keep typedefs from replacing fixed GraphQL types (rework cycle 1)

- Tess: a dropped or skipped typedef leaves the SDL equal to that of a schema without it, also when a dropped duplicate is a singleton.
- Tess: `server-capabilities` together with `server-capabilities_` gives the handshake type `ServerCapabilities__`. Only `server-capabilities_` leaves it `ServerCapabilities`.
- Tess: a REFERENCES column to a skipped typedef keeps the generic members (`target: Doogat`, `targets`, `target_id`).
- Not tested: the `tracing::warn!` output for dropped and skipped typedefs. The calls were checked by reading the diff.
- Tess, open: fixed types outside the nine (for example `TagInfo`, `SyncResult`) can still be replaced by a typedef that generates the same name. Contract 3 reserves only the nine.
- Orchestrator: added a second CHANGELOG line, for duplicate table names, beyond the one line the contract named.
- Reviewer findings noted, not fixed: Pat (LOW) the `capabilities` typedef case in `tests/graphql_capabilities.rs` repeats a unit test (the rework design asks for it there); a redundant `Members` annotation in `type_name_collisions.rs`.

## Task 9 - Report health capabilities as an object (rework cycle 1)

- Tess: `content-type` is exactly `application/json`, with no `charset` suffix.
- Tess: the test host's monotonic clock goes back at least 100 s (the uptime test subtracts 100 s from `Instant::now()`).
- Not tested in this task: the 503 body. Task 13 owns it, with the degraded status and `index_reachable: false`.
- Reviewer findings noted, not fixed: Pat (LOW) `expected_capabilities()` in `tests/e2e/health_capabilities.rs` repeats `EXPECTED_FLAGS`; the name `seconds` for a range in the uptime test.

## Task 10 - Capabilities tests, served-schema conformance, typedef collisions (rework cycle 1)

- Ivan: "fresh clone" for the live comparison means two separate clones.
- Ivan: built-in scalars and `__*` types are excluded from the offline vs introspection comparison.
- Ivan: introspection omits types that nothing refers to, so the fixture uses every trait to allow strict equality (not verified in library source).
- Reviewer findings noted, not fixed: Pat (LOW) the served-schema comparison ignores field arguments; a paired `is_some`/`unwrap` in `schema_sdl.rs`; duplicated setup in two `type_name_collisions.rs` tests.
