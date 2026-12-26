---
catchup: force
default_model: opus
model_tier_rationale: invented escape rule for the on-disk form of user text
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Round-trip the value of a body column

Source: agoge report of 2026-12-25 (docs/dev/project-management/audit-results/agoge-2026-12-25.md), finding 11 (HIGH, verified), and hold stub 00257 (docs/dev/project-management/prds/hold/00257-triage-body-column-renames-can-rewrite-headings-v1.md). No discovery document: both sources state the problem and the evidence.
Scope: repo

## Problem

A TEXT column is stored as a body section: a heading with the column name, then the value. Three defects follow from that form.

- A value with a Markdown heading is cut at the heading when it is read, because `extract_sections` (`ddb-core/src/parser/mod.rs:165`) starts a new section there. A later update leaves the rest of the old value in the file: `update_body_section` (`ddb-core/src/sql_engine/builders/update_apply.rs:68`) replaces the text only up to the next `## ` line.
- A `---` line in a value can become the border of the reference section (`split_zones`, `ddb-core/src/parser/zones.rs:40`).
- RENAME COLUMN replaces the heading text everywhere in the body (`rename_key_in_doogat`, `ddb-core/src/sql_engine/builders/update_apply.rs:150`). A rename of `note` to `memo` also changes the heading of the column `notes`.

Markdown in a note is normal input, so this loses user text.

## Solution

Escape the lines of a value that the parser would read as structure, and remove the escape on read. Compare whole heading lines in each place that finds a section.

## Requirements

### Must have
- A write puts one backslash before each line of a body-column value that the parser reads as a heading or as a `---` separator, or that already has backslashes before such text. Lines inside a fenced code block stay as they are, because the parser ignores them.
- Each reader of a body column removes exactly one backslash from such a line: the materializer (`extract_column_value`), the GraphQL field reader and the zone migration (both use `extract_body_section`, `ddb-core/src/consistency/mod.rs:101`).
- For each string without a trailing line break, the value that is read equals the value that was written.
- Update, unset and rename find a section by its whole heading line. The required-field check in `check_required_fields` (`ddb-core/src/indexer/materialize/schema_helpers.rs:32`) does the same.
- An existing file without an escape reads as before.

### Nice to have
- None.

### Out of scope
- The free body of a document: it is Markdown of the user and gets no escape.
- The repair of files that already hold the rest of an old value.

### Transport impact
CLI, GraphQL, REST, FFI and PgWire read and write the exact value. The stored file shows a backslash, which Markdown renders as the plain character. A client that reads raw Markdown sees the backslash: name this in the CHANGELOG entry and in the format guide.

## Implementation

### Module: body value form
- **Location**: `ddb-core/src/parser/body_value.rs`, `ddb-core/src/parser/mod.rs`, `ddb-core/src/parser/tests.rs`
- **Responsibility**: escape and unescape, with the predicates of the parser
- **Exports**: `escape_body_value`, `unescape_body_value`
- **New symbols**: `escape_body_value`, `unescape_body_value`

### Module: writers
- **Location**: `ddb-core/src/sql_engine/builders/data_doogat.rs`, `ddb-core/src/sql_engine/builders/update_apply.rs`, `ddb-core/src/consistency/zone_migrate.rs`
- **Responsibility**: escape on write; whole-line heading match
- **Exports**: unchanged builders

### Module: readers
- **Location**: `ddb-core/src/indexer/materialize/schema_helpers.rs`, `ddb-core/src/consistency/mod.rs`, `ddb-server/src/schema/base_types/to_gql.rs`
- **Responsibility**: unescape on read; whole-line required check
- **Exports**: `extract_body_section`

### Module: proof and docs
- **Location**: `ddb-core/tests/property_tests.rs`, `ddb-core/src/sql_engine/tests.rs`, `docs/src/technical/parser.md`, `docs/src/guide/format-reference.md`, `CHANGELOG.md`
- **Responsibility**: the round-trip property and the file format
- **Exports**: none
- **New symbols**: `body_column_value_round_trips`

### Dependencies
- body value form: No dependencies (foundation)
- writers: Depends on [body value form]
- readers: Depends on [body value form]
- proof and docs: Depends on [writers, readers]

## Tasks

### Phase 0: Foundation
- [ ] Add the two functions - Acceptance: unit tests for a heading of each level, `---`, a line that already starts with a backslash and a heading, a fenced block with a heading in it, and an empty value; unescape after escape gives the input.

### Phase 1: Core
- [ ] Use them in all writers and all readers in one change (depends on: Phase 0) - Acceptance: a SQL test inserts, selects, updates and selects a value with a heading and a `---` line; after the update the file holds no line of the old value. The test fails on the old code.
- [ ] Match whole heading lines in update, unset, rename and the required check (depends on: Phase 0) - Acceptance: a rename of `note` leaves the heading of `notes`; the test fails on the old code.

### Phase 2: Integration
- [ ] Add the property test `body_column_value_round_trips`, update the docs and the CHANGELOG, and move hold stub 00257 to `docs/dev/project-management/prds/done/` with a line that names this PRD (depends on: Phase 1) - Acceptance: `cargo test -p ddb-core --test property_tests body_column_value_round_trips` passes.

## Success Criteria

- `body_column_value_round_trips` passes.
- `cargo build`, `cargo clippy --workspace --all-targets` and `cargo test-ci` pass.
