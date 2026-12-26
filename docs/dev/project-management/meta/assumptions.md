# Assumption ledger: PRD 00175

## 1: Core: contract-routed service read and delete with warnings

- The commit message contract covers the text before the `HLC:` trailer that the repo appends.
- `BROKEN_BACKLINK` warnings are in the order of `broken_backlinks`; the order of the entries is not specified.
- When nothing was skipped, `read` and a clean `delete` give an empty warnings list.
- A cascade delete calls `mirror_remove_doogat` once for each deleted id, children included (checked against `delete_doogat`).
- The contract does not say whether a cascade-deleted child counts as a broken backlink. No test asserts it.
- `read` repeats the four-line body of `get_doogat_parsed`; the old method does not delegate to it.
- A failed `lookup_updated_at` in `read` gives `updated_at: None`, as in the design sample.
