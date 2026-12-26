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

## 3: CLI: read, get and delete render the contract output

- The order of several `BROKEN_BACKLINK` lines is not specified. The test sorts them.
- `ddb read` and `ddb get` print the content committed at HEAD, not an uncommitted edit of the file.
- "Clean deletes print no warnings" means that stderr has no `warning: ` line.
- `ddb delete` of a malformed doogat gives the core not-found error, because the file is not in the index. This was already so for `read` and `get` of a raw-git malformed file.

## 4: Server: delete returns DeleteResult on the actor, GraphQL and REST

- A delete of an unknown id gives `DoogatError::NotFound` with the id in the message.
- Every delete commit has exactly one HLC trailer after the subject.
- Only the path in the `REINDEX_SKIPPED_FILES` message is specified. The tests check the code and the path.
- A delete that fails after a freshness check returns only the error. The reindex warnings of that check are not reported.
- The e2e selection sets request only `sourceId`, except the conformance driver, which requests both fields.

## 5: Server: contract reads on the read pool, GraphQL and REST

- REST omits empty `frontmatter` and `references` maps and returns numbers as floats.
- GraphQL gives `""` for an absent `date` and null for `created_at` on a single read.
- A CRLF body is parsed with LF, while `raw_content` keeps CRLF.
- Pooled reads never have warnings today, so no test shows that a non-empty warning list is forwarded.
