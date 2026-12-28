# Assumption ledger: PRD 00268

## 1: Quote frontmatter text that YAML misreads

- Tests did not assert how an empty tag parses back, only the bytes written.
- The implementor did not inspect the merge callers of yaml_quote (outside its file list).
