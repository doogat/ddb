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

## 3: Keep added constraints safe inside transactions

- An ADD UNIQUE that fails, or whose constraint already exists, does not arm the table guard.
- A refused statement leaves the transaction open.
- When two active added constraints hold a column, dropping one of them keeps the column guard.
- A constraint that is added, dropped and added again in one transaction is checked twice at COMMIT. The result is the same.
- The test for a committed constraint that is dropped and added again depends on an existing defect: an UPDATE that the live index refuses leaves its write in the buffer. The defect is in the batch deferred file. A fix of it must revise `committed_constraint_that_is_dropped_and_added_again_is_guarded_and_checked`.
- No test covers the order change in `update_typedef` (index before buffer): no public SQL statement was found that makes the index step fail.

## 4: Add CLI smoke for raw ADD UNIQUE rejection

- The test uses table `smokeadduq` and column `name`. It also asserts that a third duplicate insert succeeds after the failed add.

## 5: Run the index-evolution fixtures on REST

- The three create steps share the title `Dup probe`. Only `ie_label` is under the constraint.
- The two "all steps succeed" tests, one for each driver, are now one loop over three drivers.
- The CLI check matches the full text `UNIQUE constraint failed: ie_widget.ie_label`. No mutation check was run.
- The fixture no longer inserts the duplicate through SQL (the PRD asks for this change).

## 6: Document the raw unique statements and the guarantee

- The statement that a plan which adds a constraint and drops one of its columns fails at the drop rests on the design doc (operation order), not on a test.
