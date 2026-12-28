---
catchup: force
default_model: sonnet
model_tier_rationale: one function with the rule given and tried; one exception in the merge writer; each rule has a named test
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Quote frontmatter text that YAML misreads

Source: jink product check of 2026-12-28 (finding 1, section "Causes in ddb"), reproduced on 2026-12-28 with the binary of commit 47ca278. No discovery document: the reproduction states the problem and the evidence.
Scope: repo

## Problem

`yaml_quote` (`ddb-core/src/parser/yaml_bridge.rs:94`) quotes a title, tag or type only when it contains one of `: [ ] { } #`. Other text that YAML reads in a different way goes into the file as it is. Four effects, all measured:

- **An edit hides the document.** `UPDATE item SET title = '"Quoted" text'` commits a file that cannot be parsed, and then returns a YAML error. The next reindex skips the file, so the row is gone from each query. `ddb create --title '@home'` does the same. The text stays in git, but only a person who edits the file by hand gets the document back.
- **A sync drops the edits of one device.** The merge writes its fields with the same function (`ddb-core/src/crdt_resolver/frontmatter.rs:327`). A title such as `- minus` makes the merged text invalid, also when the file on disk has correct quotes. The sync then falls back to the last writer for the whole file (`ddb-core/src/sync_manager/mod.rs:562`). In the test, an edit of a field that only one device touched was lost. The report says "conflicts resolved: 1", and only a log line names the fallback. The same conflict with a plain title keeps both edits.
- **The text changes or is empty.** The titles `null`, `~`, `&amp` and `!bang` are stored without an error and read back as empty. A space at the start is lost.
- **An insert fails.** SQL `INSERT` refuses titles that start with `"`, `- `, `@`, `*`, `%`, a backtick, `|`, `>`, `'`, `? ` or `,`.

## Solution

Ask the YAML parser: write text without quotes only when it reads back as the same text. Else write it in double quotes with full escapes.

## Requirements

### Must have
- `yaml_quote` returns the text without quotes only when all three hold: it has none of `: [ ] { } #`; it has no control character and none of U+2028, U+2029, U+FEFF; and `serde_yaml::from_str::<Option<String>>` of the text gives the same text.
- All other text is in double quotes. Backslash and double quote are escaped as today. Newline, carriage return and tab become `\n`, `\r` and `\t`. Each other control character and the three code points above become `\uXXXX`.
- Text that is written correctly today keeps its bytes: `true`, `123` and `2026-01-01` stay without quotes, and a title with a colon keeps its double quotes.
- A merge keeps the type of a value. `map_to_yaml` (`ddb-core/src/crdt_resolver/frontmatter.rs:322`) gets a null as the text "null" and must write it without quotes, as today. A number stays a number.

### Nice to have
- None.

### Out of scope
- A repair of files that are already unreadable. `ddb reindex` names each one, and the repair is to put quotes around the title.
- The fallback to the last writer when a merge fails for another reason.

### Transport impact
CLI, GraphQL, REST, PgWire, FFI and NoSQL HTTP: all writes reach the same serializer, so writes that failed or hid a document now succeed. No request, response or error shape changes. Conformance: the unit test covers the shared serializer, and the e2e scenario proves the SQL and the sync path. The jink contract test "ddb_loses_titles_that_need_yaml_quotes" fails when this ships; it tells jink to delete its own guard.

## Implementation

### Module: frontmatter text
- **Location**: `ddb-core/src/parser/yaml_bridge.rs`, `ddb-core/src/parser/tests.rs`
- **Responsibility**: the rule for quotes and escapes
- **Exports**: `yaml_quote` (signature unchanged)
- **New symbols**: `titles_tags_and_types_read_back_unchanged`

### Module: merged frontmatter
- **Location**: `ddb-core/src/crdt_resolver/frontmatter.rs`, `ddb-core/src/crdt_resolver/tests.rs`
- **Responsibility**: a merge of fields that need quotes stays a field merge; null and numbers keep their type
- **Exports**: `merge_frontmatter` (signature unchanged)
- **New symbols**: `merge_keeps_both_edits_when_the_title_needs_quotes`, `merge_keeps_null_and_number_types`

### Module: proof and docs
- **Location**: `tests/e2e/main.rs`, `tests/e2e/integration_title_quotes.rs`, `docs/src/technical/parser.md`, `CHANGELOG.md`
- **Responsibility**: the scenario through the CLI; the documented rule (`docs/src/technical/parser.md:129`)
- **Exports**: none
- **New symbols**: `integration_title_that_needs_quotes_survives_edit_and_sync`

### Dependencies
- frontmatter text: No dependencies (foundation)
- merged frontmatter: Depends on [frontmatter text]
- proof and docs: Depends on [frontmatter text, merged frontmatter]

## Tasks

### Phase 0: Foundation
- [ ] Add the test `titles_tags_and_types_read_back_unchanged`, then change `yaml_quote` - Acceptance: the test serializes and parses a document for each text and compares title, tag and type. The texts are at least: `"quoted" start`, `- minus`, `@home`, `*star`, `&amp`, `!bang`, `%pct`, a backtick at the start, `|pipe`, `>gt`, `'single`, `? q`, `,comma`, `-`, `---`, `null`, `~`, a space at the start, a space at the end, a newline, a colon with a line that holds only `---`, a tab, U+0085, U+2028, `true`, `123`, `1e3`, `back\slash`. It fails on the old code. `yaml_canonical_special_chars_quoted` passes without a change.

### Phase 1: Core
- [ ] Keep null and numbers without quotes in `map_to_yaml`, with the two merge tests (depends on: Phase 0) - Acceptance: `merge_keeps_both_edits_when_the_title_needs_quotes` fails on the old code; `merge_keeps_null_and_number_types` passes on the old and on the new code; `cargo test -p ddb-core --test crdt_determinism` passes.

### Phase 2: Integration
- [ ] Add the e2e scenario, correct the rule in the documentation, add the CHANGELOG entry under `Fixed` (depends on: Phase 1) - Acceptance: the scenario sets a title that starts with a double quote through SQL `UPDATE`, reindexes and reads the row; then two nodes change the same field of a document with the title `- minus`, one node also changes a second field, and after the sync the second change is present. Both parts fail on the old code.

## Success Criteria

- The read-back test, the merge test and the e2e scenario fail on the code before this PRD and pass after it.
- `cargo build`, `cargo clippy --workspace --all-targets` and `cargo test-ci` pass.

## Evidence

A trial of the rule on 2026-12-28 repaired the edit and the sync case. With it, 1036 unit tests of ddb-core (parser, merge, git, sync, schema, index, service) and the property, sync and merge tests in `ddb-core/tests/` passed without a change to a test. The trial is not in the tree. It did not have the exception for null.
