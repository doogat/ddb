---
catchup: skip
design: skip
source_prd: nightly full-validation run 48354575005 (windows-full cancelled at 6h)
severity: high
---

# Triage: the remote fetch/push timeout never fires on Windows over HTTP(S)

## Problem

The bounded fetch/push (CHANGELOG Unreleased, "remote fetch and push are bounded by a timeout") relies on libgit2's process-wide idle timeout: `set_libgit2_remote_timeouts` calls `git2::opts::set_server_timeout_in_milliseconds` (`ddb-core/src/git_ops/remote.rs:22`). On Windows that option has no effect for `http://` and `https://` remotes:

- With the `https` feature, `libgit2-sys` 0.18.5 builds libgit2 with `GIT_WINHTTP` on Windows (its `build.rs`, lines 256-257).
- WinHTTP then replaces the socket HTTP transport (`transports/http.c` is compiled only under `#ifndef GIT_WINHTTP`). Only `streams/socket.c` and `transports/ssh_libssh2.c` read the server timeout.
- The WinHTTP transport hardcodes infinite send and receive timeouts (`transports/winhttp.c`, `WinHttpSetTimeouts` with `TIMEOUT_INFINITE`, lines 381 and 423).

Effect: on Windows, `ddb sync` against a stalled HTTP(S) remote hangs forever. In nightly run 48354575005, the four `git_ops::remote_timeout_tests::*_stalled_*` tests hung until the job was cancelled at 6h. The tests now fail at their bound instead of hanging (`recv_within` in `ddb-core/src/git_ops/remote_timeout_tests.rs`), so the Windows nightly stays red until this is fixed.

## Triage decision 2026-12-11

Promoted to backlog PRD 00249 (bound every remote fetch and push), whose design phase picks among the candidates below. Keep as history; do not un-park.

## Solution

Attended triage. Candidate approaches, not evaluated: build libgit2 without WinHTTP on Windows (needs a TLS backend for the socket transport); a watchdog that aborts the remote call from outside; or a documented platform limitation with a Windows-specific error. A human picks one and promotes this stub into a backlog PRD, or closes it.

## Requirements

### Must have
- A triage decision: a backlog PRD, or closed.

### Nice to have
- None until triage.

## Implementation

### Module: triage
- **Location**: `docs/dev/project-management/prds/hold/`
- **Responsibility**: hold the Windows remote-timeout gap until a human triages it
- **Exports**: none

### Dependencies
- triage: No dependencies (foundation)

## Tasks

### Phase 0: Foundation
- [ ] triage: promote to backlog or close - Acceptance: this file is no longer under docs/dev/project-management/prds/hold/

### Phase 1: Core
No implementation tasks until attended triage.

## Success Criteria

- This file is no longer under `docs/dev/project-management/prds/hold/`.
