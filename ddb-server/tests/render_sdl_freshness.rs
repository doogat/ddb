//! `render_sdl` reflects the typedefs at git HEAD, whatever the state of the
//! derived `.ddb/` index: missing, stale, updated in place, or unusable.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use ddb_core::app_contract::ApplySchemaCommand;
use ddb_core::service::DoogatService;
use ddb_server::actor::ActorHandle;
use ddb_server::events::EventBus;
use ddb_server::read_pool::ReadPool;

/// Six typedefs, so a renderer that stops after the first few is caught.
/// `sdlgadget` carries one column per data type that shapes the SDL.
const SIX_TYPES_YAML: &str = "types:
  - name: sdlwidget
    columns:
      - name: widgetlabel
        data_type: VARCHAR(255)
        zone: frontmatter
  - name: sdlgadget
    columns:
      - name: gadgetcount
        data_type: INTEGER
        zone: frontmatter
      - name: gadgetactive
        data_type: BOOLEAN
        zone: frontmatter
      - name: gadgetweight
        data_type: REAL
        zone: frontmatter
      - name: gadgetdue
        data_type: DATE
        zone: frontmatter
  - name: field-note
    singleton: true
    columns:
      - name: notestatus
        data_type: TEXT
        zone: frontmatter
  - name: sdlvalve
    columns:
      - name: valvebore
        data_type: INTEGER
        zone: frontmatter
  - name: sdlpump
    columns:
      - name: pumpname
        data_type: VARCHAR(255)
        zone: frontmatter
  - name: sdlhose
    columns:
      - name: hoselength
        data_type: REAL
        zone: frontmatter
";

/// Near-miss pair: `cogtoothpitch` shares the `cogtooth` prefix.
const COG_YAML: &str = "types:
  - name: sdlcog
    columns:
      - name: cogtooth
        data_type: VARCHAR(255)
        zone: frontmatter
";
const COG_PITCH_YAML: &str = "types:
  - name: sdlcogpitch
    columns:
      - name: cogtoothpitch
        data_type: VARCHAR(255)
        zone: frontmatter
";

/// `bookmark` alone, so it gets an older id than `bookmarks`.
const BOOKMARK_YAML: &str = "types:
  - name: bookmark
    columns:
      - name: marklink
        data_type: VARCHAR(255)
        zone: frontmatter
";
/// `BOOKMARK_YAML` plus singleton `bookmarks`. Its singular field collides with
/// the list field of `bookmark`, so typedef order is visible in the SDL.
const BOOKMARK_PAIR_YAML: &str = "types:
  - name: bookmark
    columns:
      - name: marklink
        data_type: VARCHAR(255)
        zone: frontmatter
  - name: bookmarks
    singleton: true
    columns:
      - name: shelfname
        data_type: VARCHAR(255)
        zone: frontmatter
";
/// `BOOKMARK_PAIR_YAML` plus one new column on the older typedef.
const BOOKMARK_PAIR_RATED_YAML: &str = "types:
  - name: bookmark
    columns:
      - name: marklink
        data_type: VARCHAR(255)
        zone: frontmatter
      - name: markrating
        data_type: INTEGER
        zone: frontmatter
  - name: bookmarks
    singleton: true
    columns:
      - name: shelfname
        data_type: VARCHAR(255)
        zone: frontmatter
";

/// `book-mark` after an older `bookmark`, which the test renames to `bookMark`.
const CAMEL_KEBAB_YAML: &str = "types:
  - name: bookmark
    columns:
      - name: camellink
        data_type: VARCHAR(255)
        zone: frontmatter
  - name: book-mark
    columns:
      - name: kebablink
        data_type: VARCHAR(255)
        zone: frontmatter
";

/// Apply `yaml` to the repo at `dir` through the core service.
fn apply_schema(dir: &Path, yaml: &str) {
    let mut svc = DoogatService::open(dir).expect("open repo");
    svc.apply_schema(ApplySchemaCommand {
        schema_doc: yaml.to_string(),
        dry_run: false,
        allow_destructive: false,
    })
    .expect("apply fixture schema");
}

/// Init a repo in a temp dir and apply each schema in turn.
fn repo_with(schemas: &[&str]) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    DoogatService::init(tmp.path()).expect("init repo");
    for yaml in schemas {
        apply_schema(tmp.path(), yaml);
    }
    tmp
}

/// Call `render_sdl` with a deadline, so a render that serves fails the test.
async fn render(dir: &Path) -> Result<String, String> {
    tokio::time::timeout(
        Duration::from_secs(60),
        ddb_server::schema::render_sdl(dir.to_path_buf()),
    )
    .await
    .expect("render_sdl must return without serving (timed out)")
}

/// Run the git CLI in `dir`, isolated from the user's identity and hooks.
fn git(dir: &Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(["-c", "commit.gpgsign=false"])
        .args(["-c", "core.hooksPath=/dev/null"])
        .args(args)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn head(dir: &Path) -> String {
    ddb_core::git_ops::GitRepo::open(dir)
        .expect("open git repo")
        .head_oid()
        .expect("read HEAD")
        .0
}

/// Every working-tree file and its bytes, outside `.git/` and `.ddb/`.
fn worktree_snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).expect("list dir") {
            let path = entry.expect("dir entry").path();
            let rel = path.strip_prefix(root).unwrap().to_path_buf();
            if rel == Path::new(".git") || rel == Path::new(".ddb") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.insert(rel, std::fs::read(&path).expect("read file"));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// Delete the derived index, leaving the state of a fresh clone.
///
/// The actor threads of an earlier `render_sdl` close the index a moment after
/// it returns, and Windows refuses to delete an open file, so retry for a
/// bounded time.
fn drop_index(dir: &Path) {
    let index = dir.join(".ddb");
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        match std::fs::remove_dir_all(&index) {
            Ok(()) => return,
            Err(e) if std::time::Instant::now() >= deadline => panic!("delete .ddb: {e}"),
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// Path of the only typedef file in the repo at `dir`.
fn only_typedef(dir: &Path) -> PathBuf {
    let typedefs: Vec<PathBuf> = std::fs::read_dir(dir.join("ddb/_typedef"))
        .expect("list typedefs")
        .map(|entry| entry.expect("dir entry").path())
        .collect();
    assert_eq!(typedefs.len(), 1, "one typedef expected: {typedefs:?}");
    typedefs[0].clone()
}

/// Copy the one typedef in `yaml` into the repo at `dir` and stage it with
/// plain git, as a pull would, so the service never sees the write.
fn stage_typedef(dir: &Path, yaml: &str) {
    // Typedef ids come from the clock at one per second.
    std::thread::sleep(Duration::from_millis(1100));
    let other = repo_with(&[yaml]);
    let source = only_typedef(other.path());
    let target = dir.join("ddb/_typedef").join(source.file_name().unwrap());
    assert!(!target.exists(), "the two typedefs must have different ids");
    std::fs::copy(&source, &target).expect("copy typedef");
    git(dir, &["add", "ddb/_typedef"]);
}

/// SDL built from the server's own typedef source, on a separate clone of
/// `dir`, so it neither uses nor warms the index of the repo under test.
async fn server_sdl_on_clone(dir: &Path) -> String {
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["clone", "-q", dir.to_str().unwrap(), "clone"]);
    let clone = tmp.path().join("clone");
    assert_eq!(head(&clone), head(dir), "clone must be at the same HEAD");

    let actor = ActorHandle::spawn(
        clone.clone(),
        EventBus::new(),
        ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
    )
    .expect("spawn actor");
    let type_schemas = actor.get_type_schemas().await.expect("get type schemas");
    let pool = ReadPool::new(clone, 1).expect("read pool");
    ddb_server::schema::build_schema(actor, pool, type_schemas, None)
        .expect("server schema must build")
        .sdl()
}

/// Whole identifiers in the SDL, so `cogtooth` never matches `cogtoothpitch`.
fn identifiers(sdl: &str) -> BTreeSet<String> {
    sdl.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

/// Field name to GraphQL type of object `ty`, or `None` if the SDL lacks it.
fn object_fields(sdl: &str, ty: &str) -> Option<BTreeMap<String, String>> {
    use async_graphql::parser::types::{TypeKind, TypeSystemDefinition};
    let doc = async_graphql::parser::parse_schema(sdl).expect("parse SDL");
    doc.definitions.iter().find_map(|def| match def {
        TypeSystemDefinition::Type(def) if def.node.name.node == ty => match &def.node.kind {
            TypeKind::Object(object) => Some(
                object
                    .fields
                    .iter()
                    .map(|f| (f.node.name.node.to_string(), f.node.ty.node.to_string()))
                    .collect(),
            ),
            _ => None,
        },
        _ => None,
    })
}

/// Object `ty` has each `(field, GraphQL type)` in `columns`, and the root
/// query has the list field `list_field` for it.
#[track_caller]
fn assert_typed(sdl: &str, ty: &str, list_field: &str, columns: &[(&str, &str)]) {
    let Some(fields) = object_fields(sdl, ty) else {
        panic!("SDL must define object type `{ty}`");
    };
    for (column, graphql_type) in columns {
        assert_eq!(
            fields.get(*column).map(String::as_str),
            Some(*graphql_type),
            "type of `{ty}.{column}` in {fields:?}"
        );
    }
    let query = object_fields(sdl, "Query").expect("SDL must define root Query");
    assert_eq!(
        query.get(list_field),
        Some(&format!("{ty}Connection!")),
        "root list field `{list_field}` in {:?}",
        query.keys()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn render_sdl_without_an_index_exposes_every_typedef_in_git() {
    let tmp = repo_with(&[SIX_TYPES_YAML]);
    let expected = server_sdl_on_clone(tmp.path()).await;
    drop_index(tmp.path());

    let sdl = render(tmp.path()).await.expect("render without an index");

    // Literal types: a corruption shared with the server's path would cancel
    // out in the equality below.
    let gadget = [
        ("gadgetcount", "Int"),
        ("gadgetactive", "Boolean"),
        ("gadgetweight", "Float"),
        ("gadgetdue", "String"),
    ];
    assert_typed(
        &sdl,
        "Sdlwidget",
        "sdlwidgets",
        &[("widgetlabel", "String")],
    );
    assert_typed(&sdl, "Sdlgadget", "sdlgadgets", &gadget);
    assert_typed(&sdl, "FieldNote", "fieldNotes", &[("notestatus", "String")]);
    assert_typed(&sdl, "Sdlvalve", "sdlvalves", &[("valvebore", "Int")]);
    assert_typed(&sdl, "Sdlpump", "sdlpumps", &[("pumpname", "String")]);
    assert_typed(&sdl, "Sdlhose", "sdlhoses", &[("hoselength", "Float")]);
    assert_eq!(
        sdl, expected,
        "SDL without an index must equal the server's SDL at the same HEAD"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn render_sdl_exposes_a_typedef_committed_outside_the_service() {
    let tmp = repo_with(&[COG_YAML]);
    let warm = render(tmp.path()).await.expect("render with a warm index");
    assert_typed(&warm, "Sdlcog", "sdlcogs", &[("cogtooth", "String")]);
    assert!(object_fields(&warm, "Sdlcogpitch").is_none());

    stage_typedef(tmp.path(), COG_PITCH_YAML);
    git(tmp.path(), &["commit", "-q", "-m", "add typedef"]);
    let head_before = head(tmp.path());
    let files_before = worktree_snapshot(tmp.path());
    let sdl = render(tmp.path()).await.expect("render with a stale index");

    assert_typed(&sdl, "Sdlcog", "sdlcogs", &[("cogtooth", "String")]);
    let pitch = [("cogtoothpitch", "String")];
    assert_typed(&sdl, "Sdlcogpitch", "sdlcogpitches", &pitch);
    assert_eq!(head(tmp.path()), head_before, "render must not move HEAD");
    assert_eq!(
        worktree_snapshot(tmp.path()),
        files_before,
        "render must not write into the worktree"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn render_sdl_follows_an_outside_commit_that_swaps_one_typedef_for_another() {
    let tmp = repo_with(&[COG_YAML]);
    let cog = only_typedef(tmp.path());
    let warm = render(tmp.path()).await.expect("render with a warm index");
    assert_typed(&warm, "Sdlcog", "sdlcogs", &[("cogtooth", "String")]);

    // One commit, so the number of typedefs stays the same.
    stage_typedef(tmp.path(), COG_PITCH_YAML);
    git(tmp.path(), &["rm", "-q", cog.to_str().unwrap()]);
    git(tmp.path(), &["commit", "-q", "-m", "swap typedefs"]);
    let sdl = render(tmp.path()).await.expect("render with a stale index");

    let pitch = [("cogtoothpitch", "String")];
    assert_typed(&sdl, "Sdlcogpitch", "sdlcogpitches", &pitch);
    assert!(
        object_fields(&sdl, "Sdlcog").is_none() && !identifiers(&sdl).contains("cogtooth"),
        "the removed typedef must leave the SDL:\n{sdl}"
    );
    assert_eq!(
        sdl,
        server_sdl_on_clone(tmp.path()).await,
        "SDL must equal the server's SDL at the same HEAD"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn render_sdl_surfaces_a_failed_index_rebuild_instead_of_base_sdl() {
    let tmp = repo_with(&[COG_YAML]);
    drop_index(tmp.path());
    // A directory at the lock path makes the rebuild fail.
    let lock = tmp.path().join(".ddb/ddb-rebuild.lock");
    std::fs::create_dir_all(&lock).expect("block the rebuild lock");
    let cause = std::fs::OpenOptions::new()
        .write(true)
        .open(&lock)
        .expect_err("a directory cannot be opened for writing")
        .to_string();

    match render(tmp.path()).await {
        Err(msg) => assert!(
            msg.contains(&cause) || msg.contains("ddb-rebuild.lock"),
            "the error must name the cause ({cause}) or the lock file, got: {msg}"
        ),
        Ok(_) => panic!("a failed rebuild must yield Err, got SDL"),
    }

    std::fs::remove_dir(&lock).expect("unblock the rebuild lock");
    let sdl = render(tmp.path()).await.expect("render after unblocking");
    assert_typed(&sdl, "Sdlcog", "sdlcogs", &[("cogtooth", "String")]);
}

#[tokio::test(flavor = "multi_thread")]
async fn render_sdl_surfaces_a_failed_typedef_listing_instead_of_base_sdl() {
    let tmp = repo_with(&[COG_YAML]);
    let sdl = render(tmp.path()).await.expect("render with a warm index");
    assert_typed(&sdl, "Sdlcog", "sdlcogs", &[("cogtooth", "String")]);

    // The index is at HEAD, so no rebuild runs, but it cannot be queried.
    let db = std::fs::read_dir(tmp.path().join(".ddb"))
        .expect("list .ddb")
        .map(|entry| entry.expect("dir entry").path())
        .find(|path| path.extension().is_some_and(|ext| ext == "db"))
        .expect("SQLite index file");
    rusqlite::Connection::open(db)
        .expect("open index")
        .execute_batch("ALTER TABLE doogats RENAME COLUMN path TO path_gone")
        .expect("damage index");

    match render(tmp.path()).await {
        Err(msg) => assert!(
            msg.contains("path"),
            "the error must name the missing column, got: {msg}"
        ),
        Ok(_) => panic!("a failed typedef listing must yield Err, got SDL"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn render_sdl_is_the_same_for_an_updated_and_a_rebuilt_index() {
    // The last schema changes the older typedef, so its index row is the last
    // one written.
    let tmp = repo_with(&[BOOKMARK_YAML, BOOKMARK_PAIR_YAML, BOOKMARK_PAIR_RATED_YAML]);
    let expected = server_sdl_on_clone(tmp.path()).await;
    let marks = [("marklink", "String"), ("markrating", "Int")];
    assert_typed(&expected, "Bookmark", "bookmarks", &marks);
    let shelf = [("shelfname", "String")];
    assert_typed(&expected, "Bookmarks", "bookmarkses", &shelf);
    assert!(
        identifiers(&expected).contains("bookmarks_singleton"),
        "the older `bookmark` must keep the field name `bookmarks`:\n{expected}"
    );

    let updated = render(tmp.path()).await.expect("render updated index");
    drop_index(tmp.path());
    let rebuilt = render(tmp.path()).await.expect("render rebuilt index");

    assert_eq!(
        updated, rebuilt,
        "SDL must not depend on how the index was built"
    );
    assert_eq!(
        rebuilt, expected,
        "SDL must equal the server's SDL at the same HEAD"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn render_sdl_exposes_the_older_of_two_typedefs_that_share_a_type_name() {
    // `bookMark` and `book-mark` both give the type `BookMark`, and the older
    // one wins. It sorts LAST by name, so ordering by name picks the wrong one.
    // The service lowercases names, so the camel case arrives through git.
    let tmp = repo_with(&[CAMEL_KEBAB_YAML]);
    let typedefs = worktree_snapshot(&tmp.path().join("ddb/_typedef"));
    let (older, content) = typedefs.first_key_value().expect("oldest typedef");
    let renamed =
        String::from_utf8_lossy(content).replace("title: bookmark\n", "title: bookMark\n");
    assert!(renamed.contains("title: bookMark\n"), "got:\n{renamed}");
    std::fs::write(tmp.path().join("ddb/_typedef").join(older), renamed).expect("rename typedef");
    git(tmp.path(), &["commit", "-q", "-a", "-m", "rename typedef"]);

    let updated = render(tmp.path()).await.expect("render updated index");
    drop_index(tmp.path());
    let rebuilt = render(tmp.path()).await.expect("render rebuilt index");

    for sdl in [&updated, &rebuilt] {
        let fields = object_fields(sdl, "BookMark").expect("SDL must define type BookMark");
        assert_eq!(
            fields.get("camellink").map(String::as_str),
            Some("String"),
            "the older typedef `bookMark` must win: {fields:?}"
        );
        assert!(
            !fields.contains_key("kebablink"),
            "the newer typedef `book-mark` must not win: {fields:?}"
        );
    }
    assert_eq!(
        updated, rebuilt,
        "SDL must not depend on how the index was built"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn render_sdl_keeps_valid_typedefs_next_to_malformed_ones() {
    let tmp = repo_with(&[COG_YAML]);
    // Older ids, so the malformed files come before the valid one.
    let typedefs = tmp.path().join("ddb/_typedef");
    std::fs::write(
        typedefs.join("20200101000000.md"),
        "---\nid: 20200101000000\ntitle: brokenyaml\ntype: _typedef\ncolumns: [unclosed\n---\n",
    )
    .expect("write unparseable typedef");
    std::fs::write(
        typedefs.join("20200101000001.md"),
        "---\nid: 20200101000001\ntype: _typedef\n---\n",
    )
    .expect("write typedef without a schema");
    git(tmp.path(), &["add", "ddb/_typedef"]);
    git(
        tmp.path(),
        &["commit", "-q", "-m", "add malformed typedefs"],
    );

    let sdl = render(tmp.path())
        .await
        .expect("malformed typedefs must not fail the render");

    assert_typed(&sdl, "Sdlcog", "sdlcogs", &[("cogtooth", "String")]);
}

#[tokio::test(flavor = "multi_thread")]
async fn render_sdl_ignores_an_uncommitted_typedef_edit() {
    let tmp = repo_with(&[COG_YAML]);
    let expected = server_sdl_on_clone(tmp.path()).await;
    let typedef = only_typedef(tmp.path());
    let committed = std::fs::read_to_string(&typedef).expect("read typedef");
    let edited = committed.replace("cogtooth", "cogtoothpitch");
    assert_ne!(edited, committed, "the edit must change the typedef");
    std::fs::write(&typedef, edited).expect("edit typedef");

    let warm = render(tmp.path()).await.expect("render with a warm index");
    drop_index(tmp.path());
    let rebuilt = render(tmp.path()).await.expect("render without an index");

    for sdl in [&warm, &rebuilt] {
        assert_typed(sdl, "Sdlcog", "sdlcogs", &[("cogtooth", "String")]);
        assert_eq!(*sdl, expected, "SDL must come from HEAD, not the worktree");
    }
}
