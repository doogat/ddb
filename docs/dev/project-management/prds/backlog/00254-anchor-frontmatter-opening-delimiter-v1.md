---
design: skip
default_model: sonnet
model_tier_rationale: two expressions, given as exact text; each rule has a named test; the one existing test that changes is named, and trial runs found no other test that depends on the old rules
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Anchor the Frontmatter Delimiters

Source: `docs/dev/project-management/intake/processed/00254-anchor-frontmatter-opening-delimiter/discovery.md`; the closing delimiter was added on 2026-12-28 from the jink product check (finding 3, section "Causes in ddb"), reproduced with the binary of commit 47ca278.
Scope: repo

## Overview

### Problem Statement
`find_frontmatter` takes the first `---` line anywhere in a file as the start of the frontmatter block and the next `---` line as its end (`ddb-core/src/parser/zones.rs:93-107`). For a file that has no frontmatter but has two horizontal rules in its text, this is wrong in two places:

- **Parse.** `split_zones` reads the text between the two rules as YAML, and the lines before the first rule belong to no zone (`ddb-core/src/parser/zones.rs:40-91`). The same holds for a file that has text before a real frontmatter block: the parser ignores that text, and the next rewrite of the file loses it without a message.
- **Sync.** `fold_one_loser` asks `has_frontmatter` whether a collision loser has a block (`ddb-core/src/git_ops/merge.rs:209-224`). For a loser with two rules the answer is yes, so the loser takes the rewrite branch. The merge then stops on each retry when the text between the rules is not a YAML map, and the loser loses each line before the first rule when it is.

Done PRD 00204 pinned the predicate with the test `has_frontmatter_counts_paired_horizontal_rules_as_a_block` (`ddb-core/src/parser/tests.rs:1050-1054`) and deferred the repair to its own PRD, because the repair changes how each doogat is parsed. The sync docs name it as a known residual (`has_frontmatter`, `docs/src/technical/sync.md:123`). The maintainer decided on 2026-12-13 to repair this case only: a loser whose block is not valid YAML stays a loud stop.

The closing delimiter has a fault of its own: the function compares each line after `trim()`, so an indented `---` closes the block (`ddb-core/src/parser/zones.rs:100-104`).

ddb writes such a line itself. A text value of several lines, one of them `---`, becomes a YAML block with indented lines. Measured with SQL on a `VARCHAR(200)` column: `UPDATE item SET note = 'one<newline>---<newline>two'` reports one row, and the row then reads `note` as `one` and each field after it as NULL. The next `UPDATE` of another field writes this loss into the file: the rest of the value and the lost fields move into the body. No message appears.

### Target Users
Users who keep hand-written Markdown files in a ddb repository, and each app that syncs such a repository between devices.

### Success Metrics
- A text with two horizontal rules and no leading `---` has no frontmatter block. The test `has_frontmatter_rejects_horizontal_rules_without_a_leading_delimiter` passes.
- A sync over an add-add collision whose loser has two horizontal rules and no frontmatter ends in one round with the loser unchanged at its new path. The two e2e tests named in Phase 1 pass.
- A file with text before its `---` is a parse error, not a silent loss. The test `split_zones_rejects_text_before_the_opening_delimiter` passes.
- A value that holds a line with only `---` survives a write, a read and an edit of another field, with each field after it. The tests `value_with_a_delimiter_line_reads_back_unchanged` and `integration_value_with_a_delimiter_line_survives_an_edit` pass.

## Functional Decomposition

### Capability: Frontmatter detection
One rule decides whether a file has a frontmatter block, for the parser and for the predicate.

#### Feature: Anchored opening delimiter
- **Description**: The opening `---` is accepted only on the first non-blank line of the file.
- **Inputs**: the lines of a file.
- **Outputs**: the positions of the opening and the closing delimiter, or the parse error `no frontmatter opening ---`.
- **Behavior**: In `find_frontmatter`, the expression that finds the opening line becomes exactly:

  ```rust
  let first = lines
      .iter()
      .position(|l| !l.trim().is_empty())
      .filter(|&i| lines[i].trim() == "---")
      .ok_or_else(|| DoogatError::Parse("no frontmatter opening ---".into()))?;
  ```

  A line is blank when it is empty after `trim()`. The closing delimiter is the feature "Closing delimiter at the start of a line". `split_zones`, `rewrite_id_field` and `has_frontmatter` call `find_frontmatter` and need no edit of their own, so the parser and the predicate cannot differ. Three comments change with the rule: the doc comment of `find_frontmatter` says that the opening delimiter must be the first non-blank line; the doc comment of `has_frontmatter` loses its last sentence (the one that starts with "A body with two") and says that horizontal rules in a body do not count; the comment above the call in `split_zones` no longer says "first `---` pair".

#### Feature: Closing delimiter at the start of a line
- **Description**: The closing `---` is accepted only without indentation.
- **Inputs**: the lines after the opening delimiter.
- **Outputs**: the position of the closing delimiter, or the parse error `no frontmatter closing ---`.
- **Behavior**: In the expression that finds the closing line, the comparison becomes `l.trim_end() == "---"`. Spaces after the three hyphens stay allowed. An indented `---` belongs to the YAML text. The search for the reference section (`find_separators_after`) does not change.

#### Feature: Collision loser with horizontal rules
- **Description**: A collision loser with two horizontal rules and no leading `---` is kept unchanged.
- **Inputs**: an add-add collision whose loser has no frontmatter block by the new rule.
- **Outputs**: one merge commit; the loser at its derived path with its bytes unchanged; one entry in `collision_losers_kept_verbatim`.
- **Behavior**: No code change in `ddb-core/src/git_ops/merge.rs`: `keep_verbatim` follows `has_frontmatter`. A loser whose first non-blank line is `---` and whose block is not valid YAML still stops the merge, as the test `has_frontmatter_accepts_well_formed_block` pins for the predicate.

### Capability: Contract documentation
#### Feature: Docs and changelog
- **Description**: The docs state the new rule and the changelog names the behavior change.
- **Inputs**: none.
- **Outputs**: `docs/src/technical/parser.md`, `docs/src/technical/sync.md`, `CHANGELOG.md`.
- **Behavior**: In `docs/src/technical/parser.md`, step 1 of the algorithm of `split_zones` says: the opening `---` must be the first non-blank line, and the next `---` line without indentation closes the block. The list "Edge Cases" gets three entries: text before the block is a parse error, horizontal rules in a file with no block do not make a block, and an indented `---` inside a YAML value does not close the block. In `docs/src/technical/sync.md`, the sentence that starts with "Known residual" is replaced: a loser with horizontal rules and no leading `---` is kept verbatim; the residual that stays is a loser with no frontmatter whose first non-blank line is a horizontal rule and that has a second rule. `CHANGELOG.md` gets one entry under `Changed` with the scope `parser` (the block must start on the first non-blank line, and its closing `---` must not be indented; a file that breaks a rule is now skipped with a warning, and the repair is to move the block to the top or to remove the indentation), one entry under `Fixed` with the scope `parser` (a text value with a line that holds only `---` no longer loses its end and the fields after it) and one entry under `Fixed` with the scope `sync` (a collision loser with two horizontal rules no longer stops the sync and no longer loses lines).

## Structural Decomposition

### Repository Structure

```
ddb-core/src/parser/zones.rs       # Maps to: Anchored opening delimiter, Closing delimiter at the start of a line
ddb-core/src/parser/tests.rs       # Maps to: Anchored opening delimiter, Closing delimiter at the start of a line (unit tests)
tests/e2e/collision.rs             # Maps to: Collision loser with horizontal rules (e2e tests)
tests/e2e/main.rs                  # Maps to: Closing delimiter at the start of a line (module entry)
tests/e2e/integration_delimiter_in_value.rs  # Maps to: Closing delimiter at the start of a line (e2e test)
docs/src/technical/parser.md       # Maps to: Docs and changelog
docs/src/technical/sync.md         # Maps to: Docs and changelog
CHANGELOG.md                       # Maps to: Docs and changelog
```

### Module: parser zones
- **Maps to capability**: Frontmatter detection
- **Location**: `ddb-core/src/parser/zones.rs`, `ddb-core/src/parser/tests.rs`
- **Responsibility**: find the frontmatter block with the anchored rule; pin the rule with unit tests.
- **Exports**: `split_zones` and `has_frontmatter` (signatures unchanged).
- **New symbols**: `has_frontmatter_rejects_horizontal_rules_without_a_leading_delimiter`, `has_frontmatter_accepts_blank_lines_before_the_opening_delimiter`, `split_zones_rejects_text_before_the_opening_delimiter`, `value_with_a_delimiter_line_reads_back_unchanged`

### Module: value e2e
- **Maps to capability**: Frontmatter detection
- **Location**: `tests/e2e/main.rs`, `tests/e2e/integration_delimiter_in_value.rs`
- **Responsibility**: prove through SQL that a value with a `---` line survives an edit of another field.
- **Exports**: none.
- **New symbols**: `integration_value_with_a_delimiter_line_survives_an_edit`

### Module: collision e2e
- **Maps to capability**: Frontmatter detection
- **Location**: `tests/e2e/collision.rs`
- **Responsibility**: prove through `ddb sync` that a loser with two horizontal rules is kept verbatim and that the sync converges.
- **Exports**: none.
- **New symbols**: `assert_loser_kept_verbatim`, `add_add_collision_with_two_rule_loser_converges_in_one_sync`, `two_rule_loser_with_yaml_between_the_rules_keeps_each_line`

### Module: docs
- **Maps to capability**: Contract documentation
- **Location**: `docs/src/technical/parser.md`, `docs/src/technical/sync.md`, `CHANGELOG.md`
- **Responsibility**: state the rule, the residual and the behavior change.
- **Exports**: none.

## Dependency Graph

### Foundation Layer (Phase 0)
No dependencies - built first.

- **parser zones**: the anchored rules and their unit tests.

### Core Layer (Phase 1)
- **collision e2e**: Depends on [parser zones]
- **value e2e**: Depends on [parser zones]

### Integration Layer (Phase 2)
- **docs**: Depends on [parser zones]

## Implementation Phases

### Phase 0: Foundation
**Goal**: The parser and the predicate use the anchored rule.

**Tasks**:
- [ ] In `ddb-core/src/parser/tests.rs`, replace the test `has_frontmatter_counts_paired_horizontal_rules_as_a_block` by `has_frontmatter_rejects_horizontal_rules_without_a_leading_delimiter` (the same input text; the assertion is now that `has_frontmatter` is false; the comment "Pinned, not endorsed" goes). Add `has_frontmatter_accepts_blank_lines_before_the_opening_delimiter` (two empty lines, then a well-formed block: true) and `split_zones_rejects_text_before_the_opening_delimiter` (one line of text, then a well-formed block: the error is a parse error whose message contains `no frontmatter opening`). Run the three tests and record that the first and the third fail against the old code. Then change `find_frontmatter` in `ddb-core/src/parser/zones.rs` to the exact expression of the feature "Anchored opening delimiter", and update the three comments that the feature names (no deps) - Acceptance: `cargo test -p ddb-core --lib parser::tests::has_frontmatter` passes; `cargo test -p ddb-core --lib split_zones_rejects_text_before_the_opening_delimiter` passes; `rg -n "counts_paired_horizontal_rules|Pinned, not endorsed|deferred to a follow-up" ddb-core/src/parser` finds nothing; no other test of `ddb-core/src/parser/tests.rs` changes.
- [ ] In `ddb-core/src/parser/tests.rs`, add `value_with_a_delimiter_line_reads_back_unchanged`: serialize a document whose extra field `note` holds three lines, the second one `---`, and which has a field `state` after it; parse the result; both fields and the body are unchanged. Record that it fails against the old code. Then change the closing comparison in `find_frontmatter` as the feature "Closing delimiter at the start of a line" says (depends on: the task before it) - Acceptance: `cargo test -p ddb-core --lib value_with_a_delimiter_line_reads_back_unchanged` passes; no other test changes.

**Exit Criteria**: `cargo test -p ddb-core --lib parser::` passes.

### Phase 1: Core
**Goal**: The sync behavior is proven through the CLI.

**Tasks**:
- [ ] In `tests/e2e/collision.rs`, move the statements of `add_add_collision_with_frontmatterless_loser_converges_in_one_sync` that come after its `loser` binding into a helper `assert_loser_kept_verbatim(id, loser)`, and call the helper from that test; each assertion stays as it is. Add `add_add_collision_with_two_rule_loser_converges_in_one_sync` (the loser is a heading line that starts with `#`, then a horizontal rule, a line of text that is not a YAML map, a second rule, and one more line) and `two_rule_loser_with_yaml_between_the_rules_keeps_each_line` (the same shape, with the line `key: value` between the rules). Both call the helper. The loser must start with `#`: the helper `frontmatterless_collision` relies on `#` sorting below `---` to make this side the loser (depends on: Phase 0) - Acceptance: after `cargo build -p ddb-cli`, `cargo test -p ddb-e2e collision` passes with both new tests; the task notes record that both new tests fail when the expression of Phase 0 is put back for one run (the first on `ddb sync failed`, the second on the loser bytes).
- [ ] Add `integration_value_with_a_delimiter_line_survives_an_edit` in `tests/e2e/integration_delimiter_in_value.rs` and its module line in `tests/e2e/main.rs`: a type with the columns `note VARCHAR(200)` and `state VARCHAR(20)`; an `UPDATE` sets `note` to three lines, the second one `---`; a second `UPDATE` sets `state`; after a reindex `SELECT` returns both values unchanged (depends on: Phase 0) - Acceptance: after `cargo build -p ddb-cli`, `cargo test -p ddb-e2e integration_value_with_a_delimiter_line` passes; the task notes record that it fails with the old closing comparison.

**Exit Criteria**: The three kept-verbatim tests of `tests/e2e/collision.rs` pass.

### Phase 2: Integration
**Goal**: The rule and the behavior change are documented.

**Tasks**:
- [ ] Update `docs/src/technical/parser.md`, `docs/src/technical/sync.md` and `CHANGELOG.md` as the feature "Docs and changelog" says (depends on: Phase 0) - Acceptance: `rg -n "first non-blank line" docs/src/technical/parser.md docs/src/technical/sync.md` finds a line in each file; `rg -n "tracked as its own follow-up" docs/src/technical/sync.md` finds nothing; `rg -n "\*\*parser\*\*.*first non-blank line" CHANGELOG.md` finds the entry; `cd docs && mdbook build` succeeds.

**Exit Criteria**: `cargo build`, `cargo clippy --workspace --all-targets` and `cargo test-ci` pass; `cargo test -p ddb-e2e` passes (this PRD replaces a code path); `master` is pushed. No walkthrough: the PRD adds no command and no endpoint; the three e2e tests are the proof.

## Test Strategy

### Critical Scenarios
- **Happy path**: a file that starts with `---` → Expected: it parses as before.
- **Happy path**: a file with empty lines before the opening `---` → Expected: it parses as before.
- **Edge case**: a body with two horizontal rules after a real block → Expected: the body keeps both rules (the test `thematic_break_not_reference_boundary` and its neighbors stay green).
- **Edge case**: a frontmatter value with a line that holds only `---` → Expected: the value and each field after it read back unchanged, also after an edit of another field.
- **Edge case**: a collision loser with two horizontal rules and no block → Expected: kept verbatim; the sync converges in one round.
- **Error case**: a file with text before its block → Expected: the parse error `no frontmatter opening ---`; batch paths skip the file with a warning.
- **Error case**: a collision loser whose first non-blank line is `---` and whose block is not valid YAML → Expected: the merge still stops.

## Risks

- **A file with text before its frontmatter block stops being indexed**: today it parses and that text is ignored. After the change, read, list and index paths skip the file with the malformed-file warning, and `ddb reindex --strict` fails on it. Mitigation: the `Changed` entry gives the repair; ddb itself writes `---` as the first line of each file (`serialize`, `ddb-core/src/parser/mod.rs:26-27`), so only a file written by hand or by another tool can be affected.
- **A test or a fixture depends on the old rule**: Mitigation: on 2026-12-23 the fast tier (`cargo test-ci`) and the e2e suite ran once with the new expression in place. The only failure was `has_frontmatter_counts_paired_horizontal_rules_as_a_block`, which Phase 0 replaces.
- **A file whose closing `---` is indented stops being indexed, or its block ends at a later `---`**: ddb writes the delimiter without indentation, so only a file written by hand or by another tool can be affected. Mitigation: the `Changed` entry gives the repair. On 2026-12-28 a trial of the closing rule passed 1036 unit tests of ddb-core (parser, merge, git, sync, schema, index, service) and the property, sync and merge tests in `ddb-core/tests/`; the e2e suite did not run with it.
- **A file that starts with a horizontal rule and has no block**: it still looks like a block when it has a second rule. Mitigation: out of scope by the maintainer decision; `docs/src/technical/sync.md` names it as the residual.

## Transport Impact

- **CLI, GraphQL, REST, PgWire, FFI, NoSQL HTTP**: one rule for each, because each read, list and index path parses through `split_zones`. No request shape and no response shape changes. A file with text before its block is reported by the malformed-file warning that each interface has today.
- **Sync (CLI `ddb sync`, the GraphQL `sync` mutation, bundle import)**: a loser with two horizontal rules is reported under the kept-verbatim records that PRD 00204 added. No new member.
- **Cross-interface conformance plan**: the parser unit tests cover the core that each interface shares; the two e2e tests cover the sync path through the CLI. The GraphQL render of the same record is covered by `graphql_sync_reports_the_same_kept_verbatim_record_as_the_cli`.
- **Errors, setup, performance, release**: no new error code and no new error text. No setup change. The cost is one scan for the first non-blank line. Release note: the `Changed` and the `Fixed` entry.
