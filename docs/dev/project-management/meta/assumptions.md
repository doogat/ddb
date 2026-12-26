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

## 6: Conformance: REST driver and normalized read and delete outcomes

- The parity test found that GraphQL gave `""` for the type of an untyped doogat. The resolver now gives null, the same as REST (5a52c29). `Doogat.date` still gives `""` when it is absent.
- The drivers treat an unexpected 2xx status, a missing key or a missing warnings list as an `Err` with the code `CONTRACT_BREAK`. A non-JSON error body is `SetupFailed`.
- REST list results have no warnings, because that envelope has no `warnings` field.
- For an unknown id only GraphQL and REST must agree on `NOT_FOUND`. The CLI has text errors, so its driver code is `CLI_ERROR`.
- The REST driver maps `tag` and exactly one `types` entry of a search. Any other list length is `Unsupported`.

## 7: E2E: read shape and delete warning scenarios across transports

- The order of broken backlinks and warnings is not part of the contract. The tests sort both lists.
- For GraphQL and REST broken-backlink warnings the tests check the code, the message and the number of warnings, not extra fields.

## 8: Docs: read and delete contract shapes and migration guidance

- The migration section in building-apps.md has the id D-15.
- The Swift examples use the generated names but were not compiled.
- Older stale text stays (outside this task): the `StepOp` list in conformance-harness.md, the search DTO and FFI CRUD text of I7 in invariants.md, D-05 and D-06 in building-apps.md, the update-warnings line in server.md, the GraphQL warning-forwarding line in app-contract.md.

## 9: Walkthrough: delete surfaces broken-backlink warnings

- The last block moves the demo directory to a new name in /tmp, because the command guard refuses a recursive delete. Each run leaves one small directory there.
- A run that stops midway leaves /tmp/ddb-wt-00175. Move it before the next run.

## 10: Rework: broken backlinks of a delete

- A link counts by path only when it is exactly the repo path.
- The existing warning text also applies when the link points to a removed CASCADE descendant.
- Broken backlinks are sorted by source id.

## 11: Rework: empty-string GraphQL type

- Only the exact string "" means "no type" in the GraphQL conformance driver, for the single read only.
- server.md "SearchHit.type is null for untyped doogats" predates this PRD and stays.
