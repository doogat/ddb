# Assumption ledger: PRD 00175

## 1: Core: contract-routed service read and delete with warnings

- The commit message contract covers the text before the `HLC:` trailer that the repo appends.
- `BROKEN_BACKLINK` warnings are in the order of `broken_backlinks`; the order of the entries is not specified.
- When nothing was skipped, `read` and a clean `delete` give an empty warnings list.
- A cascade delete calls `mirror_remove_doogat` once for each deleted id, children included (checked against `delete_doogat`).
- The contract does not say whether a cascade-deleted child counts as a broken backlink. No test asserts it.
- `read` repeats the four-line body of `get_doogat_parsed`; the old method does not delegate to it.
- A failed `lookup_updated_at` in `read` gives `updated_at: None`, as in the design sample.

## 2: FFI: read and delete result records with warnings

- The order of `broken_backlinks` from the driver is not specified. The tests compare a sorted set and require that the warnings follow the same order.
- A malformed file that an explicit `reindex()` already saw gives no warning on the next read. One malformed file gives exactly one reindex warning.
- The CASCADE test does not check `broken_backlinks`, `warnings` or the commit message, because the requirements do not say what a cascaded child does to them.
- `svc.read` returns an error for a malformed file. The old raw read returned its text. A test pins the error on FFI.
