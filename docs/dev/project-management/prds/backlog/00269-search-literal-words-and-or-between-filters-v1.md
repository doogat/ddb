---
catchup: force
default_model: opus
model_tier_rationale: invented contract - filters inside OR and parentheses become part of the search plan, and the SQL for them is new
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# Search for literal words and allow OR between filters

Source: jink product check of 2026-12-28 (findings 5 and 16, section "Causes in ddb"), reproduced on 2026-12-28 with the binary of commit 47ca278. No discovery document: the reproduction states the problem and the evidence.
Scope: repo

## Problem

Two faults in one compiler, `ddb-core/src/search_query.rs`.

First, `fts_serialize` (`ddb-core/src/search_query.rs:346`) puts quotes around a word only when it contains a space. FTS5 reads the punctuation of all other words as syntax. The searches `node.js`, `C++` and `how-to` return "invalid search query", although documents with these words exist. Quotes of the user do not help, because the tokenizer removes them: `"node.js"` gives the same error. The search `https://example.com/a` becomes a filter on a field named `https` and finds nothing.

Second, `compile_search_plan` (`ddb-core/src/search_query.rs:462`) extracts filters only from the top level. A filter inside `OR` or parentheses goes to FTS5 as its bare value. The search `state=open OR state=zzz` returned a document with the title "open door" and the state "closed": a wrong hit. The search `state=open OR state=in-work` fails, while each filter alone works.

A filter also matches a part of a value (`docs/src/technical/indexer.md:381`), and a text search matches whole words, so correct hits are missed too.

## Solution

Quote each word that FTS5 would not read as one plain word. Keep the filters that stand inside `OR`, `NOT` or parentheses as filters, and evaluate that part of the query as a condition in SQL.

## Requirements

### Must have
- A word goes to FTS5 without quotes only when it has letters, digits and `_` only, with at most one `*` at its end, and is not `and`, `or` or `not`. All other words go in double quotes. The prefix search `rust*` works as today.
- A word with no letter and no digit is ignored when the query has other terms. Alone it stays an invalid query, as today.
- Text with `://` directly after a word is one search word, not a filter. `url=https://example.com` stays a filter.
- A filter has the same meaning at each place in the query: `tag=` is an exact match, and each other field is a part match. `OR`, `AND`, `NOT` and parentheses combine filters and words in any mix.
- A query with no filter inside `OR`, `NOT` or parentheses keeps its hits, its ranking and its snippets.
- When the top level has a word, that word gives the ranking. Without one, the order is by title, as for a query with filters only.
- `total_count` counts the same documents as the hits.
- `NOT` over a filter that is not `tag` stays an error at each place, as at the top level today.
- Each value and each FTS5 text is a bound parameter; each identifier is escaped.
- The search guide states the real syntax. Its sentence "FTS5's full query syntax is available" (`docs/src/guide/search.md:13`) is wrong today.

### Nice to have
- None.

### Out of scope
- FTS5 syntax that the documentation does not list: the operators NEAR and `^`, and column filters.
- The `where` argument of the API. It has no `OR`, and this PRD adds none.

### Transport impact
The CLI `search` command, GraphQL `search`, REST search and FFI search use the same function, so all four change together: queries that failed now return hits, and `OR` between filters returns the correct hits. PgWire and NoSQL HTTP have no such search. No request, response or error shape changes. Conformance: the e2e scenario runs the same queries through the CLI and through GraphQL. `normalize` gives a web address as one word now, so the `queryNormalized` text of such a query changes; the CHANGELOG names it.

## Implementation

### Module: query compiler
- **Location**: `ddb-core/src/search_query.rs`
- **Responsibility**: the rule for quotes; the tokens of a web address; the part of the query that holds nested filters, kept as an expression in the plan
- **Exports**: `SearchPlan`, `compile_search_plan`, `validate_and_compile`, `to_fts_query`, `normalize`
- **New symbols**: `filter_exprs`, `words_with_punctuation_are_quoted`, `filters_inside_or_stay_filters`

### Module: search SQL
- **Location**: `ddb-core/src/indexer/search/mod.rs`, `ddb-core/src/indexer/filter.rs`, `ddb-core/src/indexer/tests/mod.rs`
- **Responsibility**: one SQL condition for each kept expression, used by the hits and by the count. A word in it is a subquery on `_ddb_fts`; a filter in it uses the same clause as at the top level. `build_negation_plan` (`ddb-core/src/indexer/filter.rs:39`) parses the FTS5 text a second time; the quotes must survive that.
- **Exports**: unchanged search functions
- **New symbols**: `search_finds_words_with_punctuation`, `search_or_between_filters_returns_only_matching_rows`

### Module: proof and docs
- **Location**: `tests/e2e/smoke_search.rs`, `docs/src/guide/search.md`, `docs/src/technical/indexer.md`, `CHANGELOG.md`
- **Responsibility**: a scenario through CLI and GraphQL; the documented syntax
- **Exports**: none
- **New symbols**: `smoke_search_literal_words_and_filter_or`

### Dependencies
- query compiler: No dependencies (foundation)
- search SQL: Depends on [query compiler]
- proof and docs: Depends on [search SQL]

## Tasks

### Phase 0: Foundation
- [ ] Quote words with punctuation, and read a web address as one word - Acceptance: `words_with_punctuation_are_quoted` and `search_finds_words_with_punctuation` fail on the old code. The second finds a document for each of `node.js`, `"node.js"`, `C++`, `how-to`, `https://example.com/a`, `guide = node`, `rust*` and `node.js NOT how-to`. The present tests of `to_fts_query` pass without a change.

### Phase 1: Core
- [ ] Keep nested filters in the plan and evaluate them in SQL (depends on: Phase 0) - Acceptance: `search_or_between_filters_returns_only_matching_rows` fails on the old code. It covers `state=open OR state=in-work`, `state=open OR state=zzz` with a decoy title "open door", `(state=open OR tag=x) apple`, `apple OR state=closed` and `NOT (tag=x OR tag=y)`, and for each query `total_count` equals the number of hits over all pages. The test `compile_or_of_field_equals_not_decomposed` pins the fault, and `filters_inside_or_stay_filters` replaces it.

### Phase 2: Integration
- [ ] Add the e2e scenario, correct the two documentation pages, add the CHANGELOG entry under `Fixed` (depends on: Phase 1) - Acceptance: the scenario gets the same IDs from the CLI and from GraphQL; the search guide lists filters, `OR` between filters and the prefix `*`, and no longer promises the full FTS5 syntax.

## Success Criteria

- The word tests, the filter tests and the e2e scenario fail on the code before this PRD and pass after it.
- `cargo build`, `cargo clippy --workspace --all-targets`, `cargo test-ci` and `cargo test -p ddb-core --test property_tests` pass.
