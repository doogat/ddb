# Assumptions ledger

## Task 2 - Document the schema-apply default comparison fix

- Ivan: the behaviour described in the dispatch matches `default_unchanged` as implemented (not re-read by Ivan).
- Ivan: a separate short paragraph after the unsupported-changes list is acceptable.

## Task 3 - Add CLI smoke scenario for quoted string default

- Ivan: the YAML declares `name` as TEXT in zone body and `n` as INTEGER in zone frontmatter, following the other scenarios.
- Ivan: `no changes` is expected on stdout.
