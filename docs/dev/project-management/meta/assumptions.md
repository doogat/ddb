# Assumptions ledger

## Task 2 - Document the schema-apply default comparison fix

- Ivan: the behaviour described in the dispatch matches `default_unchanged` as implemented (not re-read by Ivan).
- Ivan: a separate short paragraph after the unsupported-changes list is acceptable.

## Task 3 - Add CLI smoke scenario for quoted string default

- Ivan: the YAML declares `name` as TEXT in zone body and `n` as INTEGER in zone frontmatter, following the other scenarios.
- Ivan: `no changes` is expected on stdout.

## Task 4 - Report a desired default the engine cannot store (rework)

- Tess: `CURRENT_TIMESTAMPS` and `NOT_CURRENT_TIMESTAMP` are typos that must warn.
- Ivan: the `CURRENT_TIMESTAMP` exception applies only to a column with no stored default.
