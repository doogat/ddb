# Agoge strategy profile: ddb

## Surfaces

`<T>` is the repo root. `<S>` is the lane's scratch root. "Seen" means recon ran it on 2026-12-25.

### Mandatory lane preamble (read first)

Every `ddb` command except `--help`/`--version` starts a detached update check against GitHub, and auto-update is ON by default (`ddb-cli/src/updater.rs`). It can self-replace `<T>/target/debug/ddb`. The user has real config in `~/.config/ddb` and `~/Library/Application Support/ddb`. Before the first `ddb` call:

```bash
export HOME="<S>/home"
mkdir -p "$HOME/Library/Application Support/ddb"
# write "$HOME/Library/Application Support/ddb/config.toml" containing:
#   [update]
#   auto = false
```

`auto = false` stops the replacement, not the check (network call only). `ddb serve` writes its token to `$HOME/.config/ddb/token` (mode 0600). Never run `ddb update-bin`. Never run `ddb` with cwd inside `<T>` without `-r <S>/...`.

### Binaries and tests

| Surface | State | Command |
| --- | --- | --- |
| CLI `ddb` 0.2.7 (debug) | Seen: init, register-node, query (DDL/DML/SELECT), create, search, scan, status, schema sdl, reindex, sync | `<T>/target/debug/ddb -r <S>/repo <cmd>` |
| e2e tests (645) | Seen: `smoke_core` 15 passed, 630 filtered | `<T>/target/debug/deps/e2e-<hash> <filter>` with `TMPDIR=<S>/tmp`, cwd `<S>` |
| ddb-core lib tests (1831, 91 under `ffi`) | Listed (`--list`), not executed | `<T>/target/debug/deps/ddb_core-<hash> <module>::` |
| ddb-server lib tests (364) | Listed, not executed | `<T>/target/debug/deps/ddb_server-<hash> <filter>` |
| `cargo test-ci` / `test-full` | Not run by recon (writes `target/`, about 20 min). Lanes must not run it | - |
| Integration tests in `ddb-core/tests`, `ddb-server/tests` (property, sync, thresholds, hazard_*) | Sources present; binaries not located | need cargo (master only) |
| Criterion benches `ddb-core/benches` | Sources present, not run | need cargo (master only) |

Hashes change on rebuild: pick the newest matching file by mtime (`ls -t`). `target/release/ddb` is dated 2026-12-10 and is stale; do not test behaviour or quote timings from it. `~/.cargo/bin/ddb` reports 0.2.7 but its source commit is unknown.

### Server

Seen working: `ddb -r <S>/repo serve --port <p> --pg-port <p+1> --bind 127.0.0.1 [--playground]`, both ports listening on 127.0.0.1 only. Wait with `curl --retry 60 --retry-connrefused --retry-delay 1 http://127.0.0.1:<p>/health`.

- `/health`, `/health/ready`, `/health/live`: no auth. `/health` seen: version 0.2.7 and `capabilities`.
- `POST /graphql`, `/rest/doogats`, `/nosql?type=`: seen with `Authorization: Bearer $(<$HOME/.config/ddb/token)`. REST without the header returned 401.
- PgWire: seen with `PGPASSWORD=<token> psql -h 127.0.0.1 -p <pg> -U ddb -d ddb` (`/opt/homebrew/opt/libpq/bin/psql`).
- `/ws` GraphQL subscriptions: route and auth code read, not exercised. Auth is by header or `connection_init` payload. e2e `subscriptions.rs` covers it. No Python `websockets` installed (use `uv pip install websockets` in a scratch venv).
- `/attachments/{id}/{file}`: route read, not exercised.

### Browser

- GraphQL playground, `GET /graphql` with `--playground`. Seen in headless Chromium: plain navigation returns 401; with the Bearer header set on the context it returns 200 and the editor renders (3 CodeMirror panes). Its assets load from `cdn.jsdelivr.net` (reachable).
- mdbook docs: seen building. Copy `docs/book.toml` and `docs/src` to `<S>/docs-copy`, then `/Users/bob/.cargo/bin/mdbook build <S>/docs-copy -d <S>/book`. Do not build in place.
- Playwright is not installed globally. Seen working: `uv venv <S>/venv` and `uv pip install playwright` (set `UV_CACHE_DIR=<S>/uv-cache`; uv is at `/Users/bob/.local/share/mise/installs/uv/latest/uv-aarch64-apple-darwin/uv`). The current package wants build 1260, which is not cached, so launch with `executable_path="/Users/bob/Library/Caches/ms-playwright/chromium_headless_shell-1259/chrome-headless-shell-mac-arm64/chrome-headless-shell"`. Do not run `playwright install`.

### Database and sync

- Storage is a git repo plus a derived SQLite index under `.ddb/`. No external database. `sqlite3` is available to inspect the index.
- Fixture path, seen: write `ddb/<14-digit id>.md` files (`---`, `id`, `title`, `---`, body), commit with scratch git, `ddb reindex`. 50 files indexed. This avoids the 1 id/sec mint limit.
- Two-device sync, seen: local bare `hub.git`, `git --git-dir ... remote add origin`, push, `git clone` to `dev2`, `register-node` on both, `sync` (`bidirectional | commits: 1`). Branch is `master`.
- `ddb bundle export|import`: help seen, not exercised.

### FFI and mobile

Not established as runnable. `out/swift` bindings (2026-10-18) are older than `target/debug/libddb_core.dylib`, no `ddb-uniffi-bindgen` binary is built, and `xcodebuild` is unavailable (Command Line Tools only). `tests/swift`, `tests/kotlin`, `examples/` were not run. FFI behaviour is reachable only through the `ffi` unit tests and e2e `integration_ffi_warning_parity`; report anything else as `unverified`.

### External services

- GitHub releases API and assets (updater): endpoint is a hardcoded constant.
- `gh` read access to `doogat/ddb` works (v0.2.7 is the latest release, with `aarch64-apple-darwin` tarball and `.sha256`). At recon, Test and CodeQL for HEAD were still in progress; Docs passed. Nightly was not checked.
- Git remotes chosen by the user (file path seen; http/ssh not available).
- `cdn.jsdelivr.net` for the playground.

### Noted for lanes (not investigated)

- Release truth: `Cargo.toml` still says 0.2.7 while HEAD is 688 commits past tag v0.2.7, with many BREAKING entries under `[Unreleased]`. HEAD and the old release report the same version.
- Auto-update is on by default, and the checksum comes from the same origin as the archive.
- The playground page embeds the server token in its HTML (served behind Bearer auth).
- `AGENTS.md` records that bundle unbundle/fetch runs outside the write lock, and project memory records a process-global server transaction buffer (e2e `hazard_server_txn_scope.rs`). Check before reporting either as new.

## Per-specialist strategy

Ports are `HTTP/PgWire`, one pair per lane. Each lane stops only its own server, by PID. No lane runs cargo.

| Specialist | Verdict | Tactics |
| --- | --- | --- |
| walter (journeys) | armed | Ports 38910/38911. With `target/debug/ddb`: (1) new-app journey following `ddb help create-app`: init, register-node, `CREATE TABLE`, insert, select, update, delete; (2) `schema apply`/`diff`/`sdl`, including title template, `unique_together` and column rename (newest work); (3) two-device journey through a bare hub, including edit/edit, delete/edit and same-id conflicts; (4) `bundle export --full` and `import` on a second repo; (5) `serve`, then the same CRUD over GraphQL and REST. |
| heidi (integration, db) | armed | Ports 38920/38921. One workflow over CLI, GraphQL, REST, PgWire, NoSQL HTTP and compare results, warnings and error codes (120% parity is the stated contract). Check index against git with `reindex` and `sqlite3`; poison files (one bad file must not fail a batch); concurrent writers across CLI and server; sync convergence. Run filtered prebuilt tests (`e2e-<hash> integration_`, `conformance`, `hazard_`; add `--ignored` to list pinned hazards). FFI only through `ddb_core-<hash> ffi::`. |
| judy (UX, browser) | armed (narrow) | Ports 38930/38931. Two browser surfaces only: the playground (`--playground`, scratch venv and `executable_path` as above; the auth step a real user needs, default query, schema docs, error display) and the built mdbook (navigation, search, links, first-run guide against actual CLI output). There is no product web UI. |
| wendy (release, changelog truth) | armed | Ports 38940/38941. Check `CHANGELOG.md` `[Unreleased]` claims one by one against `target/debug/ddb`, BREAKING entries first (REST/GraphQL typed `fields`, search limits, GraphQL field renames, FFI removals by source and unit test only). Upgrade path: download the v0.2.7 `aarch64-apple-darwin` asset with `gh release download` into an empty `<S>` directory, verify the `.sha256`, create a repo with it, then open it with HEAD (and the reverse). Old binary needs the same HOME guard. Check `docs/src` commands and `README.md` against `--help`. |
| peggy (performance) | armed | Ports 38950/38951. Debug build: report scaling shape and ratios, never absolute product numbers. Seed 100/1k/5k docs by the file fixture path; time `reindex`, `search`, `query`, cold start, `scan`, NoSQL HTTP read (a read still rebuilds the index, per CHANGELOG), REST list, GraphQL list, sync. Time with a python or shell loop (`hyperfine` absent). Other lanes add noise: repeat runs. Keep repos small enough for a 45 GB free disk. |
| trudy (runtime security) | armed | Ports 38960/38961. Own server, scratch HOME. Auth on every route including `/ws` (header and `connection_init` paths), `/attachments` traversal, PgWire auth, token file mode and leakage into logs/playground, CORS/origin and Host handling, SQL identifier and value injection via type/column names on all transports, oversized frontmatter and query bodies, malicious repo content received by sync or bundle import (paths, ids, YAML), `attach` filenames. Read updater code only; do not exercise it. |

## Mocking strategy

| External | How | Status to report |
| --- | --- | --- |
| GitHub releases API (updater) | Do not mock: hardcoded HTTPS URL. Disable with `auto = false`. For non-updater tests `HTTPS_PROXY=http://127.0.0.1:9` may be set to block the check (not verified by recon). | updater flow `unverified` |
| Git remote | Local bare repo over file path | `verified` for file transport only |
| http/ssh remote, stalled remote | Local listener on the lane's own 127.0.0.1 port that accepts and never answers (timeout `[remote] timeout_secs` in `$HOME/.config/ddb/config.toml`) | `mocked` |
| `cdn.jsdelivr.net` | Reachable, use as is; block it in Playwright routing to test offline behaviour | blocked case is `mocked` |
| FFI consumer (Swift/Kotlin app) | No mock worth building | `unverified` |

Anything probed against a mock is reported `mocked`, never `verified`.

## Authoring assignments

The master authors; no specialist does.

- Cross-transport, server, sync or CLI defects: a test under `tests/e2e/` (`integration_*` or `smoke_*`), registered in `tests/e2e/main.rs`. Runner: `cargo test -p ddb-e2e <filter>` after `cargo build -p ddb-cli`.
- Core logic defects: unit test beside the module, runner `cargo test -p ddb-core --lib <filter>`.
- Server rendering/schema defects: `ddb-server/tests/`, runner `cargo test -p ddb-server --test <name>`.
- Never run the unfiltered suite locally. No browser test harness exists in the repo; do not author browser tests.

## Pins and vetoes

Authorization: not asserted

## Freshness stamp

- Last recon: 2026-12-25
- Target HEAD: 81fa0a63015f3a77a89fad084f84319bde884832
- Working tree at recon: two modified `loop-metrics.jsonl` files and one untracked autopilot report (pre-existing).
