# Assumption ledger: PRD 00252

## 1: Write failing unique_together regression tests

- Failure record on the old code: tests (1) and (3) got a silent success (no `code` column on the live table, so the check was skipped). Test (4) read the old `b` in both directions. The commit-time test committed the duplicate. Four tests were ignored until the fix.
- Test (2): the premise is false. Existing rows hold NULL in a new defaulted column, so the apply succeeds. The test asserts that, and that a second later row with the default is rejected.
- `raw_add_unique_reports_unique_violation` and `raw_drop_unique_lifts_enforcement` pass on the old code. They pin the raw statements.
- Test (3) uses the frontmatter-only duplicate as its failing case.
- Test (1) commits its files with raw git. Whether a service write path can store an undeclared key was not proven.

## 2: Check ADD UNIQUE against effective document values

- `apply_schema` keeps its `SCHEMA_APPLY_PARTIAL` wrapper around the `UNIQUE_VIOLATION` message.
- One document of the type that does not parse makes ADD UNIQUE fail with that parse error.
- A tuple column that the schema does not yield (for example `type`) is rejected before any document is read.
- A failed add leaves the transaction open. Its other writes can still commit.
- Reference columns are compared by plain id.
- Benchmark (debug build, 1,000 documents): ADD UNIQUE with rebuild 1.45 s. After two chained renames in one transaction: add 52 ms, renames 1.22 s, commit 1.62 s, total 2.89 s.
