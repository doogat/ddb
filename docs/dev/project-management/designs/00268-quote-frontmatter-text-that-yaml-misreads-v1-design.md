# Design: quote frontmatter text that YAML misreads (PRD 00268)

## Architecture fit
The change stays in `ddb-core`: the frontmatter serializer (`parser/yaml_bridge.rs`) and the frontmatter merge (`crdt_resolver/frontmatter.rs`). Every transport reaches these through `parser::serialize` or `merge_frontmatter` (`resolve_conflicts`, `resolve_append_log`), so no transport code, public signature or response shape changes.

## Module placement
Edits: `ddb-core/src/parser/yaml_bridge.rs`, `ddb-core/src/parser/tests.rs`, `ddb-core/src/crdt_resolver/frontmatter.rs`, `ddb-core/src/crdt_resolver/tests.rs`, `tests/e2e/main.rs`, `docs/src/technical/parser.md`, `CHANGELOG.md`, `docs/src/technical/crdt-resolver.md` (Frontmatter Merge, step 1), `ddb-core/src/parser/mod.rs`.
New: `tests/e2e/integration_title_quotes.rs`.

## Interfaces & contracts

### `pub(crate) fn yaml_quote(s: &str) -> String` (signature unchanged)
Returns `s` unchanged only when all three hold:
1. `s` has none of `:` `[` `]` `{` `}` `#`;
2. no char of `s` satisfies `char::is_control`, and none is `'\u{2028}'`, `'\u{2029}'` or `'\u{FEFF}'`;
3. `matches!(serde_yaml::from_str::<Option<String>>(s), Ok(Some(ref r)) if r == s)`.

Otherwise returns `s` between double quotes, escaping in one pass over chars: `\` to `\\`, `"` to `\"`, newline to `\n`, carriage return to `\r`, tab to `\t`, every other control char and U+2028, U+2029, U+FEFF to `\uXXXX` (`format!("\\u{:04X}", c as u32)`; all are at most U+FFFF). All other chars pass through. The old `contains("[[")` arm is redundant and goes. The empty string is written `""`.

### Non-text values in the merge (`crdt_resolver/frontmatter.rs`)
`const YAML_MARKER: &str = "\0yaml:";`
- `yaml_to_map`, for a field value and for a sequence item: a `String` keeps its text, except that one which starts with NUL, or for which `serde_yaml::from_str::<serde_yaml::Value>` gives a `Null`, `Bool` or `Number` (so `"123"`, `"true"`, `"null"`, `"~"`), is marked like a non-text value, which keeps it a string and keeps it distinct from the number or bool and from the marker itself; a `Number` or `Bool` keeps its text as today (`123`, `true`); every other value (null, mapping, nested sequence, tagged) becomes `YAML_MARKER` followed by `serde_yaml::to_string(value)`. A top-level sequence field is still `FmValue::List`.
- Text fields are the exception: for the keys `id`, `title`, `date`, `type` and the items of `tags` (the parser reads each as a string whatever its quoting, `RawDoogatMeta`), a `String` that reads as `Bool` or `Number` is NOT marked. So `"123"` and `123` are one value there, and a quoting-only difference is never an edit. NUL-starting and null-reading strings are still marked.
- `map_to_yaml` parses the text after the marker back with `serde_yaml::from_str::<serde_yaml::Value>`. A marked scalar is written as `serde_yaml::to_string` of the one-entry mapping `{key: value}` (so null is `key: null`). A list that holds any marked item is written the same way, as `{key: Sequence}`, unmarked items built from their text with `serde_yaml::from_str::<serde_yaml::Value>(&yaml_quote(item))`. All other scalars and lists are written as today through `yaml_quote`.
- `map_to_yaml` returns `Result<String>`; `merge_frontmatter` keeps its signature.

Why a marker and not the text `null`: a file can hold `title: "null"`, which reads as the text `null`; writing that plain would empty the title. Why all non-text values: today a nested list (`unique_together`) becomes invalid YAML, so the merge falls back to last-writer-wins and the value survives. With stricter quoting the merged file would parse and commit the structure as a string, and the type would lose its schema.

### Empty title and type (`parser/mod.rs::serialize`)
An empty `title` or `type` keeps today's bytes (`title: ` / `type: `), which read back as `None`. Only non-empty text goes through `yaml_quote`. `yaml_quote("")` itself returns `""` (used for tags and merge items). A tag `null` or `~` now gets quotes; the value is unchanged.

`yaml_quote` also escapes U+FFFE and U+FFFF (rule 2 and the `\uXXXX` set include them): libyaml rejects them raw, even inside quotes.

Tests (names exact): `titles_tags_and_types_read_back_unchanged` (PRD list plus U+FFFE), `merge_keeps_both_edits_when_the_title_needs_quotes`, `merge_keeps_null_and_number_types` (passes on old and new code), `merge_keeps_nested_structures_and_the_text_null` (typedef `columns` plus two-column `unique_together`, `attachments`, `title: "null"`, a string extra `"123"`, a list `[123, "123"]`, and the string `"\0yaml:null"`; fails on old code), `merge_ignores_quoting_in_text_fields` (ancestor `title: "123"` and tag `"7"`, one side rewrites them unquoted, the other retitles; the retitle wins and the tag is not doubled), `integration_title_that_needs_quotes_survives_edit_and_sync`.

## Data flow
Write: `ParsedDoogat` to `parser::serialize` to `yaml_quote` for title, tag and type; extras already go through `serde_yaml`.
Merge: three YAML texts to `yaml_to_map` (non-text values to marker) to Automerge scalars and list set merge to `map_to_yaml` (marked values through `serde_yaml`, else `yaml_quote`) to `parse_frontmatter` to `serialize`.

## Reuse inventory
- `serde_yaml::from_str` (already a dependency): the YAML parser decides whether plain text reads back.
- `parser::parse_frontmatter` / `parser::serialize`: the read-back test uses them.
- `merge_frontmatter` test style in `crdt_resolver/tests.rs:1-100`.
- Two-node sync scenarios: `tests/e2e/integration_sync.rs`, `tests/e2e/sync_crdt.rs`, `tests/e2e/common.rs`.
- Existing escape helper: nothing found, greps tried: `yaml_quote`, `replace('\\'` in `yaml_bridge.rs`.

## Alternatives considered
1. Smallest diff: extend the character list in `yaml_quote` with leading indicators. Rejected: it misses `null`, `~`, spaces and control chars, and each missed case hides a document.
2. Chosen: ask the parser whether the plain text reads back. A few lines more, complete by construction.
3. Write every string through `serde_yaml::to_string`. Rejected: it changes bytes of files that are correct today (single quotes, block scalars, quoting of `true` and `123`), which the PRD forbids.

For values in the merge: `s == "null"` (smallest; loses the text `null` and does not cover nested values), the marker (chosen), returning `Err` for nested values so the last-writer-wins fallback runs (drops one side's edits), or a typed `FmValue` with typed Automerge scalars (much larger).

## Risks & edge cases
- Rollback: revert the commits. Files written with the new quoting are valid YAML that the old code reads.
- Mixed versions: a peer with the old binary can still write bad text; `ddb reindex` names such files (repair is out of scope).
- Frontmatter keys and the `date` line are written without quoting, as today. Not in scope.
- A plain string such as `--- example` gets quotes under rule 3 (the PRD mandates the standalone probe); the value is unchanged.
- Likely next changes: a typed merge of extras (would replace `YAML_MARKER` with a typed variant; the marker is private to one file), the same quoting for keys.
- Cost: one small YAML parse per written title, tag and type. Input size is bounded by the frontmatter itself.

## Test strategy outline
- Unit, parser: for each text of the PRD list, build a `ParsedDoogat` with it as title, tag and type, `serialize`, parse back, compare. Also assert `true`, `123`, `2026-01-01` stay unquoted.
- Unit, merge: both sides edit different fields while the title is `- minus`; assert the merged YAML parses and holds both edits. Null and number fields stay null and number.
- `cargo test -p ddb-core --test crdt_determinism`.
- E2E: SQL `UPDATE` to a title starting with `"`, reindex, read. Two-node sync (a separate test fn, so the SQL failure cannot mask it): seed the document as a file with `title: "- minus"` already quoted; both nodes change the same field and each also changes its own second field; after sync both second changes are present. The old last-writer-wins fallback always drops one.

## Review log
- U+FFFE/U+FFFF, empty title/type and tag `null` findings applied; the `fm_crdt_bytes` marker is write-only (checked).
dispatch 1 (claude): cardinal-sin 0, blocker 1, non-blocker 3, question 1
- dispatch 2 `--- example` finding rejected: the PRD Must-have fixes the standalone probe; the effect is added quotes, not a changed value.
dispatch 2 (codex): cardinal-sin 0, blocker 3, non-blocker 1, question 1
- dispatch 3 blocker (quoting-only difference in title/tags read as an edit) fixed by the text-field rule; pinned by `merge_ignores_quoting_in_text_fields`, not re-reviewed (dispatch ceiling). Its question (code not written yet) is expected.
dispatch 3 (codex): cardinal-sin 0, blocker 1, non-blocker 0, question 1
