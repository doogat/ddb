# Application Contract

**Source**: `ddb-core/src/app_contract/`

## Purpose

The `app_contract` module defines the shared, adapter-neutral surface that every transport (CLI, GraphQL, REST, PgWire, FFI, NoSQL HTTP) routes through. It sits above storage/index adapters and below transport adapters.

Goals (from PRD 00147):

- Define shared app-level commands and results for core workflows.
- Make warnings first-class so partial success and best-effort behavior are visible.
- Define a shared structured error envelope suitable for transport adapters.
- Keep transport adapters focused on auth, serialization, request parsing, and response formatting.
- Provide the contract surface that conformance tests can target.

## Module layout

| File | Owns |
|------|------|
| `mod.rs` | Module re-exports and the adapter-neutrality invariant note. |
| `commands.rs` | Input command DTOs (`CreateCommand`, `ReadCommand`, `UpdateCommand`, `DeleteCommand`, `SearchCommand`) and the shared `PageRequest` pagination policy. |
| `results.rs` | Result payloads (`ReadResult`, `BrokenBacklink`, `DeleteResult`, `AppSearchResult`). |
| `output.rs` | `AppOutput<T>` envelope and `AppWarning`. |
| `error.rs` | `AppError`, `AppErrorCategory`, and the `From<DoogatError>` mapping. |

The adapter-neutrality invariant is enforced by the integration test `ddb-core/tests/app_contract_adapter_guard.rs`.

## Command DTOs

Commands are plain structs of domain/shared types. They follow a `<Verb>Command` naming pattern:

```rust
pub enum UnregisteredTypePolicy {
    /// Reject an unregistered `doogat_type` with `TYPE_NOT_REGISTERED`
    /// (GraphQL `createDoogat` and the REST POST handler; default).
    Strict,
    /// Create a base doogat (no typed validation) for an unregistered
    /// `doogat_type`, attaching an `UNREGISTERED_TYPE_BASE_ONLY` warning.
    /// The CLI uses this to preserve the released (<= v0.2.5) contract.
    BaseOnly,
}

pub struct CreateCommand {
    pub title: Option<String>,
    pub tags: Vec<String>,
    pub doogat_type: Option<String>,
    pub body: Option<String>,
    pub fields: BTreeMap<String, Value>,
    pub on_conflict: ConflictAction,
    pub unregistered_type_policy: UnregisteredTypePolicy,
}

pub struct ReadCommand { pub id: String }
pub struct UpdateCommand { /* id + optional title/tags/type/body + fields */ }
pub struct DeleteCommand { pub id: String, pub message: Option<String> }
pub struct SearchCommand {
    pub query: String,
    pub page: PageRequest,
    pub types: Option<Vec<String>>,
    pub tag: Option<String>,
}
```

`title` and `body` are `Option` so transports can omit them and rely on
service-level defaults (e.g. `title_template`). `on_conflict` selects the
duplicate-identity behaviour. `unregistered_type_policy` makes create strictness
an explicit per-caller input rather than an accident of shared routing (PRD
00155): the CLI passes `BaseOnly` (restoring the released lenient base-only
create for unregistered types, with an `UNREGISTERED_TYPE_BASE_ONLY` warning),
while the GraphQL and REST actor passes `Strict` (rejects unregistered types with
`TYPE_NOT_REGISTERED`). FFI `create_structured` passes `BaseOnly` too (PRD
00177): an embedded app gets the same lenient base-only create as the CLI, with
the `UNREGISTERED_TYPE_BASE_ONLY` warning on `CreateResultRecord.warnings`
rather than a failed call. The field is required — there is no `Default` on
`CreateCommand`, so every transport consciously states its policy. See
`docs/src/guide/building-apps.md` for the per-interface contract matrix.

### Structured `fields` input (PRD 00178)

`fields` arrives from every transport as a native map, never a JSON-encoded
string. Transports decode their wire shape into one `RawFieldsInput`
(`BTreeMap<String, Option<Value>>`, where `None` is an explicit `null`), then
call the shared normalizers in `app_contract/fields_normalize.rs`:

- `normalize_create_fields` drops `None` keys, so a `null` on create omits the key.
- `normalize_update_fields` moves `None` keys into `unset_fields`, so a `null`
  on update unsets the key. No literal `null` text is ever written.

REST (`CreateBody`/`UpdateBody.fields` as a JSON object), GraphQL (`fields` and
singleton `input` typed `JSON`), and FFI (`Vec<FieldEntryValue>` plus
`unset_fields`) all route through these two functions, so null handling cannot
drift per transport. The old encoded-string form is rejected as `InvalidInput`
on REST and GraphQL. This was a direct beta migration with no deprecation window
(maintainer decision); see `compatibility-checklist.md` for the migration notes.
The `typed_fields_create` conformance fixture covers GraphQL and REST, and the e2e
scenario `tests/e2e/integration_structured_fields_input.rs` covers REST. The
harness has a REST driver since PRD 00175; it sends `fields` as the native object.

Per AGENTS.md: "no `rusqlite`, `git2`, `redb`, `axum`, or `async_graphql` in `ddb-core/src/types/**`; convert at adapter boundaries." The same rule applies here. Commands carry only domain types (e.g. `crate::types::Value`) and `std` types.

## Read and delete: `ReadResult`, `DeleteResult`

Read and delete are routed through the contract (PRD 00175). CLI, GraphQL, REST,
and FFI call these two entrypoints:

```rust
pub fn read(&self, cmd: ReadCommand) -> Result<AppOutput<ReadResult>>
pub fn delete(&self, cmd: DeleteCommand) -> Result<AppOutput<DeleteResult>>

pub struct ReadResult { pub doogat: ParsedDoogat, pub raw_content: String }
pub struct DeleteResult { pub broken_backlinks: Vec<BrokenBacklink> }
pub struct BrokenBacklink { pub source_id: String, pub source_path: String }
```

`raw_content` is the exact file content that `doogat` was parsed from. Both come
from one file read, so they cannot disagree. CLI and FFI return `raw_content`.
GraphQL and REST return the parsed `doogat`.

`DeleteCommand.message` is the commit message. When it is `None`, the message is
`delete doogat <id>`. FFI passes the caller's message. The CLI passes `None`.

`delete` reports each broken backlink twice: as a typed entry in
`broken_backlinks`, and as one warning with the code `BROKEN_BACKLINK` and the
message `<source_id> (<source_path>) still references the deleted doogat`.
A broken backlink is a surviving doogat that still links to a removed one: the
deleted doogat or a CASCADE descendant. Each survivor is listed once.

Both verbs keep the warnings of their first `ensure_fresh()` call and attach at
most one `REINDEX_SKIPPED_FILES` warning. A GraphQL or REST read runs on a
`ReadPool` reader, which skips the freshness check. Such a read carries no reindex
warning until PRD 00190 changes that.

NoSQL HTTP read does not use `read` and is unchanged. NoSQL HTTP delete belongs to
PRD 00192.

## Search: `SearchCommand`, `PageRequest`, `AppSearchResult`

Search has one contract entrypoint (PRD 00176). CLI, GraphQL, REST, and FFI
decode their own request shape into a `SearchCommand` and call
`DoogatService::search_command`.

### `PageRequest`

```rust
pub struct PageRequest { pub limit: usize, pub offset: usize }

impl PageRequest {
    pub const DEFAULT_LIMIT: usize = 50;
    pub const MAX_LIMIT: usize = 10_000;
    pub fn decode(limit: Option<i64>, offset: Option<i64>) -> Result<Self>;
}
```

`PageRequest::decode` is the one search pagination policy. Transports pass the
raw values they received, or `None` when the caller omitted them:

| Input | Result |
|-------|--------|
| `limit` absent | `50` |
| `limit` in `1..=10_000` | that value |
| `limit` `<= 0` or `> 10_000` | `DoogatError::Validation` |
| `offset` absent | `0` |
| `offset` `>= 0` | that value |
| `offset` `< 0` | `DoogatError::Validation` |
| a value that does not fit in `usize` | `DoogatError::Validation` |

It never clamps. Every error maps to `VALIDATION_ERROR` /
`AppErrorCategory::InvalidInput` (HTTP 400) through the shared error table. Before
00176, each transport had its own copy: GraphQL defaulted to 20 and erred above
10,000, REST clamped silently to 1-200, the CLI defaulted to 20 through clap, and
FFI `search_paginated` had no bounds. All four now decode through `PageRequest`.
`PageRequest` holds no search-specific fields, so a later list contract and
00180's NoSQL scan cap can reuse it.

### `SearchCommand`

`query` goes through the search-query normalizer unchanged. `types` (match any
listed type) and `tag` (match this tag) map onto `crate::types::SearchFilters`.
Relation `where` filters are not part of `SearchCommand`. They stay a GraphQL
specialization (00159/00182); see the GraphQL resolver fork in
[server.md](server.md#search-resolver-and-searchcommand).

### `AppSearchResult`

```rust
pub struct AppSearchResult {
    pub items: Vec<crate::types::SearchResult>,
    pub total: usize,
    pub query: String,
}
```

`items` is one page of the canonical core `SearchResult`, with all ten fields:
`id`, `title`, `path`, `snippet`, `rank`, `updated_at`, `tags`, `doogat_type`,
`fields`, `created_at`. `total` is the full match count, not the page length.
`query` echoes the request. Transports serialize every hit field. They do not
define their own field subset.

### `search_command`

```rust
pub fn search_command(&self, cmd: SearchCommand) -> Result<AppOutput<AppSearchResult>>
```

It runs `ensure_fresh()`, builds `SearchFilters { types, tag, where_filters: None }`,
and calls `search_paginated_filtered`. The `warnings` vector holds at most one
`REINDEX_SKIPPED_FILES` entry. The older `search(&str)`,
`search_paginated`, and `search_paginated_filtered` methods stay as the mechanism
under the facade. CLI and FFI call `search_command` directly. GraphQL and REST
reach it through `ReadPool::search_command`.

## `AppOutput<T>`

The success envelope for app-facing operations:

```rust
pub struct AppOutput<T> {
    pub value: T,
    pub warnings: Vec<AppWarning>,
}
```

Contract: "best-effort behavior, skipped rows, mirror issues, repair hints, and degraded reads are represented as structured warnings" (PRD 00147). A successful `AppOutput` with a non-empty `warnings` vector is the normal way partial success surfaces.

## `AppWarning`

```rust
pub struct AppWarning {
    pub code: &'static str,
    pub message: String,
}
```

`code` is a stable identifier; `message` is human-readable. Per PRD 00147: "transport adapters may format warnings differently but may not discard them for promised workflows."

## `AppError` envelope

```rust
pub enum AppErrorCategory {
    NotFound,
    InvalidInput,
    Conflict,
    Internal,
}

pub enum AppErrorDetail {
    String(String),
    List(Vec<String>),
}

pub struct AppError {
    pub code: &'static str,
    pub message: String,
    pub category: AppErrorCategory,
    pub field: Option<String>,
    pub details: Vec<(String, AppErrorDetail)>,
}
```

- `code` is a stable static string (e.g. `"NOT_FOUND"`, `"VALIDATION_ERROR"`, `"CONFLICT"`, `"INTERNAL_ERROR"`).
- `category` lets transports map to status without parsing `code`.
- `field` carries an optional field/path detail for input errors (`NOT_NULL_VIOLATION` and single-column `UNIQUE_VIOLATION` populate this with the column name).
- `details` preserves the full structured context from `DoogatError::Structured` as adapter-neutral key-value pairs. Non-structured errors produce an empty `details` vec.

`impl From<DoogatError> for AppError` maps existing `DoogatError` variants (`NotFound`, `Validation`, `Parse`, `InvalidPath`, `BadRequest`, `Conflict`) and the structured codes from `error::codes` (e.g. `SINGLETON_NOT_FOUND`, `UNIQUE_VIOLATION`, `REFERENCES_VIOLATION`, `NOT_NULL_VIOLATION`, `UNKNOWN_FIELD`, `TYPE_NOT_REGISTERED`) into the right `AppErrorCategory`. Anything else falls through to `AppErrorCategory::Internal` with code `"INTERNAL_ERROR"`.

## `DoogatService` facade

Transports route through `DoogatService` app-command entrypoints rather than calling lower-level service methods directly. The `create` entrypoint:

```rust
pub fn create(&self, cmd: CreateCommand) -> Result<AppOutput<ParsedDoogat>>
```

(`Result<T>` is `ddb-core`'s alias for `std::result::Result<T, DoogatError>`.) Other CRUD verbs follow the same `cmd -> Result<AppOutput<...>>` shape as they migrate.

FFI is no longer an exception. PRD 00177 replaced the raw-markdown
`DoogatDriver.create_doogat` / `update_doogat` exports with
`create_structured` / `update_structured`, which build a `CreateCommand` /
`UpdateCommand` and call `DoogatService::create` / `DoogatService::update` like
every other transport, then render the returned `AppOutput<ParsedDoogat>` as a
`CreateResultRecord` / `UpdateResultRecord` carrying the value's meta and the
warnings. See [ffi.md](ffi.md#structured-create-and-update-prd-00177).

## Transport adapter responsibilities

Transports own "auth, serialization, request parsing, and response formatting" (PRD 00147). Business policy lives in the contract/service layer.

Per AGENTS.md: "New cross-interface behavior belongs in the app contract first; transports should adapt commands/results, not own business policy." A transport adapter:

- Parses an incoming request into a `*Command`.
- Calls the matching `DoogatService` entrypoint.
- Renders the returned `AppOutput<T>` (value plus warnings) and any `AppError` in its native shape.
- Must surface warnings; discarding them on promised workflows is a contract violation. CLI prints warnings to stderr (one per line as `warning: <code>: <message>`). REST surfaces warnings in the `warnings` response field (always present, empty array when none). GraphQL warning forwarding is deferred (see PRD 00154, graphql-response-extension-warnings-v1).

## Worked example: createDoogat

A `CreateCommand` flows uniformly through both transports:

1. **GraphQL**: `ddb-server/src/schema/mutations/operations.rs` parses the `createDoogat` mutation input and calls `ActorHandle::create`, which builds a `CreateCommand` in `ddb-server/src/actor/mod.rs`.
2. **CLI**: `ddb-cli/src/commands/crud.rs` parses `ddb create` flags into a `CreateCommand`.
3. Both call `DoogatService::create(cmd)` and receive `Result<AppOutput<ParsedDoogat>, DoogatError>`.
4. On `Ok(AppOutput { value, warnings })`, each transport renders `value` in its native format (GraphQL object, CLI text, REST JSON) and emits `warnings`: CLI prints to stderr; REST includes a `warnings` array in the response body (always present). GraphQL warning forwarding is deferred to PRD 00154.
5. On `Err(e)`, each transport maps via `AppError::from(e)` to the right status/exit code and message.

The business policy (typedef routing, validation, ID generation, git commit) lives in `DoogatService::create`; both transports stay thin.
