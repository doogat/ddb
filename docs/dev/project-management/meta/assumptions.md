# Assumption ledger: PRD 00268

## 1: Quote frontmatter text that YAML misreads

- Tests did not assert how an empty tag parses back, only the bytes written.
- The implementor did not inspect the merge callers of yaml_quote (outside its file list).

## 2: Keep value types across a frontmatter merge

- "Old code" in the acceptance criteria means the code before this PRD (c9cad0d).
- The text-field exception applies to scalar `id`, `title`, `date`, `type` and to `tags` items only.
- A string that serde_yaml cannot parse counts as plain text.
- Where both sides change one field, the tests require convergence only, not a winner.
- Open for review (not run): an empty list is written as `key:`, which reads as null. Older than this PRD; the design says unmarked lists are written as today.
- Open for review (Pat, LOW): in text fields `1.50` against `"1.50"` still counts as an edit (`1.5`).

## 3: Prove the quoting fix through the CLI and document it

- In the sync scenario both nodes change their own second field, as the design says.
- The sync scenario writes the document with plain git, so the old writer cannot fail it early.
- Open (Pat, LOW): the scenario repeats a git spawn-and-assert block.
