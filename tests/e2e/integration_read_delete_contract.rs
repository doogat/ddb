//! Read and delete contract on the raw CLI, GraphQL and REST wire shapes
//! (PRD 00175). Reads go to one shared repo. `conformance/cross_driver_read_delete.rs`
//! compares normalized outcomes instead, and unit tests in ddb-core cover FFI.

use crate::common::{stdout, DdbTestRepo, ServerGuard};
use serde_json::{json, Value};
use std::process::Output;

const TITLE: &str = "Čtení přes všechna rozhraní";
const TYPE: &str = "contract_note";
const BODY: &str = "První řádek: žluťoučký kůň\n\n日本語の行 🦀\n- poslední řádek";

fn run(repo: &DdbTestRepo, args: &[&str]) -> Output {
    repo.ddb().args(args).output().unwrap()
}

fn create(repo: &DdbTestRepo, title: &str, body: &str) -> String {
    stdout(repo, &["create", "--title", title, "--body", body])
}

fn doogat_path(id: &str) -> String {
    format!("ddb/{id}.md")
}

fn is_stored(repo: &DdbTestRepo, id: &str) -> bool {
    repo.path().join(doogat_path(id)).exists()
}

/// Contract warning lines only; stderr can also carry tracing lines.
fn warning_lines(out: &Output) -> Vec<String> {
    let mut lines: Vec<String> = String::from_utf8_lossy(&out.stderr)
        .lines()
        .filter(|l| l.starts_with("warning: "))
        .map(str::to_string)
        .collect();
    lines.sort();
    lines
}

fn graphql_read(server: &ServerGuard, id: &str) -> Value {
    server.graphql_with_vars(
        "query($id: ID!) { doogat(id: $id) { id title type body } }",
        json!({ "id": id }),
    )
}

fn graphql_delete(server: &ServerGuard, id: &str) -> Value {
    let body = server.graphql_with_vars(
        "mutation($id: ID!) { deleteDoogat(id: $id) { brokenBacklinks { sourceId sourcePath } } }",
        json!({ "id": id }),
    );
    assert!(body.get("errors").is_none(), "delete failed: {body}");
    body
}

fn rest_read(server: &ServerGuard, id: &str) -> (u16, Value) {
    let resp = server.rest_get(&format!("/doogats/{id}"));
    (resp.status().as_u16(), resp.json().expect("invalid json"))
}

fn rest_delete(server: &ServerGuard, id: &str) -> (u16, Value) {
    let resp = server.rest_delete(&format!("/doogats/{id}"));
    (resp.status().as_u16(), resp.json().expect("invalid json"))
}

/// Repo with one doogat that nothing links to, indexed.
fn repo_with_unreferenced_doogat() -> (DdbTestRepo, String) {
    let repo = DdbTestRepo::init();
    let id = create(&repo, "Unreferenced", "Nothing links here.");
    repo.ddb().arg("reindex").assert().success();
    (repo, id)
}

/// A target with two linkers, and a bystander that links to another doogat.
struct Linked {
    repo: DdbTestRepo,
    target: String,
    /// Sorted: ids are timestamps in creation order.
    linkers: [String; 2],
    bystander: String,
}

impl Linked {
    fn init() -> Self {
        let repo = DdbTestRepo::init();
        let target = create(&repo, "Target", "Target body.");
        let other = create(&repo, "Other", "Other body.");
        let first = create(&repo, "First", &format!("See [[{target}]]."));
        let second = create(&repo, "Second", &format!("Also [[{target}|Target]]."));
        let bystander = create(&repo, "Bystander", &format!("See [[{other}]]."));
        repo.ddb().arg("reindex").assert().success();
        Self {
            repo,
            target,
            linkers: [first, second],
            bystander,
        }
    }

    fn messages(&self) -> [String; 2] {
        self.linkers
            .each_ref()
            .map(|id| format!("{id} (ddb/{id}.md) still references the deleted doogat"))
    }

    /// `backlinks` is the wire list; the keys differ in case between transports.
    fn assert_backlinks(&self, backlinks: &Value, id_key: &str, path_key: &str) {
        let expected = self
            .linkers
            .each_ref()
            .map(|id| json!({ id_key: id, path_key: doogat_path(id) }));
        assert_eq!(sorted_by(backlinks, id_key), expected);
    }

    fn assert_warnings(&self, warnings: &Value) {
        let actual: Vec<(Value, Value)> = sorted_by(warnings, "message")
            .iter()
            .map(|w| (w["code"].clone(), w["message"].clone()))
            .collect();
        let expected = self
            .messages()
            .map(|message| (json!("BROKEN_BACKLINK"), json!(message)));
        assert_eq!(actual, expected);
    }

    fn assert_only_target_is_gone(&self) {
        assert!(!is_stored(&self.repo, &self.target), "target still stored");
        for id in self.linkers.iter().chain([&self.bystander]) {
            assert!(is_stored(&self.repo, id), "{id} was deleted too");
        }
    }
}

fn sorted_by(list: &Value, key: &str) -> Vec<Value> {
    let mut items = list
        .as_array()
        .unwrap_or_else(|| panic!("expected a list, got {list}"))
        .clone();
    items.sort_by_key(|item| item[key].to_string());
    items
}

/// Repo with one typed, multi-line, non-ASCII doogat, indexed.
fn repo_with_typed_doogat() -> (DdbTestRepo, String) {
    let repo = DdbTestRepo::init();
    let ddl = format!("CREATE TABLE {TYPE} (title TEXT, status TEXT)");
    repo.ddb().args(["query", &ddl]).assert().success();
    let id = stdout(
        &repo,
        &["create", "--title", TITLE, "--type", TYPE, "--body", BODY],
    );
    repo.ddb().arg("reindex").assert().success();
    (repo, id)
}

#[test]
fn integration_read_gives_the_same_doogat_on_every_transport() {
    let (repo, id) = repo_with_typed_doogat();
    let stored = std::fs::read(repo.path().join(doogat_path(&id))).unwrap();
    let expected = json!({ "id": id, "title": TITLE, "type": TYPE, "body": BODY });

    for command in ["read", "get"] {
        let out = run(&repo, &[command, &id]);
        assert!(out.status.success(), "{command} failed: {out:?}");
        assert_eq!(out.stdout, stored, "{command} changed the file bytes");
        assert!(warning_lines(&out).is_empty(), "{command}: {out:?}");

        let content = String::from_utf8(out.stdout).unwrap();
        let doogat = ddb_core::parser::parse(&content, &doogat_path(&id)).unwrap();
        let actual = json!({
            "id": doogat.meta.id.unwrap().0,
            "title": doogat.meta.title,
            "type": doogat.meta.doogat_type,
            "body": doogat.body,
        });
        assert_eq!(actual, expected, "{command}");
    }

    let server = ServerGuard::start(&repo);

    let body = graphql_read(&server, &id);
    assert!(body.get("errors").is_none(), "read failed: {body}");
    assert_eq!(body["data"]["doogat"], expected);
    assert_eq!(body["extensions"]["warnings"], json!([]));

    let (status, body) = rest_read(&server, &id);
    assert_eq!(status, 200, "{body}");
    for key in ["id", "title", "type", "body"] {
        assert_eq!(body["data"][key], expected[key], "{key} in {body}");
    }
    assert_eq!(body["warnings"], json!([]));
}

#[test]
fn integration_cli_delete_of_unreferenced_doogat_is_silent() {
    let (repo, id) = repo_with_unreferenced_doogat();

    let out = run(&repo, &["delete", &id]);

    assert_eq!(out.status.code(), Some(0), "delete failed: {out:?}");
    assert!(out.stdout.is_empty(), "unexpected stdout: {out:?}");
    assert!(warning_lines(&out).is_empty(), "{out:?}");
    assert!(!is_stored(&repo, &id));
}

#[test]
fn integration_graphql_delete_of_unreferenced_doogat_has_empty_lists() {
    let (repo, id) = repo_with_unreferenced_doogat();
    let server = ServerGuard::start(&repo);

    let body = graphql_delete(&server, &id);

    assert_eq!(body["data"]["deleteDoogat"]["brokenBacklinks"], json!([]));
    assert_eq!(body["extensions"]["warnings"], json!([]));
    assert!(!is_stored(&repo, &id));
}

#[test]
fn integration_rest_delete_of_unreferenced_doogat_has_empty_lists() {
    let (repo, id) = repo_with_unreferenced_doogat();
    let server = ServerGuard::start(&repo);

    let (status, body) = rest_delete(&server, &id);

    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body,
        json!({ "data": { "broken_backlinks": [] }, "warnings": [] })
    );
    assert!(!is_stored(&repo, &id));
}

#[test]
fn integration_cli_delete_of_referenced_doogat_names_each_linker() {
    let linked = Linked::init();

    let out = run(&linked.repo, &["delete", &linked.target]);

    assert!(out.status.success(), "delete failed: {out:?}");
    assert!(out.stdout.is_empty(), "unexpected stdout: {out:?}");
    assert_eq!(
        warning_lines(&out),
        linked
            .messages()
            .map(|message| format!("warning: BROKEN_BACKLINK: {message}"))
    );
    linked.assert_only_target_is_gone();
}

#[test]
fn integration_graphql_delete_of_referenced_doogat_names_each_linker() {
    let linked = Linked::init();
    let server = ServerGuard::start(&linked.repo);

    let body = graphql_delete(&server, &linked.target);

    let backlinks = &body["data"]["deleteDoogat"]["brokenBacklinks"];
    linked.assert_backlinks(backlinks, "sourceId", "sourcePath");
    linked.assert_warnings(&body["extensions"]["warnings"]);
    linked.assert_only_target_is_gone();
}

#[test]
fn integration_rest_delete_of_referenced_doogat_names_each_linker() {
    let linked = Linked::init();
    let server = ServerGuard::start(&linked.repo);

    let (status, body) = rest_delete(&server, &linked.target);

    assert_eq!(status, 200, "{body}");
    let backlinks = &body["data"]["broken_backlinks"];
    linked.assert_backlinks(backlinks, "source_id", "source_path");
    linked.assert_warnings(&body["warnings"]);
    linked.assert_only_target_is_gone();
}

#[test]
fn integration_cli_read_after_delete_fails_with_empty_stdout() {
    let (repo, id) = repo_with_unreferenced_doogat();
    for command in ["read", "get"] {
        assert!(run(&repo, &[command, &id]).status.success(), "{command}");
    }

    repo.ddb().args(["delete", &id]).assert().success();

    for command in ["read", "get"] {
        let out = run(&repo, &[command, &id]);
        assert!(!out.status.success(), "{command} succeeded: {out:?}");
        assert!(out.stdout.is_empty(), "{command} wrote stdout: {out:?}");
    }
}

#[test]
fn integration_graphql_read_after_delete_is_not_found() {
    let (repo, id) = repo_with_unreferenced_doogat();
    let server = ServerGuard::start(&repo);
    assert_eq!(graphql_read(&server, &id)["data"]["doogat"]["id"], id);

    graphql_delete(&server, &id);

    let body = graphql_read(&server, &id);
    assert_eq!(
        body["errors"][0]["extensions"]["code"], "NOT_FOUND",
        "{body}"
    );
}

#[test]
fn integration_rest_read_after_delete_is_not_found() {
    let (repo, id) = repo_with_unreferenced_doogat();
    let server = ServerGuard::start(&repo);
    assert_eq!(rest_read(&server, &id).0, 200);

    let (status, body) = rest_delete(&server, &id);
    assert_eq!(status, 200, "{body}");

    let (status, body) = rest_read(&server, &id);
    assert_eq!(status, 404, "{body}");
    assert_eq!(body["error"], "NOT_FOUND");
}
