# Assumptions ledger

## Task 1 - Engine: SET TITLE TEMPLATE accepts a doubled quote

- Tess: unpaired-quote and empty-literal cases must error and leave the stored template unchanged (from the design doc, not the acceptance criteria).
- Tess: a literal made only of doubled quotes (`''''`) stores a single `'`.

## Task 2 - Engine: second RENAME COLUMN keeps the first rename's values

- Tess: one frontmatter plus one body rename covers the frontmatter requirement; row files are at `ddb/{id}.md`.

## Task 3 - Schema diff: SetTitleTemplate and DropTitleTemplate ops

- Tess: only `'` is escaped in the rendered template; "stable groups" keeps declared type order inside each group.
- Tess: a rename whose target already exists is not valid and drops no template.
- Untested: the position of a plain drop (no rename) among other ops, and an empty-string template.

## Task 4 - Desired schema: null title_template is absent

- Ivan: the rejection is a `DoogatError::SqlEngine` naming the type; `""` stays a string, not absent.

## Task 5 - Convergence tests

- Ivan: the drop applies pass `allow_destructive: true`, so that test does not pin whether the drop is destructive.

## Task 7 - Docs

- Ivan: `drop_title_template` documented as not destructive (checked against plan.rs by the orchestrator).

## Verification notes

- e2e: 642 passed, 1 failed (`integration_58_b`, connection reset), 2 ignored; the failed test passed alone.
- Review LOW, not fixed: duplicated two-row setup in schema_apply tests; `diff()` could move the rename/template block to a helper.

## Review cycle 1 rework (tasks 8-11)

- Tess: a template of only line breaks trims to `""`; tabs are kept like spaces; "trim" removes only `\n` and `\r`, so `"x\n "` is rejected.
- Tess: a one-line template that contains `---` among other text is accepted; a bare `---` template is untested.
- Verification: gate 2242 passed, 0 failed (9b4b8c6); e2e 641 passed, 2 failed with connection refused, 2 ignored; both passed on rerun.
- Review LOW, not fixed: `SchemaDoc::from_yaml` is still over 50 lines.
- The per-task reviewer ran as a native subagent: `sonnet-run.sh` cannot refresh OAuth in the sandbox.
