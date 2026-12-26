use crate::common::DdbTestRepo;
use predicates::prelude::*;
use std::process::Output;

const POISON_ID: &str = "29990101000000";
const SKIPPED_PREFIX: &str = "warning: REINDEX_SKIPPED_FILES: ";

fn git(repo: &DdbTestRepo, args: &[&str]) {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(repo.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?} failed: {out:?}");
}

/// Commit a malformed doogat behind the index's back.
fn commit_poison_doogat(repo: &DdbTestRepo) {
    let path = format!("ddb/{POISON_ID}.md");
    std::fs::write(
        repo.path().join(&path),
        "---\n: invalid yaml [\n---\nbody\n",
    )
    .unwrap();
    git(repo, &["add", "--", &path]);
    git(repo, &["commit", "-m", "add poison doogat"]);
}

fn run(repo: &DdbTestRepo, args: &[&str]) -> Output {
    repo.ddb().args(args).output().unwrap()
}

fn create(repo: &DdbTestRepo, title: &str, body: &str) -> String {
    let out = run(repo, &["create", "--title", title, "--body", body]);
    assert!(out.status.success(), "fixture command failed: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn stored_bytes(repo: &DdbTestRepo, id: &str) -> Vec<u8> {
    std::fs::read(repo.path().join(format!("ddb/{id}.md"))).unwrap()
}

/// Contract warning lines only; stderr can also carry tracing lines.
fn warning_lines(out: &Output) -> Vec<String> {
    String::from_utf8_lossy(&out.stderr)
        .lines()
        .filter(|l| l.starts_with("warning: "))
        .map(str::to_string)
        .collect()
}

fn broken_backlink_line(source_id: &str) -> String {
    format!(
        "warning: BROKEN_BACKLINK: {source_id} (ddb/{source_id}.md) \
         still references the deleted doogat"
    )
}

#[test]
fn delete_reports_broken_backlinks() {
    let repo = DdbTestRepo::init();

    // Create target doogat A
    let a_out = repo
        .ddb()
        .args(["create", "--title", "Target"])
        .output()
        .unwrap();
    assert!(a_out.status.success(), "fixture command failed: {a_out:?}");
    let a_id = String::from_utf8_lossy(&a_out.stdout).trim().to_string();
    std::thread::sleep(std::time::Duration::from_secs(1));

    // Create doogat B that links to A
    let b_id = create(&repo, "Linker", &format!("See [[{a_id}|Target]]."));

    // Reindex so wikilinks are in _ddb_links
    repo.ddb().arg("reindex").assert().success();

    // Delete A — should warn about B's broken backlink
    let out = run(&repo, &["delete", &a_id]);
    assert!(out.status.success(), "delete failed: {out:?}");
    assert_eq!(warning_lines(&out), [broken_backlink_line(&b_id)]);
    assert!(out.stdout.is_empty(), "unexpected stdout: {out:?}");

    // The old header and "  - id (path)" list are gone
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("broken backlinks"), "{stderr}");
    assert!(!stderr.lines().any(|l| l.starts_with("  - ")), "{stderr}");

    assert!(!repo.path().join(format!("ddb/{a_id}.md")).exists());
    assert!(repo.path().join(format!("ddb/{b_id}.md")).exists());
}

#[test]
fn delete_reports_one_warning_for_each_linking_doogat() {
    let repo = DdbTestRepo::init();
    let target = create(&repo, "Target", "Target body.");
    let other = create(&repo, "Target two", "Other body.");
    let first = create(&repo, "First", &format!("See [[{target}]]."));
    let second = create(&repo, "Second", &format!("Also [[{target}|Target]]."));
    // Links to a different doogat, so it must not be reported
    create(&repo, "Bystander", &format!("See [[{other}]]."));
    repo.ddb().arg("reindex").assert().success();

    let out = run(&repo, &["delete", &target]);

    assert!(out.status.success(), "delete failed: {out:?}");
    let mut warnings = warning_lines(&out);
    warnings.sort();
    // Ids are timestamps in creation order, so this list is sorted
    assert_eq!(
        warnings,
        [broken_backlink_line(&first), broken_backlink_line(&second)]
    );
    assert!(out.stdout.is_empty(), "unexpected stdout: {out:?}");
}

#[test]
fn status_reports_broken_backlinks_after_delete() {
    let repo = DdbTestRepo::init();

    // Create target doogat A
    let a_out = repo
        .ddb()
        .args(["create", "--title", "Target"])
        .output()
        .unwrap();
    assert!(a_out.status.success(), "fixture command failed: {a_out:?}");
    let a_id = String::from_utf8_lossy(&a_out.stdout).trim().to_string();
    std::thread::sleep(std::time::Duration::from_secs(1));

    // Create doogat B that links to A
    repo.ddb()
        .args([
            "create",
            "--title",
            "Linker",
            "--body",
            &format!("See [[{a_id}]]."),
        ])
        .assert()
        .success();

    // Reindex so wikilinks are in _ddb_links
    repo.ddb().arg("reindex").assert().success();

    // Delete A
    repo.ddb().args(["delete", &a_id]).assert().success();

    // Status should report broken backlinks
    repo.ddb()
        .arg("status")
        .assert()
        .success()
        .stdout(predicate::str::contains("broken backlinks"));
}

#[test]
fn delete_no_backlinks_no_warning() {
    let repo = DdbTestRepo::init();

    let out = repo
        .ddb()
        .args(["create", "--title", "Lonely"])
        .output()
        .unwrap();
    assert!(out.status.success(), "fixture command failed: {out:?}");
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();

    let out = run(&repo, &["delete", &id]);
    assert!(out.status.success(), "delete failed: {out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("BROKEN_BACKLINK"), "{stderr}");
    assert!(warning_lines(&out).is_empty(), "{stderr}");
    assert!(out.stdout.is_empty(), "unexpected stdout: {out:?}");
}

#[test]
fn read_and_get_print_exact_stored_bytes_without_warnings() {
    let repo = DdbTestRepo::init();
    let ids = [
        create(&repo, "Plain", "Ends without a newline"),
        create(&repo, "Spaced", "Žluťoučký kůň\n\nends with newlines\n\n"),
    ];

    for command in ["read", "get"] {
        for id in &ids {
            let out = run(&repo, &[command, id]);
            assert!(out.status.success(), "{command} failed: {out:?}");
            assert_eq!(out.stdout, stored_bytes(&repo, id), "{command} {id}");
            assert!(warning_lines(&out).is_empty(), "{command}: {out:?}");
        }
    }
}

/// The first `command` after a raw-git poison commit keeps content on stdout
/// and reports the skipped file on stderr.
fn assert_first_run_reports_skipped_file(command: &str) {
    let repo = DdbTestRepo::init();
    let id = create(&repo, "Valid", "Valid body.");
    repo.ddb().arg("reindex").assert().success();
    commit_poison_doogat(&repo);

    let out = run(&repo, &[command, &id]);

    assert!(out.status.success(), "{command} failed: {out:?}");
    assert_eq!(out.stdout, stored_bytes(&repo, &id));
    let warnings = warning_lines(&out);
    assert_eq!(warnings.len(), 1, "{out:?}");
    assert!(warnings[0].starts_with(SKIPPED_PREFIX), "{warnings:?}");
}

#[test]
fn first_read_after_malformed_commit_warns_on_stderr_only() {
    assert_first_run_reports_skipped_file("read");
}

#[test]
fn first_get_after_malformed_commit_warns_on_stderr_only() {
    assert_first_run_reports_skipped_file("get");
}

#[test]
fn first_delete_after_malformed_commit_reports_skipped_file_then_backlink() {
    let repo = DdbTestRepo::init();
    let target = create(&repo, "Target", "Target body.");
    let linker = create(&repo, "Linker", &format!("See [[{target}]]."));
    repo.ddb().arg("reindex").assert().success();
    commit_poison_doogat(&repo);

    let out = run(&repo, &["delete", &target]);

    assert!(out.status.success(), "delete failed: {out:?}");
    let warnings = warning_lines(&out);
    assert_eq!(warnings.len(), 2, "{out:?}");
    assert!(warnings[0].starts_with(SKIPPED_PREFIX), "{warnings:?}");
    assert_eq!(warnings[1], broken_backlink_line(&linker));
    assert!(out.stdout.is_empty(), "unexpected stdout: {out:?}");
    assert!(!repo.path().join(format!("ddb/{target}.md")).exists());
}

#[test]
fn unknown_id_fails_with_empty_stdout() {
    let repo = DdbTestRepo::init();
    let id = create(&repo, "Existing", "Existing body.");
    let before = stored_bytes(&repo, &id);
    // Shares every digit after the century with the existing id
    let unknown = format!("19{}", &id[2..]);

    for command in ["read", "get", "delete"] {
        let out = run(&repo, &[command, &unknown]);
        assert!(!out.status.success(), "{command} succeeded: {out:?}");
        assert!(out.stdout.is_empty(), "{command} stdout: {out:?}");
    }
    assert_eq!(stored_bytes(&repo, &id), before);
}

#[test]
fn read_and_get_of_malformed_doogat_fail_with_empty_stdout() {
    let repo = DdbTestRepo::init();
    let valid = create(&repo, "Valid", "Valid body.");
    commit_poison_doogat(&repo);

    for command in ["read", "get"] {
        let out = run(&repo, &[command, POISON_ID]);
        assert!(!out.status.success(), "{command} succeeded: {out:?}");
        assert!(out.stdout.is_empty(), "{command} stdout: {out:?}");

        let out = run(&repo, &[command, &valid]);
        assert!(out.status.success(), "{command} failed: {out:?}");
        assert_eq!(out.stdout, stored_bytes(&repo, &valid));
    }
}
