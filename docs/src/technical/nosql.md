# NoSQL Index (redb)

Doogat DB includes an optional redb-based key-value index behind the `nosql` feature flag. It complements SQLite (which provides FTS5 full-text search and SQL queries) with fast O(1) key lookups and prefix scans.

## When to use

- **redb**: fast single-doogat lookups by ID, type, or tag; backlink traversal; mobile/embedded scenarios where SQLite overhead is unnecessary
- **SQLite**: full-text search, complex SQL queries, materialized type tables

## Build

```bash
cargo build -p ddb-core --features nosql
```

## Table design

| Table | Key | Value | Purpose |
|-------|-----|-------|---------|
| `doogats` | doogat ID | JSON-serialized `ParsedDoogat` | Primary store |
| `by_type` | `{type}/{id}` | empty | Type index for prefix scan |
| `by_tag` | `{tag}/{id}` | empty | Tag index for prefix scan |
| `links` | `{target_id}/{source_id}` | empty | Backlink index |

Secondary tables use composite string keys with "/" separator. Prefix scans on `{prefix}/` efficiently return all matching IDs.

## API

```rust
use ddb_core::nosql::RedbIndex;

let idx = RedbIndex::open(Path::new(".ddb/index.redb"))?;

// Index a doogat (upsert — cleans old secondary entries first)
idx.index_doogat(&parsed_doogat)?;

// Single lookup
let doogat = idx.get("20240101120000")?;

// Prefix scans
let project_ids = idx.scan_by_type("project")?;
let rust_ids = idx.scan_by_tag("rust")?;
let backlink_ids = idx.backlinks("20240102000000")?;

// Remove
idx.remove_doogat("20240101120000")?;

// Full rebuild from git
let count = idx.rebuild(&git_repo)?;
```

## Serialization

Values use JSON (`serde_json`) rather than bincode. This avoids compatibility issues with Doogat DB's polymorphic deserializers (e.g., `DoogatId` accepts both string and integer formats from YAML frontmatter).

## Server Integration

The GraphQL server (`ddb-server`) enables `nosql` by default and provides:

- **Dual-write**: every create/update/delete that touches SQLite also writes to redb. The actor holds an `Option<RedbIndex>` alongside `Index`.
- **REST endpoints** at `/nosql/`:
  - `GET /nosql/:id` — get doogat by ID (O(1) lookup)
  - `GET /nosql?type=<type>` — scan by type prefix
  - `GET /nosql?tag=<tag>` — scan by tag prefix
  - `GET /nosql/:id/backlinks` — backlinks for a doogat

## CLI Integration

The CLI (`ddb-cli`) also enables `nosql` by default:

```bash
ddb get <id>              # fetch doogat by ID (reads git, not redb)
ddb scan --type project   # prefix scan by type (redb)
ddb scan --tag rust       # prefix scan by tag (redb)
ddb backlinks <id>        # list backlinks (not redb)
```

Every NoSQL read rebuilds the redb index from git first: `ddb scan` in the CLI and the NoSQL HTTP GET routes in the server (`open_nosql_fresh` in `ddb-core/src/service/utility.rs`). This keeps the index consistent with git. The rebuild is one transaction, so it flushes to disk once. The cost of a read still grows with the number of documents (measured 2026-12-22 on macOS, debug build, 21 documents: 87 ms for one read), and the server runs NoSQL reads one at a time on the write-actor thread. Backlog PRD 00192 owns the removal of the rebuild on each read. Server writes also update the index (dual-write, best-effort).

## Implementation

`ddb-core/src/nosql.rs` — gated behind `#[cfg(feature = "nosql")]`. All operations are single-transaction for consistency. Upserts clean old secondary index entries before re-inserting to handle type/tag/link changes.
