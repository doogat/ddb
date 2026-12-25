use crate::common::{DdbTestRepo, ServerGuard};
use predicates::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

/// Two typedefs in one repo: proves every typedef reaches the SDL.
const TWO_TYPES_YAML: &str = "\
types:
  - name: clisdlvalve
    columns:
      - name: valvelabel
        data_type: VARCHAR(255)
        zone: frontmatter
  - name: clisdlpump
    columns:
      - name: pumpcount
        data_type: INTEGER
        zone: frontmatter
";

/// Near-miss of `valvelabel` (shared prefix) used by a second repo.
const NEAR_MISS_YAML: &str = "\
types:
  - name: clisdlvalvex
    columns:
      - name: valvelabelx
        data_type: VARCHAR(255)
        zone: frontmatter
";

/// BOOLEAN, REAL, singleton, reference and allowed-values typedefs. Together
/// they use every generated filter and result type: introspection omits types
/// nothing refers to, while the SDL still declares them.
const EVERY_TRAIT_YAML: &str = "\
types:
  - name: clisdlvalve
    columns:
      - name: valvelabel
        data_type: VARCHAR(255)
        zone: frontmatter
      - name: valvecount
        data_type: INTEGER
        zone: frontmatter
  - name: clisdlgauge
    singleton: true
    columns:
      - name: gaugeactive
        data_type: BOOLEAN
        zone: frontmatter
      - name: gaugereading
        data_type: REAL
        zone: frontmatter
      - name: gaugestate
        data_type: TEXT
        zone: frontmatter
        required: true
        allowed_values:
          - open
          - shut
      - name: gaugevalve
        data_type: VARCHAR(255)
        references: clisdlvalve
";

/// Init a repo and apply `yaml` through `ddb schema apply`.
fn repo_with(yaml: &str) -> DdbTestRepo {
    let repo = DdbTestRepo::init();
    let path = repo.path().join("desired.yaml");
    std::fs::write(&path, yaml).unwrap();
    repo.ddb()
        .args(["schema", "apply", path.to_str().unwrap()])
        .assert()
        .success();
    repo
}

/// Whole identifiers, so `valvelabel` never matches `valvelabelx`.
fn identifiers(sdl: &str) -> BTreeSet<String> {
    sdl.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

fn sdl_stdout(repo: &DdbTestRepo) -> String {
    let out = repo.ddb().args(["schema", "sdl"]).output().unwrap();
    assert!(
        out.status.success(),
        "schema sdl failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn sdl_prints_every_typedef_to_stdout_without_a_server() {
    // No `serve`, no token, no port: the command alone yields the SDL.
    let repo = repo_with(TWO_TYPES_YAML);
    let sdl = sdl_stdout(&repo);

    assert!(sdl.contains("type Query"), "missing root Query:\n{sdl}");
    assert!(
        sdl.contains("type Mutation"),
        "missing root Mutation:\n{sdl}"
    );
    let ids = identifiers(&sdl);
    assert!(ids.contains("valvelabel"), "missing valvelabel:\n{sdl}");
    assert!(ids.contains("pumpcount"), "missing pumpcount:\n{sdl}");
    assert!(
        !ids.contains("valvelabelx"),
        "near-miss field leaked:\n{sdl}"
    );
    let lower = sdl.to_lowercase();
    assert!(
        lower.contains("clisdlvalve") && lower.contains("clisdlpump"),
        "missing types:\n{sdl}"
    );
}

#[test]
fn sdl_out_writes_same_content_and_keeps_it_off_stdout() {
    let repo = repo_with(TWO_TYPES_YAML);
    let printed = sdl_stdout(&repo);
    let out_dir = tempfile::tempdir().unwrap();
    let out_path = out_dir.path().join("schema.graphql");

    let out = repo
        .ddb()
        .args(["schema", "sdl", "--out", out_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "schema sdl --out failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let written = std::fs::read_to_string(&out_path).expect("--out must create the file");
    assert_eq!(
        written.trim_end_matches('\n'),
        printed.trim_end_matches('\n'),
        "--out content must equal the stdout SDL"
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("type Query"),
        "--out must not duplicate SDL on stdout:\n{stdout}"
    );
    assert!(
        !stdout.contains("valvelabel"),
        "--out must not duplicate SDL on stdout:\n{stdout}"
    );
}

#[test]
fn sdl_on_repo_without_typedefs_prints_base_sdl() {
    let repo = DdbTestRepo::init();
    let sdl = sdl_stdout(&repo);

    assert!(sdl.contains("type Query"), "missing root Query:\n{sdl}");
    assert!(
        sdl.contains("type Mutation"),
        "missing root Mutation:\n{sdl}"
    );
    let ids = identifiers(&sdl);
    for token in ["valvelabel", "pumpcount", "valvelabelx"] {
        assert!(
            !ids.contains(token),
            "empty repo SDL exposes `{token}`:\n{sdl}"
        );
    }
}

#[test]
fn sdl_reads_the_repo_flag_not_the_cwd() {
    // Run from repo B's directory while pointing --repo at repo A.
    let a = repo_with(TWO_TYPES_YAML);
    let b = repo_with(NEAR_MISS_YAML);

    let out = a
        .ddb()
        .current_dir(b.path())
        .args(["schema", "sdl"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "schema sdl failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ids = identifiers(&String::from_utf8_lossy(&out.stdout));
    assert!(ids.contains("valvelabel"), "SDL must come from --repo A");
    assert!(
        !ids.contains("valvelabelx"),
        "SDL must not come from cwd repo B"
    );

    let b_ids = identifiers(&sdl_stdout(&b));
    assert!(b_ids.contains("valvelabelx") && !b_ids.contains("valvelabel"));
}

#[test]
fn sdl_out_to_unwritable_path_fails_loudly() {
    let repo = repo_with(TWO_TYPES_YAML);
    let out_dir = tempfile::tempdir().unwrap();
    let bad = out_dir.path().join("no-such-dir").join("schema.graphql");

    repo.ddb()
        .args(["schema", "sdl", "--out", bad.to_str().unwrap()])
        .assert()
        .failure()
        .stdout(predicate::str::contains("type Query").not());
    assert!(!bad.exists(), "a failed --out write must not leave a file");
}

#[test]
fn sdl_outside_a_repo_fails() {
    let not_repo = tempfile::tempdir().unwrap();

    DdbTestRepo::ddb_at(not_repo.path())
        .args(["schema", "sdl"])
        .assert()
        .failure()
        .stdout(predicate::str::contains("type Query").not());
}

/// `git clone` of `origin` into a new temp dir: no `.ddb/` index yet.
fn fresh_clone(origin: &DdbTestRepo) -> DdbTestRepo {
    let clone = DdbTestRepo {
        dir: tempfile::tempdir().unwrap(),
    };
    let cloned = std::process::Command::new("git")
        .args(["clone", "-q"])
        .args([origin.path(), clone.path()])
        .output()
        .unwrap();
    assert!(
        cloned.status.success(),
        "git clone failed: {}",
        String::from_utf8_lossy(&cloned.stderr)
    );
    assert!(
        !clone.path().join(".ddb").exists(),
        "a fresh clone must have no index"
    );
    clone
}

/// Type name -> member name -> type reference (empty for enum values and
/// union members).
type Shape = BTreeMap<String, BTreeMap<String, String>>;

/// Read the `Shape` out of exported SDL. The e2e crate has no GraphQL parser,
/// so this drops descriptions and argument lists, then reads line by line.
fn sdl_shape(sdl: &str) -> Shape {
    let mut depth = 0_usize;
    let mut bare = String::new();
    for c in sdl.split("\"\"\"").step_by(2).flat_map(str::chars) {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if depth == 0 => bare.push(c),
            _ => {}
        }
    }

    let mut shape = Shape::new();
    let mut open: Option<String> = None;
    for line in bare.lines().map(str::trim) {
        let mut words = line.split_whitespace();
        match (words.next(), words.next()) {
            (Some("}"), _) => open = None,
            (Some(first), second) if open.is_some() => {
                let (member, ty) = match first.strip_suffix(':') {
                    Some(member) => (member, second.expect("member type")),
                    None => (first, ""),
                };
                let members = shape.get_mut(open.as_ref().unwrap()).unwrap();
                members.insert(member.to_string(), ty.to_string());
            }
            (Some("type" | "input" | "enum" | "interface"), Some(name)) => {
                shape.insert(name.to_string(), BTreeMap::new());
                open = Some(name.to_string());
            }
            (Some("scalar"), Some(name)) => {
                shape.insert(name.to_string(), BTreeMap::new());
            }
            (Some("union"), Some(name)) => {
                let (_, types) = line.split_once('=').expect("union members");
                let members = types
                    .split('|')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(|t| (t.to_string(), String::new()))
                    .collect();
                shape.insert(name.to_string(), members);
            }
            _ => {}
        }
    }
    shape
}

/// An introspection type reference in SDL notation, e.g. `[String!]!`.
fn type_ref(ty: &serde_json::Value) -> String {
    match ty["kind"].as_str().expect("type kind") {
        "NON_NULL" => format!("{}!", type_ref(&ty["ofType"])),
        "LIST" => format!("[{}]", type_ref(&ty["ofType"])),
        _ => ty["name"].as_str().expect("named type").to_string(),
    }
}

/// The `Shape` of the schema `server` serves, minus the introspection types and
/// built-in scalars, which SDL does not declare.
fn served_shape(server: &ServerGuard) -> Shape {
    let response = server.graphql(
        "{ __schema { types {
            name
            fields(includeDeprecated: true) { name type { ...Ref } }
            inputFields { name type { ...Ref } }
            enumValues(includeDeprecated: true) { name }
            kind
            possibleTypes { name }
        } } }
        fragment Ref on __Type { kind name ofType { kind name ofType { kind name
            ofType { kind name ofType { kind name ofType { kind name } } } } } }",
    );
    assert!(
        response["errors"].is_null(),
        "introspection failed: {response}"
    );
    let mut shape = Shape::new();
    for ty in response["data"]["__schema"]["types"].as_array().unwrap() {
        let name = ty["name"].as_str().unwrap();
        if name.starts_with("__") || ["Boolean", "Float", "ID", "Int", "String"].contains(&name) {
            continue;
        }
        let mut members = BTreeMap::new();
        for key in ["fields", "inputFields", "enumValues", "possibleTypes"] {
            // Interfaces list implementers, which are not their SDL members.
            if key == "possibleTypes" && ty["kind"] != "UNION" {
                continue;
            }
            for member in ty[key].as_array().into_iter().flatten() {
                let reference = match &member["type"] {
                    serde_json::Value::Null => String::new(),
                    reference => type_ref(reference),
                };
                members.insert(member["name"].as_str().unwrap().to_string(), reference);
            }
        }
        shape.insert(name.to_string(), members);
    }
    shape
}

#[test]
fn sdl_of_a_fresh_clone_matches_the_schema_a_live_server_serves() {
    let origin = repo_with(EVERY_TRAIT_YAML);
    let offline = sdl_shape(&sdl_stdout(&fresh_clone(&origin)));
    let served_clone = fresh_clone(&origin);
    let server = ServerGuard::start(&served_clone);
    let served = served_shape(&server);

    for name in ["Query", "Clisdlvalve", "Clisdlgauge"] {
        assert!(served.contains_key(name), "server must serve `{name}`");
    }
    assert_eq!(
        offline.keys().collect::<Vec<_>>(),
        served.keys().collect::<Vec<_>>(),
        "offline and served type names differ"
    );
    for (name, members) in &served {
        assert_eq!(&offline[name], members, "members of `{name}` differ");
    }
}

#[test]
fn sdl_in_a_fresh_clone_prints_every_typedef() {
    let origin = repo_with(TWO_TYPES_YAML);
    let sdl = sdl_stdout(&fresh_clone(&origin));
    let ids = identifiers(&sdl);
    assert!(ids.contains("valvelabel"), "missing valvelabel:\n{sdl}");
    assert!(ids.contains("pumpcount"), "missing pumpcount:\n{sdl}");
}
