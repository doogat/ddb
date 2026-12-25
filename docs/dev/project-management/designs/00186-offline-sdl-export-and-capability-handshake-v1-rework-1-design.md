# Offline SDL export and capability handshake: cycle 1 rework design
Source review: docs/dev/project-management/reviews/00186-offline-sdl-export-and-capability-handshake-v1-review-1.md (head_sha d31790a758e1a08a2944f951d086b07ecd9b4231)

## Architecture fit

Prior fix: none - there was no prior rework fix.

The fixes sit in the `ddb-server` transport layer, where the defects are, plus one `ORDER BY` in `ddb-core`. `ddb-core` already owns the freshness rule (`DoogatService::rebuild_if_stale`); the offline path must call it. It also owns the typedef list, whose order must be stable because generated names depend on it. Name collisions between generated and fixed GraphQL names belong to the schema builder. The health body and the GraphQL field stay derived from `ddb-server/src/capabilities.rs`. No git write path, core type or storage format changes.

The health shape and the handshake type are unreleased: no tag contains this feature's commits and its CHANGELOG lines sit under `[Unreleased]`. They change without a deprecation step. The query field name `capabilities` does take a name that an existing repo can already use. Contract 2 states what moves and how clients are told.

## Module placement

No new source file. Edits only:

- `ddb-core/src/service/utility.rs`: stable order in `list_type_schemas`.
- `ddb-server/src/schema/mod.rs`: `render_sdl` freshness; reserved-type filter in `build_schema`.
- `ddb-server/src/schema/per_type_queries.rs`: reserve `capabilities`; resolve all generated query field names before registration.
- `ddb-server/src/schema/queries.rs`: handshake object type renamed, with a name no typedef uses.
- `ddb-server/src/capabilities.rs`: `capabilities_object`.
- `ddb-server/src/lib.rs`: health body and its in-file test.
- Tests: the `ddb-server/src/lib.rs` test module, `ddb-server/src/schema/tests.rs`, `ddb-server/tests/render_sdl_offline.rs`, `ddb-server/tests/graphql_capabilities.rs`, `tests/e2e/schema_sdl.rs`, `tests/e2e/health_capabilities.rs`.
- Docs: `docs/src/technical/server.md` (Health, Capabilities, per-type field naming), `CHANGELOG.md`, and the walkthrough, regenerated through the showboat CLI only.

## Interfaces & contracts

**Contract 1.** Closes: `render_sdl` reads typedefs from the SQLite index without refreshing it (`list_type_schemas` never calls `ensure_fresh`), so on a fresh clone or CI checkout (no `.ddb/`) it exits 0 with base SDL and no typed schema, and after a `git pull` it prints stale SDL; the server rebuilds first. Call `svc.rebuild_if_stale()` before `list_type_schemas()` as other CLI reads do, and add a regression test that deletes `.ddb/` before rendering (verified by reading, not run)

File `ddb-server/src/schema/mod.rs`. The signature `pub async fn render_sdl(repo_path: std::path::PathBuf) -> Result<String, String>` is unchanged. Its first statements become:

```rust
let svc = DoogatService::open(&repo_path).map_err(|e| e.to_string())?;
svc.rebuild_if_stale().map_err(|e| e.to_string())?;
let type_schemas = svc.list_type_schemas().map_err(|e| e.to_string())?;
drop(svc);
```

- A rebuild error is returned. It is never logged and skipped, and base SDL is never printed in its place.
- The rebuild runs before `ActorHandle::spawn`, so the actor starts on a fresh index.
- Freshness means the index matches git HEAD, as for every other CLI read.
- Writing `.ddb/` is allowed. The refresh does not change the git worktree or HEAD. (`GitRepo::open` can commit a v0 to v1 format migration in a repo without `.ddb-version`. That is review finding R6, which every verb shares. It is deferred through the batch deferred record and is not part of this contract.)
- `ddb-core/src/service/utility.rs`: the query in `list_type_schemas` gains `ORDER BY path`. The signature is unchanged. Typedef order is then the same for a fresh index, an incrementally updated index, startup, reload and offline rendering.

**Contract 2.** Closes: The new `Query.capabilities` field is not reserved against typedef names: a typedef named `capability` (plural field) or a singleton typedef named `capabilities` makes `build_schema` panic with "Field `capabilities` already exists" (both reproduced, exit 101), so by the same code path an existing repo with such a type crashes `ddb serve` at startup after upgrade and kills the schema reload task

File `ddb-server/src/schema/per_type_queries.rs`.

- Add `"capabilities"` to `RESERVED_QUERY_FIELD_NAMES`.
- Resolve every generated query field name in one step, before any typedef field is registered:

```rust
/// Query field names of one typedef, after collision handling.
struct QueryFieldNames {
    list: String,
    aggregate: String,
    singleton: Option<String>,
}

/// Keyed by `table_name`. Holds only typedefs present in `known_types`.
fn resolve_query_field_names(
    type_schemas: &[TableSchema],
    known_types: &HashMap<String, String>,
) -> Result<HashMap<String, QueryFieldNames>, String>
```

- `register_dynamic_type_fields` calls it once after `collect_known_types`. `TypeRegistrationState` holds the resulting map in place of `emitted_query_fields`. The list, aggregate and singleton registrars take their names from it.
- The function starts one `HashSet<String>` of taken names from `RESERVED_QUERY_FIELD_NAMES` and makes two passes over `type_schemas`, in slice order. Each chosen name is inserted into the set.
- Pass 1, list and aggregate names of every typedef. `base` is `pluralize_preserving_case(&sanitize_field_name(&schema.table_name))`.
  - `list` is the first free name of `base`, `format!("{base}_list")`.
  - `aggregate` is the first free name of `format!("{base}Aggregate")`, `format!("{list}Aggregate")`.
  - A fallback emits one `tracing::warn!` that names the typedef, the taken name and the fallback.
  - If no candidate is free, return `Err` naming the typedef and the taken names.
- Pass 2, singleton names. Call the existing `resolve_singleton_field_name` for each singleton typedef. Its body, fallback and error text are unchanged.
- List names go first because every schema that builds today already has that order: a singleton field registered before an equal list field panics today. For a given typedef order, no name changes in a repo without a `capabilities` collision.
- What moves in a repo that has the collision:
  - typedef `capability`: list field `capabilities` becomes `capabilities_list`. `capabilitiesAggregate` keeps its name.
  - singleton typedef `capabilities`: singular field `capabilities` becomes `capabilities_singleton`. Its `update_capabilities` and `upsert_capabilities` mutations keep their names.
  - singleton typedef `capabilities_list` beside a typedef `capability`: singular field `capabilities_list` becomes `capabilities_list_singleton`.
- `CHANGELOG.md` `[Unreleased]` gets a `### Changed` line, and `docs/src/technical/server.md` a note in the Capabilities section. Both name the three moves and tell clients to query the new field. The handshake flag `capabilities_handshake` tells a client which naming the server uses. Rollback is the previous binary: names are generated at start and nothing is stored.
- The list and aggregate fields never reach the panic in `Object::field`. Mutation and subscription field names are not covered.

**Contract 3.** Closes: A non-singleton typedef named `capabilities` silently replaces the new `Capabilities { version flags }` object with the user's typed object (reproduced: the SDL shows `type Capabilities { id title ... }` behind `capabilities: Capabilities!`), which destroys the handshake with no error or warning

- `ddb-server/src/schema/queries.rs`: the handshake object type is named `ServerCapabilities`. If a typedef already generates that name, append `_` until the name is free:

```rust
const CAPABILITIES_TYPE_NAME: &str = "ServerCapabilities";

/// Handshake type name that no typedef in `type_schemas` generates.
fn capabilities_type_name(type_schemas: &[TableSchema]) -> String
```

- It compares with `sanitize_type_name(&s.table_name)` of every typedef. `build_query_fields` calls it once and passes the result to `capabilities_type(type_name: &str)` and `register_capabilities_field(query: Object, type_name: &str)`.
- Fields are unchanged: `version: String!`, `flags: [String!]!`. The query field is `capabilities: ServerCapabilities!`. Clients select `version` and `flags` and do not depend on the type name.
- Typedef `capabilities` keeps its type `Capabilities` and its list field `capabilitieses`. Typedef `server-capabilities` keeps its type `ServerCapabilities` and all its typed fields; the handshake type is then `ServerCapabilities_`.
- `ddb-server/src/schema/mod.rs`: at the start of `build_schema`, drop from `type_schemas` every typedef whose `table_name` an earlier entry already has. Keep the first and emit one `tracing::warn!` for each dropped entry. Every later step, `TypeSchemaMap` included, uses the deduplicated list. Two typedefs with one `table_name` make the build panic today.
- Then split off every typedef where `RESERVED_OBJECT_TYPE_NAMES.contains(&sanitize_type_name(&s.table_name).as_str())`. Emit one `tracing::warn!` for each, naming the typedef and the fixed type. Pass only the remaining typedefs to the query, mutation, subscription and `add_typed_doogat_accessors` builders. `TypeSchemaMap` keeps the split-off typedefs.
- The reserved names, declared in `ddb-server/src/schema/mod.rs`:

```rust
/// Fixed object types whose typedef list field also hits a fixed query field.
/// Such a typedef never built; it is skipped instead of replacing the type.
const RESERVED_OBJECT_TYPE_NAMES: &[&str] = &[
    "Doogat",
    "TypeDef",
    "CheckboxItem",
    "UnlinkedMention",
    "Suggestion",
    "StaleDoogat",
    "OrphanDoogat",
    "BrokenSequence",
    "TagEntry",
];
```

- These names are here because of Contract 2. Such a typedef makes the build panic today. With only the list fallback, the build would continue and the typedef would replace the fixed type.
- No working schema loses anything. A split-off typedef has no typed GraphQL fields. Its rows stay reachable through `doogats`, `doogat`, `search`, `sql` and every other transport. The build succeeds.
- No other fixed type name becomes reserved. `Link` in particular stays available, because `link` typedefs work today.

**Contract 4.** Closes: `/health.capabilities` is a JSON array of strings, but the spec requires an object `{ "<flag>": true, ... }` whose keys match the GraphQL `flags`; a consumer reading `capabilities.offline_sdl` gets undefined, and the unit test, e2e test (which rejects an object), docs and CHANGELOG all pin the wrong shape

File `ddb-server/src/capabilities.rs`:

```rust
/// Supported feature flags as a JSON object: `{ "<flag>": true, ... }`.
pub fn capabilities_object() -> serde_json::Map<String, serde_json::Value> {
    FLAGS
        .iter()
        .map(|flag| (flag.to_string(), serde_json::Value::Bool(true)))
        .collect()
}
```

- `health_ready` in `ddb-server/src/lib.rs` uses `"capabilities": crate::capabilities::capabilities_object()`, for `/health` and `/health/ready`, in both the 200 and the 503 body.
- `version` and every other health key are unchanged.
- An absent key means the flag is not supported. No key ever has the value `false`.
- `FLAGS`, `version()` and `capabilities() -> Vec<String>` are unchanged. GraphQL `flags` stays a list in `FLAGS` order. Health key order is not part of the contract.
- The key set of `/health.capabilities` equals the set of GraphQL `flags`.

## Data flow

- Offline SDL: open repo, refresh index from HEAD, list typedefs, spawn in-process handles, `build_schema`, `.sdl()`. `ddb serve` refreshes the same index in the actor's write thread before it answers `get_type_schemas`, so both paths see the typedefs of HEAD.
- Schema build: typedefs, drop repeated table names, reserved-type filter, resolve all query field names, register each typedef. Startup, reload and offline rendering share this code.
- Handshake: `FLAGS` feeds `capabilities()` for GraphQL and `capabilities_object()` for health.

## Reuse inventory

- `DoogatService::rebuild_if_stale` (`ddb-core/src/service/search.rs:77`): call it as is.
- `RESERVED_QUERY_FIELD_NAMES` and `emitted_query_fields` (`ddb-server/src/schema/per_type_queries.rs`): extend; no second registry.
- `resolve_singleton_field_name` (same file): called unchanged in pass 2, and the pattern for the list fallback.
- `sanitize_type_name`, `sanitize_field_name`, `pluralize_preserving_case` (`ddb-server/src/schema/base_types/naming.rs`): use unchanged.
- `collect_known_types` (`per_type_queries.rs`): precedent for a warned skip on a GraphQL type-name collision.
- `serde_json` is already a direct dependency of `ddb-server`.
- No list-field collision helper exists. Searches tried: `emitted_query_fields`, `pluralize_preserving_case`, `RESERVED`, `collision`.

## Alternatives considered

1. **Smallest diff.** Refresh the index, reserve the field name, reserve the type name `Capabilities`, change the health shape. Rejected: a repo that already has a `capabilities` typedef would lose its typed GraphQL fields on upgrade, and a `capability` typedef still needs a list-name rule.
2. **Fail the schema build on any collision.** Rejected: `ddb serve` would refuse to start on an existing repo because the server gained a field.
3. **Chosen: rename the handshake type, resolve names before registration, filter a short list of fixed types.** The extra size is two functions, one filter and one `ORDER BY`. It keeps typed access for `capability`, `capabilities` and `server-capabilities`.

For R1, taking typedefs from `actor.get_type_schemas()` was rejected: the actor only logs a startup rebuild error, so the command could still print base SDL with exit 0.

## Risks & edge cases

- Two typedefs with one plural made the build panic before. Now the first by path keeps the plain name, so the choice depends on HEAD only.
- Accepted: singleton typedefs `capabilities` and `capabilities_singleton` in one repo depend on path order. With `capabilities` first, they become `capabilities_singleton` and `capabilities_singleton_singleton`. With `capabilities_singleton` first, both names of `capabilities` are taken and the build returns an error that names them; the operator renames one typedef. The same holds for `capability` with singletons `capabilities_list` and `capabilities_list_singleton`. This is the PRD 00139 rule, unchanged: `docs/src/technical/server.md` documents it and `singleton_double_collision_fails_schema_build_prd_00139` pins it. Giving free bare names out first would make that test's error name another typedef, and would fail repos with `tags` before `tags-singleton` that build today.
- `ORDER BY path` can change which of two typedefs with one GraphQL type name (`book-mark` and `bookMark`) is exposed, in a repo whose index order differed. The first by path wins, as after a full rebuild today.
- A hand-written typedef name with a leading hyphen (`-suggestion`) gives type `Suggestion` but list field `Suggestions`, so it builds today and replaces the fixed type. The filter now skips it. For names without a leading hyphen, each reserved type name implies the reserved list field.
- Skipping is visible only in the log. This matches `collect_known_types`; a structured warning channel for schema builds is outside this PRD.
- The typedef list itself skips files that do not parse. That is existing core behaviour and is not changed here.
- Rollback is a revert of the rework commit. The index is derived, and nothing persistent changes.
- Likely next changes: more flags (one line in `FLAGS` reaches both surfaces); flags compiled per feature (build `FLAGS` with `cfg`, same helper); more fixed query fields (each must join `RESERVED_QUERY_FIELD_NAMES`, and the fallback then covers typedefs).

## Test strategy outline

Each test that reproduces a defect must fail once against the old code. Tests that pin behaviour which works today (`link`, `bookmark` before `bookmarks`) are compatibility checks and pass on both.

- R1, `ddb-server/tests/render_sdl_offline.rs`: init a repo with a typedef, delete `.ddb/`, render, expect the typed object and list field. Second case: commit a second typedef to git without going through the service, render, expect both. Third case: delete `.ddb/`, create a directory at `.ddb/ddb-rebuild.lock`, render, expect `Err` (the rebuild cannot open its lock file). Fourth case: typedef `bookmark` and singleton typedef `bookmarks`, edit the older one, render, delete `.ddb/`, render again, expect equal SDL. In the first and fourth case also expect the SDL to equal the one built from `ActorHandle::get_type_schemas`, which is the server's own source, on a separate clone of the same HEAD. E2e in `tests/e2e/schema_sdl.rs`: `git clone` a repo, run `ddb schema sdl` in the clone, expect the typed object.
- R3, `ddb-server/src/schema/tests.rs`: typedef `capability` builds and has `capabilities_list`, `capabilitiesAggregate` and `capabilities: ServerCapabilities!`; singleton `capabilities` builds and has `capabilities_singleton`; `capability` with singleton `capabilities_list` builds in both orders with the same names; `bookmark` with singleton `bookmarks` gives `bookmarks: BookmarkConnection!` and `bookmarks_singleton: Bookmarks` in both orders; three typedefs with one plural return `Err`; two typedefs with one `table_name` build and the first wins; `book-mark` and `bookMark` with different columns expose the first in slice order.
- R4, same file: typedef `capabilities` leaves `type ServerCapabilities` with `version` and `flags` beside `type Capabilities` with its own columns; typedef `server-capabilities`, singleton and not, keeps its type, list field, `Doogat` accessor, mutations and incoming relation filter, and the handshake type is `ServerCapabilities_`; typedef `suggestion` builds and leaves `type Suggestion` with `score`; typedef `link` still gets its typed object.
- R4, `ddb-server/tests/graphql_capabilities.rs`: run `{ capabilities { version flags } }` with a `capabilities` typedef installed; update the type-name assertions.
- R5: a unit test in `capabilities.rs` pins keys equal to `FLAGS` and every value `true`; the health unit test and `tests/e2e/health_capabilities.rs` expect the object, on `/health` and `/health/ready`, with keys equal to the GraphQL `flags` as a set. One more unit test in `lib.rs` forces `health_check` to fail and expects 503, `degraded`, the unchanged `version` and the full object.
- Tier 1 gate. A Claude-routed task also runs `cargo test -p ddb-e2e`, because existing code paths are replaced.

## Review log

dispatch 1 (claude): cardinal-sin 0, blocker 2, non-blocker 3, question 1

- Blocker, fixed: the list fallback let a typedef such as `suggestion` replace a fixed type (Contract 3 reserved list).
- Blocker, fixed: fallback names depended on index row order (Contract 1 `ORDER BY path`).
- Non-blocker: Contract 1 overstated that HEAD never changes; wording corrected, R6 named.
- Non-blocker: the rebuild-failure test had no setup; setup added.
- Non-blocker: the 503 body had no planned test; test added.
- Question: the scope of "never panic"; limited to query list and aggregate fields.

dispatch 2 (codex): cardinal-sin 1, blocker 4, non-blocker 2, question 0

- Cardinal sin, fixed: no migration note for clients of a typedef that collides with `capabilities` (Contract 2 lists the moves, CHANGELOG and docs notes, rollback).
- Blocker, fixed: a singleton `capabilities_list` could take the list fallback (two passes, lists first).
- Blocker, rejected with evidence: singletons `capabilities` and `capabilities_singleton` fail the build. This is the PRD 00139 rule, documented and pinned by a test (see Risks).
- Blocker, fixed: the filter removed typed access for `server-capabilities` (the handshake type yields instead).
- Blocker, fixed: path order could move a list field behind a singleton (lists first).
- Non-blocker: tests compared offline with offline; a comparison with the server's typedef source is added.
- Non-blocker: the e2e run applies to Claude-routed tasks only; wording corrected.

dispatch 3 (codex): cardinal-sin 0, blocker 2, non-blocker 2, question 1

- Blocker, resolved by correcting the text: the double-collision outcome depends on order. The suggested reallocation is rejected: it breaks the PRD 00139 test and repos that build today (see Risks).
- Blocker, fixed: two typedefs with one `table_name` still reached duplicate registration (Contract 3 deduplicates first).
- Non-blocker: `ORDER BY path` can change the winner of a type-name collision; documented and tested.
- Non-blocker: fail-first cannot apply to compatibility checks; wording corrected.
- Question: whether the reserved filter hits only unbuildable schemas; checked against `naming.rs`, one exception recorded (leading hyphen).
- The fixes made after dispatch 3 were not reviewed again; the dispatch ceiling is reached.

result: ok
