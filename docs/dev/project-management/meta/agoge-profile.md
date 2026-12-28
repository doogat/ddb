# Agoge strategy profile: ddb

## Surfaces

`<T>` is the repo root. `<S>` is the lane's scratch root. "Seen" means recon ran it on 2026-12-28 at HEAD `824046cb`, unless another date is given.

Previous report: `docs/dev/project-management/audit-results/agoge-2026-12-25.md` (HEAD `81fa0a63`, 38 findings, not walked). Read its headings before you report. A defect that is already there is "still present" or "fixed since", with its old number, not a new finding. No report of a run against the 2026-12-26 profile is in `audit-results/`, so treat the 00175 and 00252 changes as not yet audited.

### Already tracked: do not report as new

| Old findings | Backlog PRD (not built) |
| --- | --- |
| 1 | 00260 (create under free ids) |
| 2, 12 | 00261 (merge typedefs by column) |
| 3, 16 | 00262 (sync and reindex cost) |
| 6, 7, 9, 15 | 00263 (keep or reject each written field) |
| 11 | 00264 (body column values) |
| 13, 21, 22 | 00265 (column drop and rename) |
| 10 | 00266 (unrequested writes) |

Also tracked: backlog 00253 (FFI value JSON form), 00254 (frontmatter opening delimiter), 00267 (rows under a unique constraint), 00269 (search words and filters); hold 00258 (rebuild drops a duplicate row), 00259 (typed UPDATE writes before the unique index accepts). Deferred items:

- `autopilot/deferred/202612261011-deferred.json`: `CREATE TABLE ... UNIQUE` over existing documents, column-name reuse in a transaction, `(a_b, c)` against `(a, b_c)` index names, typedefs that collide with `DeleteResult`/`BrokenBacklink`.
- `autopilot/deferred/202612281313-deferred.json`: frontmatter **keys** are written raw (`update --set '@x=1'` commits, then the document is "not found"); `date` is still written unquoted. A reproduction of either is useful: cite this file.

### What changed since the last profile (f07d6fb0..824046cb)

1. **PRD 00268, frontmatter quoting** (`parser/yaml_bridge.rs`): a title, tag or type that YAML reads differently is now quoted.
2. **PRD 00268, value types across a conflict merge** (`crdt_resolver/frontmatter.rs`, large change): null, number-like text, nested values, empty list, empty `tags:` and source spelling (`1.10`, `True`).
3. **UNIQUE survives `RENAME COLUMN`** (`sql_engine/ddl/rename.rs`).
4. **Full rebuild reads HEAD first** (`indexer/rebuild.rs`), so a commit that lands during it stays visible.

CHANGELOG `[Unreleased]` has a `Fixed` line for each. Docs changed: `parser.md` (quoting rules), `crdt-resolver.md`. No FFI or server production change.

### Mandatory lane preamble (read first)

Every `ddb` command except `--help`/`--version` starts a detached update check against GitHub, and auto-update is ON by default (`ddb-cli/src/updater.rs`). It can self-replace `<T>/target/debug/ddb`. The user has real config in `~/.config/ddb` and `~/Library/Application Support/ddb`. Before the first `ddb` call, create `<S>/home/Library/Application Support/ddb/` and, **with the Write tool**, its `config.toml`:

```toml
[update]
auto = false
```

Then `export HOME="<S>/home"` in every call. `auto = false` stops the replacement, not the check. `ddb serve` writes its token to `$HOME/.config/ddb/token`. Never run `ddb update-bin`. Never run `ddb` with cwd inside `<T>` without `-r <S>/...`. `RUST_LOG=warn` removes the INFO log noise.

### Command filter in the agent shell

Hooks check each Bash call and refuse the whole call. A refusal is a boundary: report it, do not disguise the command.

| Refused | Use |
| --- | --- |
| Test binaries `e2e-<hash>`, `ddb_core-<hash>`, `ddb_server-<hash>` ("unknown command", seen today) | Nothing. See "CLI and tests" |
| Shell redirect into `.toml` or source files (seen today) | The Write tool, under `<S>` |
| Shell functions, `exec`, `$(<file)` (2026-12-26) | Write each command out; `TOKEN=$(awk 1 "$HOME/.config/ddb/token")` |
| `cat`, `grep`, `find`, `head`/`tail` on a file | `rg`, `rg --files`, `awk`, the Read tool |
| `kill <pid>` (2026-12-26) | Start the server as a background task of the Bash tool; it ends with the lane. New port pair for a restart |
| A `for ... done` loop in a call with absolute paths (2026-12-26) | Write the calls out, or loop in a script file |

GNU coreutils come first on PATH. `gh` needs `-R doogat/ddb` when cwd is not the repo.

### Binaries: do they match HEAD?

Yes for the CLI and dylib. The last commit that touched Rust sources is `ba32de0` (2026-12-28 15:27:17); no source is dirty.

| File | Built | Matches HEAD |
| --- | --- | --- |
| `<T>/target/debug/ddb` | 12-28 15:28:53 | Yes (built after the last source commit; shows the quoting and rename-unique fixes) |
| `<T>/target/debug/libddb_core.dylib`, `deps/libddb_core.dylib` | 12-28 15:28 | Yes, by time |
| `<T>/target/release/ddb` | 12-10 | **No**: stale. No behaviour and no timings from it |

If HEAD moves or a binary disappears: `git -C <T> archive <rev> | tar -x -C "<S>/src"`, then `CARGO_TARGET_DIR="<S>/target" cargo build --manifest-path "<S>/src/Cargo.toml" -p ddb-cli`. Never build inside `<T>`. Recon did not run this build; only the master decides on it. Free disk: 88 GB (`<T>/target` is 57 GB).

### CLI and tests

| Surface | State | Command |
| --- | --- | --- |
| CLI `ddb` 0.2.7 (debug) | Seen: init, register-node, query (DDL, DML, SELECT, ADD UNIQUE, RENAME COLUMN), status, sync, bundle export and import | `<T>/target/debug/ddb -r <S>/repo <cmd>` |
| Test binaries | **Refused** | none. Report `unverified`, or cite CI |
| `cargo test-ci` / `test-full`, crate tests, benches | Not run (they write `target/`) | master only |

CI (read with `gh`):

- Test on `c9cad0d` (before PRD 00268): green. Test on HEAD `824046cb`: still running at recon time. Check: `gh run list -R doogat/ddb --workflow Test --limit 3`.
- Nightly on `47ca278` (2026-12-28, run 52287318039): **red** in `windows-full`: `read_pool::tests::get_doogat_returns_the_stored_file_and_its_parsed_doogat` and three `render_sdl_freshness` tests failed; `macos-full` was cancelled. The later commit `8520752` stages test fixtures byte for byte on Windows and may be the fix (inferred from its title, not checked); no Nightly has run since, so Windows at HEAD is `unverified`. The 2026-12-27 Nightly on the same SHA also failed. No Nightly covers PRD 00268.
- Last green Nightly: `78c0d82` (2026-12-26).

### Server

Seen: `ddb -r <S>/repo serve --port <p> --pg-port <p+1> --bind 127.0.0.1 [--playground]`. Wait with `curl --retry 60 --retry-connrefused --retry-delay 1 http://127.0.0.1:<p>/health`.

- `/health` without auth: seen. `/rest/doogats` GET: 401 without the header, 200 with `Authorization: Bearer <token>`. `POST /graphql`, `/nosql?type=item`: seen.
- PgWire: `PGPASSWORD="$TOKEN" psql -h 127.0.0.1 -p <pg> -U ddb -d ddb -c "..."`, seen.
- `/ws`: `connection_ack` seen 2026-12-26, no event stream exercised. `/attachments/{id}/{file}`: route only.

### Browser

- Playground `GET /graphql` with `--playground`: seen 401 without the header (old finding 4 still present), and in headless Chromium with the Bearer header set on the context: 200, 3 CodeMirror panes. Assets come from `cdn.jsdelivr.net`.
- mdbook: seen building. Copy `docs/book.toml` and `docs/src` to `<S>/docs-copy`, then `/Users/bob/.cargo/bin/mdbook build <S>/docs-copy -d <S>/book`. Do not build in place.
- No `@playwright/test` in the project. Seen: `UV_CACHE_DIR=<S>/uv-cache /Users/bob/.local/share/mise/installs/uv/latest/uv-aarch64-apple-darwin/uv venv <S>/venv`, then `uv pip install --python <S>/venv/bin/python playwright websockets`. Launch with `executable_path="/Users/bob/Library/Caches/ms-playwright/chromium_headless_shell-1259/chrome-headless-shell-mac-arm64/chrome-headless-shell"`. Do not run `playwright install`.

### Database and sync

- Storage is a git repo plus a derived SQLite index under `.ddb/`. No external database. `sqlite3` is on PATH.
- Bulk fixture (seen 2026-12-25): write `ddb/<14-digit id>.md` files (`---`, `id`, `title`, `---`, body), commit with scratch git, `ddb reindex`. It avoids the 1 id/sec mint limit.
- Two-device sync: seen. Bare `hub.git` with `-b master`, `remote add origin`, push, `git clone` to `dev2`, `register-node`, `sync` on dev2 then the first repo.
- Bundle: seen. `bundle export --full -o <S>/full.tar`, then `bundle import` into a fresh registered repo; the row is readable after it.

### FFI and mobile

A real FFI consumer runs on macOS without Xcode. Seen: create repo, DDL, DML, SELECT through `DoogatDriver`. All in `<S>/ffi`:

1. Copy `<T>/tests/swift/Sources/DoogatDB/ddb_core.swift`, `<T>/out/swift/ddb_coreFFI.h` (to `mod/`) and `<T>/out/swift/ddb_coreFFI.modulemap` (to `mod/module.modulemap`).
2. The header is stale for one symbol. In the copy, change the return type of `uniffi_ddb_core_fn_method_doogatdriver_delete_doogat` from `void` to `RustBuffer` (without it `swiftc` fails).
3. Copy `<T>/target/debug/deps/libddb_core.dylib` next to it.
4. In `<S>/ffi`: `swiftc -module-cache-path <S>/ffi/cache -I <S>/ffi/mod -L <S>/ffi -lddb_core -o <S>/ffi/ffi_probe ddb_core.swift main.swift`, then `ffi_probe <empty dir>`.

Not runnable: `tests/swift` as a package (`xcodebuild` needs Xcode, only Command Line Tools are active). `tests/kotlin` and `examples/` were not run; report Kotlin, Android and iOS as `unverified`.

### External services

- GitHub releases API and assets (updater): hardcoded endpoint.
- `gh` read access to `doogat/ddb` works. Latest release is v0.2.7 (2026-07-17).
- Git remotes chosen by the user: file path seen; http/ssh not available.
- `cdn.jsdelivr.net` for the playground.

### Noted for lanes (single probes, not investigated)

- **Seen today:** `query "BEGIN; ALTER TABLE item ADD UNIQUE (qty); COMMIT"` answers `unsupported ALTER TABLE operation: ADD UNIQUE (qty)`, although the statement alone works. A search of backlog, hold and deferred for `multi-statement` and `executeBatch` hits only hold 00206; read it before you report.
- From 2026-12-26, not re-run: the same through `executeBatch` without BEGIN; `executeBatch` with `BEGIN ... COMMIT` around DDL answers `TRANSACTION_NOT_SUPPORTED ... must finish with COMMIT or ROLLBACK`; PgWire goes on after a rejected `BEGIN`, so later statements apply one by one.
- Seen today: REST returns an INTEGER value `3` as `3.0` (old finding 24, still present).
- `Cargo.toml` says 0.2.7 while HEAD is 810 commits past tag v0.2.7.
- `AGENTS.md` records that bundle unbundle/fetch runs outside the write lock.

## Per-specialist strategy

Ports are `HTTP/PgWire`, one pair per lane; use +2/+3 for a restart. No lane runs cargo or touches another lane's process. Newest changes come first, then the unaudited 00175/00252 work, then old findings not in the tracked table.

| Specialist | Verdict | Tactics |
| --- | --- | --- |
| walter (journeys) | armed | Ports 38910/38911. With `target/debug/ddb`: (1) awkward text journey: titles, tags and types such as `@home`, `- minus`, `null`, `True`, `1.10`, leading space, newline, emoji, through create, update, SQL, rename, search, then two-device sync with a conflict on the same document; compare the file, `read` and SELECT; (2) constraint journey: ADD UNIQUE, rename the constrained column (also twice, case-only), then insert, sync, reindex and `schema apply`; DROP UNIQUE; (3) the multi-statement ADD UNIQUE lead against `sql-engine.md` and `building-apps.md`; (4) delete journey: links, CASCADE descendants, stderr warnings, the same over REST and GraphQL; (5) gaps: attach/detach, sequence, discover, `bundle export --target` with conflicts on both sides. |
| heidi (integration, db) | armed | Ports 38920/38921. (1) Merge matrix on two scratch devices with hand-written frontmatter committed by scratch git: null, number-like text, nested list and mapping, empty list, empty `tags:`, `id` quoted and unquoted, both sides editing different fields; check that no conflict falls back to ours-wins and that `bundle import` gives the same result; (2) commit a file with scratch git while `reindex` or the server rebuild runs (seed some thousand files), then check the document is visible without a further edit; also read at once over REST, GraphQL and NoSQL; (3) read and delete parity over CLI, REST, GraphQL, FFI (Swift probe), NoSQL and PgWire; (4) ADD UNIQUE transactions through FFI, compare git with `sqlite3`; (5) stalled remote. |
| judy (UX, browser) | armed (narrow) | Ports 38930/38931. Two browser surfaces only. (1) Playground with the header set: awkward titles rendered in results, `deleteDoogat` with its selection set, an old query without a selection, schema docs for `DeleteResult`, the `executeBatch` error text; (2) built mdbook: `parser`, `crdt-resolver`, `building-apps`, `rest-api`, `sql-engine`, `ffi` pages, anchors, cross-links, samples against real output; (3) old findings 4, 18, 26-29: one check each. There is no product web UI. |
| wendy (release, changelog truth) | armed | Ports 38940/38941. (1) The four new PRD 00268-era `Fixed` lines one by one against the binary, each claimed example value included ("the write after the merge still stores a null as empty text and a number as a float" too); (2) the PRD 00175 and 00252 entries on every transport the text implies, and "the macOS download starts without openssl@3": read `release.yml`; the artifact is `unverified` until a release exists (the local debug binary links Homebrew OpenSSL, expected); (3) doc truth of `parser.md` quoting rules and `crdt-resolver.md`, then `server.md`, `rest-api.md`, `ffi.md`; (4) release readiness: CI state above, Windows Nightly; (5) old findings 24, 25, 34-37. The v0.2.7 macOS asset does not start on this host (old finding 14), so the upgrade path stays `unverified`. |
| peggy (performance) | armed | Ports 38950/38951. Debug build: report scaling shape and ratios, never product numbers. Seed 100/1k/5k docs with the bulk fixture. (1) New code: a conflict sync with many conflicting documents, and with large frontmatter; write cost with quoted against plain titles only if a ratio stands out; (2) ADD UNIQUE over n typed documents, the COMMIT re-check through FFI, DELETE with many backlinks and CASCADE descendants; (3) gaps: GraphQL list, `/ws` fan-out, bundle export/import, memory of `serve`; (4) old findings 17 and 38: one point each. 3 and 16 are tracked in 00262, do not re-measure. `hyperfine`: time in a Python script. Repeat runs. Remove large repos when done. |
| trudy (runtime security) | armed | Ports 38960/38961. The surface exists: a local HTTP, WebSocket and PgWire server with token auth, and import of foreign content. **The 2026-12-25 lane did not complete (stopped by a provider safeguard), so this is untested.** Own server, scratch HOME, own data only. Check: authentication on every route, including `/ws`, `/attachments` and PgWire; token file mode and no token in logs; Host and Origin handling; whether file names and ids stay inside the repo for attachments, sync and bundle import; whether frontmatter text and keys from a peer can change other fields after a merge; whether type, column and constraint names are quoted on each transport; size limits; what error messages reveal. Read updater code only. If the lane is stopped, report `unverified`, not a pass. |

## Mocking strategy

| External | How | Status to report |
| --- | --- | --- |
| GitHub releases API (updater) | Do not mock: hardcoded HTTPS URL. Disable with `auto = false`. For non-updater tests `HTTPS_PROXY=http://127.0.0.1:9` may be set to block the check (not verified by recon). | updater flow `unverified` |
| Git remote | Local bare repo over file path | `verified` for file transport only |
| http/ssh remote, stalled remote | Local listener on the lane's own 127.0.0.1 port that accepts and never answers (timeout `[remote] timeout_secs` in `$HOME/.config/ddb/config.toml`) | `mocked` |
| `cdn.jsdelivr.net` | Reachable, use as is; block it in Playwright routing to test offline behaviour | blocked case is `mocked` |
| FFI consumer on macOS | No mock: use the Swift probe | `verified` for macOS Swift only |
| FFI consumer on iOS/Android, Windows | No mock worth building | `unverified` |

Anything probed against a mock is reported `mocked`, never `verified`.

## Authoring assignments

The master authors; no specialist does.

- First candidate: `ADD UNIQUE` in a multi-statement string and in `executeBatch`, if a lane confirms it. Place: `tests/e2e/` (`integration_*`), registered in `tests/e2e/main.rs`; check for an existing test first.
- Merge value-type defects: unit test in `ddb-core/src/crdt_resolver/tests/value_types.rs`, runner `cargo test -p ddb-core --lib crdt_resolver`.
- Quoting defects: `ddb-core/src/parser/tests/quoting.rs`, runner `cargo test -p ddb-core --lib parser`; end to end beside `tests/e2e/integration_title_quotes.rs`.
- Cross-transport, server, sync or CLI defects: a test under `tests/e2e/` (`integration_*` or `smoke_*`). Runner: `cargo test -p ddb-e2e <filter>` after `cargo build -p ddb-cli`.
- Read or delete parity defects: a fixture in `tests/e2e/conformance/`.
- Server rendering/schema defects: `ddb-server/tests/`, runner `cargo test -p ddb-server --test <name>`.
- Never run the unfiltered suite locally. No browser test harness exists in the repo; do not author browser tests.

## Pins and vetoes

Authorization: not asserted

## Freshness stamp

- Last recon: 2026-12-28
- Target HEAD: 824046cbd0108a37e320c19f25a6707de8daa3e0
- Working tree at recon: two modified `loop-metrics.jsonl` files and one untracked autopilot report (pre-existing).
