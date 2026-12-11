//! Cross-process write-lock durability (PRD 00162).
//!
//! Every git write critical section holds an exclusive advisory lock on
//! `<repo>/.git/ddb-write.lock` (see `ddb_core::git_ops::write_lock`), so
//! concurrent writers in *separate OS processes* serialize their
//! `stage → write_tree → resolve-parent → commit` sections and cannot drop
//! each other's commits by resolving a stale parent and force-updating `HEAD`.
//!
//! These tests spawn real separate `ddb` processes (not in-process threads)
//! contending on one repo. A pre-lock build loses commits here; the locked
//! build keeps every one. Durability is asserted against the git `HEAD` tree,
//! never the working directory: a dropped commit leaves its orphaned file on
//! disk but absent from `HEAD`, so only the committed-tree view proves the
//! guarantee.

use crate::common::{ddb_bin, DdbTestRepo};
use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Child, Command, Stdio};

/// Spawn `ddb --repo <repo> <args...>` as its own process with piped output.
fn spawn_ddb(repo: &Path, args: &[&str]) -> Child {
    Command::new(ddb_bin())
        .arg("--repo")
        .arg(repo)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn ddb process")
}

/// The set of doogat ids (14-digit stems of `ddb/<id>.md`) present in the
/// repo's HEAD tree, read via `git ls-tree` so the assertion binds to the
/// committed tree rather than the working directory.
fn head_doogat_ids(repo: &Path) -> BTreeSet<String> {
    let out = Command::new("git")
        .current_dir(repo)
        .args(["ls-tree", "-r", "--name-only", "HEAD"])
        .output()
        .expect("git ls-tree failed to run");
    assert!(
        out.status.success(),
        "git ls-tree HEAD failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|p| p.strip_prefix("ddb/").and_then(|r| r.strip_suffix(".md")))
        .filter(|stem| stem.len() == 14 && stem.chars().all(|c| c.is_ascii_digit()))
        .map(str::to_owned)
        .collect()
}

/// A single doogat's committed content, read from HEAD (not the work tree).
fn head_content(repo: &Path, id: &str) -> String {
    let out = Command::new("git")
        .current_dir(repo)
        .args(["show", &format!("HEAD:ddb/{id}.md")])
        .output()
        .expect("git show failed to run");
    assert!(
        out.status.success(),
        "git show HEAD:ddb/{id}.md failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Wait for a spawned `ddb` process and return its trimmed stdout, asserting a
/// clean exit. `label` names the writer in failure messages.
fn wait_ok(child: Child, label: &str) -> String {
    let out = child
        .wait_with_output()
        .expect("failed to wait on ddb process");
    assert!(
        out.status.success(),
        "{label} failed (status {}): stdout={:?} stderr={:?}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// Eight concurrent `ddb create` processes against a *cold* repo must each
/// bootstrap the index and must not lose a commit: every id they report as
/// created is durable in HEAD, and HEAD holds nothing beyond exactly that set.
///
/// This binds TWO guarantees, because the repo starts cold (PRD 00169 removed
/// the warm-up create this test used to need):
///
/// 1. **The git write lock (PRD 00162)**: no distinct committed id is ever
///    silently dropped from HEAD by a stale-parent force-update.
/// 2. **The index rebuild lock (PRD 00169)**: on a cold index (no stored HEAD
///    in `_ddb_meta`) every writer's `ensure_fresh` takes the destructive
///    full-rebuild path, which drops all tables — `_ddb_fts` and `_ddb_boost`
///    included — before recreating them. Unserialized, the loser reads tables
///    the winner just dropped and dies with `no such table: _ddb_fts`. That
///    failure is a non-zero exit, so `wait_ok` fails this test and prints the
///    offending stderr; that is how "no writer hit a bootstrap error" is
///    asserted here. The git write lock does NOT cover this — it serializes
///    git commits, not SQLite index bootstrap.
///
/// Guarantee 2 was verified to discriminate: with the rebuild lock neutered,
/// this scenario fails with `no such table: _ddb_boost` — but only on roughly
/// one run in three (macOS, debug, 8 writers). A single green run is therefore
/// not proof the lock is present; a red one is proof it is missing.
///
/// The assertion is framed around the *distinct ids the processes actually
/// minted*, not a bare count of 8. `ddb create` mints a 14-digit
/// second-resolution id and checks only the on-disk `ddb/` directory before
/// the commit lock is taken, so two same-second creates in separate processes
/// can mint the *same* id and land on one `ddb/<id>.md`. That is the
/// still-open id-mint race (PRD 00164), orthogonal to both locks above.
/// Folding colliding ids into the expected set keeps this test blind to that
/// race. (The deterministic no-lost-update proof lives in the update test
/// below, where target ids are distinct by construction.)
///
/// The index side of guarantee 2 is asserted by opening `.ddb/index.db`
/// DIRECTLY with `ddb_core::indexer::Index::open`, never through `ddb query`,
/// `ddb search`, GraphQL, or any other CLI path. Those all call `ensure_fresh`,
/// which would silently rebuild an index that lost rows *before* answering, so
/// a read-back through them cannot fail and would prove nothing. `Index::open`
/// runs no rebuild, so it reports the rows the cold-start writers actually
/// left. Do not "simplify" this back into a CLI read-back.
#[test]
fn concurrent_cold_start_creates_bootstrap_the_index_and_lose_no_commit() {
    let repo = DdbTestRepo::init();

    // No warm-up create on purpose: a cold index is what exercises the
    // rebuild lock. The warm-up this test used to carry hid that race.
    const N: usize = 8;
    // Spawn all N before waiting on any — that overlap is the contention.
    let children: Vec<Child> = (0..N)
        .map(|k| {
            spawn_ddb(
                repo.path(),
                &[
                    "create",
                    "--title",
                    &format!("concurrent writer {k}"),
                    "--body",
                    &format!("body {k}"),
                ],
            )
        })
        .collect();

    let reported: Vec<String> = children
        .into_iter()
        .enumerate()
        .map(|(k, child)| {
            let id = wait_ok(child, &format!("create process {k}"));
            assert!(!id.is_empty(), "create process {k} printed no id");
            id
        })
        .collect();

    let expected: BTreeSet<String> = reported.iter().cloned().collect();
    let head = head_doogat_ids(repo.path());
    assert_eq!(
        head, expected,
        "HEAD doogats must equal the set of ids the concurrent creators \
         minted; a difference means a cross-process commit was lost or \
         orphaned. reported={reported:?} head={head:?}"
    );

    let index = ddb_core::indexer::Index::open(&repo.path().join(".ddb").join("index.db"))
        .expect("the cold-start writers must have left an openable index");
    let indexed: BTreeSet<String> = index
        .query_raw("SELECT id FROM doogats")
        .expect("reading ids straight out of the index must succeed")
        .into_iter()
        .filter_map(|row| row.into_iter().next())
        .collect();
    assert_eq!(
        indexed, expected,
        "the SQLite index must hold exactly the ids the concurrent creators \
         minted; a difference means one writer's bootstrap dropped index rows \
         another writer had already indexed and never restored them. \
         expected={expected:?} indexed={indexed:?}"
    );
}

/// Eight concurrent `ddb update` processes, each rewriting a *distinct*
/// pre-existing doogat, must all land in HEAD.
///
/// Distinct target ids remove the id-mint race (PRD 00164) entirely, so this
/// is the deterministic regression teeth: a pre-lock build drops at least one
/// update's commit via a stale-parent `HEAD` force-update and leaves that
/// doogat's body unchanged in HEAD, while the locked build keeps every update.
#[test]
fn concurrent_cli_update_processes_lose_no_commit() {
    let repo = DdbTestRepo::init();
    const N: usize = 8;

    // Seed N doogats sequentially so their ids are distinct: each create's
    // on-disk existence check bumps a same-second candidate to the next second.
    let ids: Vec<String> = (0..N)
        .map(|k| {
            let child = spawn_ddb(
                repo.path(),
                &[
                    "create",
                    "--title",
                    &format!("update target {k}"),
                    "--body",
                    "original",
                ],
            );
            wait_ok(child, &format!("seed create {k}"))
        })
        .collect();
    assert_eq!(
        ids.iter().collect::<BTreeSet<_>>().len(),
        N,
        "seed ids must be distinct: {ids:?}"
    );

    // Fire N concurrent updates, one per distinct doogat, spawning all before
    // waiting on any.
    let children: Vec<Child> = ids
        .iter()
        .enumerate()
        .map(|(k, id)| {
            spawn_ddb(
                repo.path(),
                &["update", id, "--body", &format!("updated content {k}")],
            )
        })
        .collect();
    for (k, child) in children.into_iter().enumerate() {
        wait_ok(child, &format!("update process {k}"));
    }

    // Every concurrent update must be durable in HEAD.
    for (k, id) in ids.iter().enumerate() {
        let content = head_content(repo.path(), id);
        let needle = format!("updated content {k}");
        assert!(
            content.contains(&needle),
            "update for doogat {id} (writer {k}) was lost: HEAD lacks {needle:?}\n\
             HEAD content:\n{content}"
        );
    }
}
