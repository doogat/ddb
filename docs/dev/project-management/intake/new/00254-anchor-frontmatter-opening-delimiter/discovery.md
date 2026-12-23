# Discovery: Anchor the frontmatter opening delimiter to the first non-blank line

## Classification
Depth: standard | Date: 2026-12-23

Source: `idea.md` beside this file.

## Problem
The parser takes the first `---` line anywhere in a file as the start of the frontmatter block, and the next `---` line as its end (`find_frontmatter`, `ddb-core/src/parser/zones.rs`). Two things go wrong for a file that has no frontmatter but has two horizontal rules in its text. First, the text between the rules is read as YAML and the text before the first rule belongs to no zone, so a rewrite of the file loses it. Second, in a sync collision such a file is treated as a file with frontmatter (`has_frontmatter`, used by `fold_one_loser` in `ddb-core/src/git_ops/merge.rs`): the merge stops on each retry when the text between the rules is not a YAML map, and it loses the lines before the first rule when it is. Done PRD 00204 pinned this with the test `has_frontmatter_counts_paired_horizontal_rules_as_a_block` and deferred the repair, because it changes how each doogat is parsed.

## Requirements

### Must have
- The opening delimiter is accepted only on the first non-blank line of the file. A line is blank when it is empty after `trim()`. If that line is not `---`, the file has no frontmatter block and the parser returns its present error "no frontmatter opening ---".
- The closing delimiter is the next `---` line after the opening one, as today.
- The parser and the predicate use the same function, as today, so they cannot differ.
- A collision loser with two horizontal rules and no leading `---` is kept unchanged at its derived path, the merge commits, and the sync report lists it under `collision_losers_kept_verbatim`.
- A collision loser whose first non-blank line is `---` and whose block is not valid YAML still stops the merge (maintainer decision 2026-12-13).
- The docs (`docs/src/technical/parser.md`, `docs/src/technical/sync.md`) state the new rule, and `CHANGELOG.md` gets a `Changed` entry.

### Out of scope
- A file that starts with a byte order mark. It is a parse error before and after this change.
- A file with no frontmatter whose first non-blank line is a horizontal rule and that has a second rule. It still looks like a block. If the text between the rules is not valid YAML, the file is a parse error and a collision loser of this shape still stops the merge.
- Tracking of fenced code blocks for the opening delimiter. The first non-blank line cannot be inside a fence.
- A repair or a migration of files that have text before the frontmatter block.

## Constraints
- One bad file never fails the batch (invariant I5): a file that no longer parses is skipped with the malformed-file warning on read, list and index paths, and `ddb reindex --strict` fails on it.
- ddb writes `---` as the first line of each file that it serializes (`ddb-core/src/parser/mod.rs`), so only files written by hand or by another tool can have text before the block.
- No new error text and no new error code.

## Codebase Context
- **Relevant code**: `ddb-core/src/parser/zones.rs` (`find_frontmatter`, `has_frontmatter`, `split_zones`), `ddb-core/src/git_ops/merge.rs` (`fold_one_loser`), `ddb-core/src/parser/tests.rs` (the four `has_frontmatter_` tests), `ddb-core/src/sync_manager/tests.rs` (`sync_report_lists_every_verbatim_folded_collision_loser`).
- **Conventions**: parser unit tests live in `ddb-core/src/parser/tests.rs`; sync tests with two repositories and a bare remote use `setup_binary_sync_pair` in `ddb-core/src/sync_manager/tests.rs`.
- **Integration points**: the change is one expression in `find_frontmatter`. `split_zones`, `rewrite_id_field` and `has_frontmatter` follow it with no edit of their own, except the doc comment of `has_frontmatter`.
- **Tests that change**: only `has_frontmatter_counts_paired_horizontal_rules_as_a_block` (measured on 2026-12-23 with the new expression in place; Discovery Log, Q4).

## Success Criteria
- `has_frontmatter` is false for a text with two horizontal rules and no leading `---`.
- A file with one or more blank lines before the opening `---` still parses.
- A file with text before the opening `---` is a parse error with the message "no frontmatter opening ---".
- A sync over an add-add collision whose two sides have two horizontal rules and no frontmatter ends in one round, and the next sync has nothing to do.

## Risks
- **A file with text before its frontmatter block stops being indexed**: today it parses and the text before the block is ignored (and lost on the next rewrite). After the change it is skipped with a warning. Mitigation: the `Changed` entry says how to repair such a file (move the block to the top); the warning names the file.
- **A test or a fixture depends on the old rule**: Mitigation: the full fast test tier and the e2e suite ran once with the new expression; the PRD names each test that changes.

## Open Questions
- None.

## Discovery Log

No question was asked. The maintainer decided the rule on 2026-12-13, and done PRD 00204 states it in its section "Deferred work".

### Q1: Where does the opening delimiter have to be?
**Answer** (inferred): on the first non-blank line. Done PRD 00204, "Deferred work": "A fix must anchor the opening delimiter to the first non-blank line in the parser and in the predicate together."

### Q2: What happens to a collision loser whose block is not valid YAML?
**Answer** (maintainer decision 2026-12-13): it stays a loud stop. This PRD covers the horizontal-rule case only.

### Q3: What happens to a file that has text before its frontmatter block?
**Answer** (inferred): it has no frontmatter block by the new rule, so it is a parse error and each batch path skips it with a warning. Today the parser ignores that text and a rewrite loses it without a message, which the guardrail "read paths must not silently drop" forbids.

### Q4: Which existing tests depend on the old rule?
**Answer** (measured 2026-12-23): one. The new expression was put into `find_frontmatter` for one trial run and removed after it. `cargo test-ci --no-fail-fast`: the only failure was `parser::tests::has_frontmatter_counts_paired_horizontal_rules_as_a_block` (ddb-core 1782 passed and 1 failed; ddb-server 333 passed; ddb-cli 47 passed). `cargo test -p ddb-e2e --no-fail-fast`: 639 passed, 0 failed, 2 ignored. So no other test and no fixture has text before its frontmatter block.
