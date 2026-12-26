# Agoge strategy profile: ddb

## Surfaces

`<T>` is the repo root. `<S>` is the lane's scratch root. "Seen" means recon ran it on 2026-12-26 at HEAD `f07d6fb0`, unless another date is given.

Previous report: `docs/dev/project-management/audit-results/agoge-2026-12-25.md` (HEAD `81fa0a63`, 38 findings, not yet walked by a human). Read its headings before you report. A defect that is already there is "still present" or "fixed since", with its old number, not a new finding.

### What changed since the last run (81fa0a63..f07d6fb0)

1. **PRD 00175, read and delete through the app contract.** BREAKING: REST DELETE returns 200 with `data.broken_backlinks` and `warnings` (was 204); GraphQL `deleteDoogat` returns `DeleteResult!` (was `Boolean!`); FFI `read_doogat` and `delete_doogat` return records; CLI `delete` prints one `warning: BROKEN_BACKLINK:` line per survivor on stderr. Delete reports survivors of CASCADE descendants too, each once.
2. **PRD 00252, `ALTER TABLE ... ADD UNIQUE` / `DROP UNIQUE`.** Checks document values before the typedef write, checks again at COMMIT, and guards table and column rename/drop after ADD UNIQUE in the same transaction.
3. **Release workflow**: macOS build links OpenSSL statically and checks it with `otool` (answers old finding 14). No release has been cut with it.
4. **Docs**: auto-update opt-out path in `getting-started.md` (answers old finding 19 in the docs), migration notes in `building-apps.md`, new contract pages.

Core service, SQL DDL, server actor/REST/GraphQL and the FFI changed. The commit list shows no fix aimed at old findings 1-13, 15-18 or 20-38; recon did not re-test them.

### Mandatory lane preamble (read first)

Every `ddb` command except `--help`/`--version` starts a detached update check against GitHub, and auto-update is ON by default (`ddb-cli/src/updater.rs`). It can self-replace `<T>/target/debug/ddb`. The user has real config in `~/.config/ddb` and `~/Library/Application Support/ddb`. Before the first `ddb` call:

```bash
export HOME="<S>/home"
mkdir -p "$HOME/Library/Application Support/ddb"
# create "$HOME/Library/Application Support/ddb/config.toml" containing:
#   [update]
#   auto = false
```

`auto = false` stops the replacement, not the check (network call only). `ddb serve` writes its token to `$HOME/.config/ddb/token` (seen: mode 0600). Never run `ddb update-bin`. Never run `ddb` with cwd inside `<T>` without `-r <S>/...`.

### Command filter in the agent shell (seen today)

Hooks check each Bash call and refuse the whole call. A refusal is a boundary: report it, do not disguise the command.

| Refused | Use |
| --- | --- |
| Test binaries `e2e-<hash>`, `ddb_core-<hash>`, `ddb_server-<hash>` ("unknown command") | Nothing. See "Test binaries" |
| Shell functions, `exec`, `$(<file)` | Write each command out; `TOKEN=$(awk 1 "$HOME/.config/ddb/token")` |
| `cat`, `grep`, `find`, `head`/`tail` on a file | `rg`, `rg --files`, `awk`, the Read tool |
| `kill <pid>` ("needs review") | Start the server as a background task of the Bash tool; it ends with the lane. Use a new port pair for a restart |
| A `for ... done` loop in a call that also has absolute paths (a PRD-location hook reads it as `done/`) | Write the calls out, or loop inside a script file |
| `printf`/`echo` redirected into a `.toml` or source file | First try is refused, and the hook says a retry passes |

`ddb`, `curl`, `psql`, `git`, `swiftc`, `uv`, `mdbook` and `<S>/venv/bin/python -I <script>` were accepted. GNU coreutils come first on PATH: use `/usr/bin/stat` and `/bin/ls` for BSD flags.

### Binaries: do they match HEAD?

Yes. The last commit that touched Rust sources is `6f21ed1` (2026-12-26 16:05:09), and it is test-only. The last production Rust change is `482d6a2` (15:16:04). No Rust source is dirty.

| File | Built 2026-12-26 | Matches HEAD |
| --- | --- | --- |
| `<T>/target/debug/ddb` | 15:21:22 | Yes, by inference and behaviour. `ddb-core/src/sql_engine/ddl/alter.rs` has a later mtime (16:03:14), but no later commit changes it and its content equals HEAD. The binary holds the 00252 guard text and shows the new 00175 and 00252 behaviour |
| `<T>/target/debug/deps/e2e-c3e0d8605ef122f0` | 15:21:26 | Yes, by the same reasoning |
| `<T>/target/debug/deps/ddb_core-627417e35d29c6f8` | 16:06:15 | Yes, no newer source. (`ddb_core-d3d0a82bf5d0a323`, 16:03:17, is older) |
| `<T>/target/debug/deps/ddb_server-9c4987bab306d511` | 16:06:16 | Yes, no newer source |
| `<T>/target/debug/deps/ddb-40ca8a5a6deb7101` (CLI unit tests) | 16:06:17 | Yes, no newer source |
| `<T>/target/debug/deps/libddb_core.dylib` | 16:06:13 | Yes, no newer source |
| `<T>/target/debug/libddb_core.dylib` | 13:36:52 | **No**: before the 00252 fixes. Do not use |
| `<T>/target/release/ddb` | 2026-12-10 | **No**: stale. No behaviour and no timings from it |

`~/.cargo/bin/ddb` was not checked today (on 2026-12-25: 0.2.7, source commit unknown).

If HEAD moves or a binary disappears: `mkdir -p "<S>/src"`, `git -C <T> archive <rev> | tar -x -C "<S>/src"`, then `CARGO_TARGET_DIR="<S>/target" cargo build --manifest-path "<S>/src/Cargo.toml" -p ddb-cli`. Never build inside `<T>`. Recon did not run this build. Only the master decides on it. Free disk: 150 GB (`<T>/target` is 55 GB).

### CLI and tests

| Surface | State | Command |
| --- | --- | --- |
| CLI `ddb` 0.2.7 (debug) | Seen: init, register-node, create, query (DDL, DML, SELECT, ADD/DROP UNIQUE), status, sync, bundle export/import, schema sdl | `<T>/target/debug/ddb -r <S>/repo <cmd>` |
| Test binaries (e2e, ddb_core incl. `ffi::`, ddb_server) | **Refused by the command filter in recon's shell**, one plain call each with `TMPDIR=<S>/tmp`. No accepted command shape found. (On 2026-12-25 recon ran e2e `smoke_core`; the lanes were refused.) | none. Report `unverified`, or cite CI |
| `cargo test-ci` / `test-full`, `ddb-core/tests`, `ddb-server/tests`, benches | Not run (they write `target/`) | master only |

CI (read with `gh`):

- Nightly on `78c0d82` (2026-12-26 10:08 UTC): green, all jobs really ran. That commit is before 00175, 00252 and the release workflow change, so it validates none of them.
- Test on `1639c05` (end of 00175): **red**. `rest::read_tests::read_returns_the_requested_doogat_with_empty_warnings` and `read_of_unknown_id_returns_404_not_found` fail on Linux at `ddb-server/src/rest/read_tests.rs:29`: the actor answers `NotFound("doogat 20250101000001")` for a file committed just before. `ddb-server` has not changed since, so expect it at HEAD.
- Test on HEAD: still running at recon time (16:36). Check it: `gh run list --workflow Test --limit 3`.

### Server

Seen: `ddb -r <S>/repo serve --port <p> --pg-port <p+1> --bind 127.0.0.1 [--playground]`, listening on 127.0.0.1 only. Wait with `curl --retry 60 --retry-connrefused --retry-delay 1 http://127.0.0.1:<p>/health`.

- `/health` without auth: seen (0.2.7, `capabilities`). `/health/ready` and `/health/live`: seen 2026-12-25.
- REST `/rest/doogats` GET, POST, DELETE; `POST /graphql`; `/nosql?type=item`: seen with `Authorization: Bearer <token>`. REST without the header: 401.
- PgWire: `PGPASSWORD="$TOKEN" psql -h 127.0.0.1 -p <pg> -U ddb -d ddb -c "..."`, seen.
- `/ws` subscriptions: `connection_init` with the token returned `connection_ack` (Python `websockets`, subprotocol `graphql-transport-ws`). No event stream exercised.
- `/attachments/{id}/{file}`: route only, not exercised.

### Browser

- Playground, `GET /graphql` with `--playground`. Seen in headless Chromium: 401 without the header (old finding 4 still present); 200 with the Bearer header set on the context, 3 CodeMirror panes. Assets come from `cdn.jsdelivr.net` (reachable).
- mdbook: seen building. Copy `docs/book.toml` and `docs/src` to `<S>/docs-copy`, then `/Users/bob/.cargo/bin/mdbook build <S>/docs-copy -d <S>/book`. Do not build in place.
- No `@playwright/test` in the project. Seen: `UV_CACHE_DIR=<S>/uv-cache /Users/bob/.local/share/mise/installs/uv/latest/uv-aarch64-apple-darwin/uv venv <S>/venv`, then `uv pip install --python <S>/venv/bin/python playwright websockets`. Launch with `executable_path="/Users/bob/Library/Caches/ms-playwright/chromium_headless_shell-1259/chrome-headless-shell-mac-arm64/chrome-headless-shell"`. Do not run `playwright install`.

### Database and sync

- Storage is a git repo plus a derived SQLite index under `.ddb/`. No external database. `sqlite3` is on PATH.
- Bulk fixture (seen 2026-12-25): write `ddb/<14-digit id>.md` files (`---`, `id`, `title`, `---`, body), commit with scratch git, `ddb reindex`. It avoids the 1 id/sec mint limit.
- Two-device sync: seen. Bare `hub.git` with `-b master`, `remote add origin`, push, `git clone` to `dev2`, `register-node` on both, `sync` on dev2 then dev1 (`bidirectional | commits: 1`).
- Bundle: seen. `ddb -r <S>/dev1 bundle export --full -o <S>/full.tar`, then `ddb -r <S>/dev3 bundle import <S>/full.tar` into a fresh registered repo; both rows readable after it.

### FFI and mobile

New: a real FFI consumer runs on macOS without Xcode. Seen: create repo, DDL, DML, SELECT and an explicit transaction through `DoogatDriver`. Recipe, all in `<S>/ffi`:

1. Copy `<T>/tests/swift/Sources/DoogatDB/ddb_core.swift`, `<T>/out/swift/ddb_coreFFI.h` (to `mod/`) and `<T>/out/swift/ddb_coreFFI.modulemap` (to `mod/module.modulemap`).
2. The header is from 2026-10-18 and stale for one symbol. In the copy, change the return type of `uniffi_ddb_core_fn_method_doogatdriver_delete_doogat` from `void` to `RustBuffer`.
3. Copy `<T>/target/debug/deps/libddb_core.dylib` next to it for linking. At run time the probe loads the original in `<T>/target/debug/deps/` (install name).
4. `swiftc -module-cache-path <S>/ffi/cache -I <S>/ffi/mod -L <S>/ffi -lddb_core -o <S>/ffi/ffi_probe ddb_core.swift main.swift`, then run `ffi_probe <empty dir>`.

Not runnable: `tests/swift` as a package (needs `out/swift/DoogatDB.xcframework` and `xcodebuild`, which is absent). `tests/kotlin` and `examples/` were not run; report Kotlin, Android and iOS as `unverified`.

### External services

- GitHub releases API and assets (updater): hardcoded endpoint.
- `gh` read access to `doogat/ddb` works. Latest release is v0.2.7 (2026-07-17).
- Git remotes chosen by the user: file path seen; http/ssh not available.
- `cdn.jsdelivr.net` for the playground.

### Noted for lanes (single recon probes, not investigated)

- **ADD UNIQUE does not work in any multi-statement SQL string.** CLI `query "BEGIN; ALTER TABLE item ADD UNIQUE (code, cat); ...; COMMIT"` and GraphQL `executeBatch` without BEGIN both answer `unsupported ALTER TABLE operation: ADD UNIQUE`. The same statement alone works. So the transaction rules in `sql-engine.md` were reachable only through FFI, where the rename guard fired as documented.
- `executeBatch(["BEGIN", <ADD UNIQUE>, <rename>, "COMMIT"])` answers `TRANSACTION_NOT_SUPPORTED ... must finish with COMMIT or ROLLBACK in that batch`, although it does finish so. With an INSERT in place of the DDL, the same shape works. The real error seems hidden.
- PgWire: after a rejected `BEGIN`, psql went on, and `ADD UNIQUE` and `RENAME TO` took effect one by one.
- Known and deferred, do not report as new: hold PRD 00258 (rebuild drops a row when duplicates arrive by sync or hand edit), hold PRD 00259 (a typed SQL UPDATE writes its document before the unique index accepts it), and in `autopilot/deferred/202612261011-deferred.json`: `CREATE TABLE ... UNIQUE` over existing documents, column-name reuse in a transaction, `(a_b, c)` against `(a, b_c)` index names, typedefs that collide with `DeleteResult`/`BrokenBacklink`. A reproduction of one that was only read from code is useful: cite its id.
- `Cargo.toml` says 0.2.7 while HEAD is 772 commits past tag v0.2.7. HEAD and the release report the same version.
- `AGENTS.md` records that bundle unbundle/fetch runs outside the write lock.

## Per-specialist strategy

Ports are `HTTP/PgWire`, one pair per lane; use +2/+3 for a restart. No lane runs cargo or touches another lane's process. Newest changes and last run's gaps come first; re-check old findings only after them.

| Specialist | Verdict | Tactics |
| --- | --- | --- |
| walter (journeys) | armed | Ports 38910/38911. With `target/debug/ddb`: (1) constraint journey: table with data, ADD UNIQUE over duplicates, fix data, add again, insert a duplicate, DROP UNIQUE, the same through `schema apply` with `unique_together`, over frontmatter, body and reference columns and after a column rename; (2) the multi-statement ADD UNIQUE lead above, against what `sql-engine.md` and `building-apps.md` promise; (3) delete journey: links, CASCADE descendants, stderr warnings and exit codes in CLI, then the same over REST and GraphQL; (4) follow the new migration notes in `building-apps.md` as a client author; (5) gaps: `bundle export --target` with edits and conflicts on both sides, attach/detach, rename, sequence, discover; (6) old findings 2, 9-13 and 21-23: one check each, if time is left. |
| heidi (integration, db) | armed | Ports 38920/38921. (1) Read and delete parity over CLI, REST, GraphQL, FFI (Swift probe recipe), plus NoSQL HTTP and PgWire: result, warnings, unknown id, delete with CASCADE; (2) freshness: commit a file with scratch git while the server runs, then read at once over REST, GraphQL and NoSQL (the Linux CI failure points here; ReadPool reads skip the freshness check by design); (3) ADD UNIQUE transactions through FFI: commit check, column and table guards, rollback, reindex, then compare git with the index in `sqlite3`; (4) `executeBatch` lead above; (5) last run's gaps: stalled remote, sqlite inspection, FFI; (6) concurrent CLI and server writers (old finding 1), poison files (old finding 8). Prebuilt test binaries are refused: do not plan on them. |
| judy (UX, browser) | armed (narrow) | Ports 38930/38931. Two browser surfaces only. (1) Playground with the header set: `deleteDoogat` with its new selection set, what an old `deleteDoogat(id)` query without fields shows, the schema docs for `DeleteResult` and `BrokenBacklink`, and the `executeBatch` error text; (2) built mdbook: the changed pages (`building-apps`, `getting-started`, `rest-api`, `sql-engine`, `app-contract`, `ffi`), their new anchors and cross-links, search for "ADD UNIQUE" and "broken backlinks", samples against real output; (3) old findings 4, 18 and 26-29: one check each. There is no product web UI. |
| wendy (release, changelog truth) | armed | Ports 38940/38941. (1) The new `[Unreleased]` entries of PRDs 00175 and 00252, the release and the docs entry, one by one against the CLI, REST, GraphQL and the Swift probe; test "In a transaction, COMMIT checks the added constraint again" on every transport that the text implies; (2) `release.yml`: read the macOS static-link step and its check. The artifact is `unverified` until a release exists; the local debug binary still links Homebrew `openssl@4`, which is expected; (3) doc truth of `server.md`, `rest-api.md`, `ffi.md`, `compatibility-checklist.md`, `getting-started.md` opt-out path; (4) old findings 24, 25, 34-37: one check each. The v0.2.7 macOS asset did not start on this host (old finding 14), so the upgrade path stays `unverified`; do not spend time on it. |
| peggy (performance) | armed | Ports 38950/38951. Debug build: report scaling shape and ratios, never product numbers. Seed 100/1k/5k docs with the bulk fixture. (1) New code: ADD UNIQUE over n typed documents (it now reads document values), the COMMIT re-check through FFI, and DELETE with many backlinks and many CASCADE descendants; (2) gaps: GraphQL list, `/ws` fan-out, bundle export/import, memory of `serve`; (3) old findings 3, 16, 17 and 38: one confirming point each, no full sweep. `hyperfine` is absent: time in a Python script. Other lanes add noise: repeat runs. Remove large repos when done. |
| trudy (runtime security) | armed | Ports 38960/38961. The surface exists: a local HTTP, WebSocket and PgWire server with token auth, and import of foreign content. **The last run's lane did not complete, so all of it is untested.** Own server, scratch HOME, own data only. Check: authentication is required on every route, including the new DELETE body, `/ws`, `/attachments` and PgWire; token file mode, and no token in logs; Host and Origin handling; whether file names and ids stay inside the repo for attachments, sync and bundle import; whether type, column and constraint names (ADD UNIQUE is new) are quoted on each transport; size limits; what error messages reveal. Read updater code only; do not exercise it. If the lane is stopped, report `unverified`, not a pass. |

## Mocking strategy

| External | How | Status to report |
| --- | --- | --- |
| GitHub releases API (updater) | Do not mock: hardcoded HTTPS URL. Disable with `auto = false`. For non-updater tests `HTTPS_PROXY=http://127.0.0.1:9` may be set to block the check (not verified by recon). | updater flow `unverified` |
| Git remote | Local bare repo over file path | `verified` for file transport only |
| http/ssh remote, stalled remote | Local listener on the lane's own 127.0.0.1 port that accepts and never answers (timeout `[remote] timeout_secs` in `$HOME/.config/ddb/config.toml`) | `mocked` |
| `cdn.jsdelivr.net` | Reachable, use as is; block it in Playwright routing to test offline behaviour | blocked case is `mocked` |
| FFI consumer on macOS | No mock: use the Swift probe | `verified` for macOS Swift only |
| FFI consumer on iOS/Android | No mock worth building | `unverified` |

Anything probed against a mock is reported `mocked`, never `verified`.

## Authoring assignments

The master authors; no specialist does.

- First candidate: `ADD UNIQUE` in a multi-statement string and in `executeBatch`, if a lane confirms it. A search found no test that sends ADD UNIQUE through `execute_batch` or `executeBatch` on one line; check before authoring. Place: `tests/e2e/` (`integration_*`), registered in `tests/e2e/main.rs`.
- Cross-transport, server, sync or CLI defects: a test under `tests/e2e/` (`integration_*` or `smoke_*`). Runner: `cargo test -p ddb-e2e <filter>` after `cargo build -p ddb-cli`.
- Read or delete parity defects: a fixture in `tests/e2e/conformance/` (it has CLI, GraphQL and, since 00175, REST drivers).
- Core logic defects: unit test beside the module, runner `cargo test -p ddb-core --lib <filter>`.
- Server rendering/schema defects: `ddb-server/tests/`, runner `cargo test -p ddb-server --test <name>`.
- Never run the unfiltered suite locally. No browser test harness exists in the repo; do not author browser tests.

## Pins and vetoes

Authorization: not asserted

## Freshness stamp

- Last recon: 2026-12-26
- Target HEAD: f07d6fb0a3b9e585e07d1e1452463544c755cf51
- Working tree at recon: two modified `loop-metrics.jsonl` files and one untracked autopilot report (pre-existing).
