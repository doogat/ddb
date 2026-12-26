use super::*;
use crate::events::{DoogatEvent, EventKind};
use ddb_core::app_contract::DeleteResult;
use ddb_core::hlc::{append_hlc_trailer, extract_hlc};
use std::path::Path;
use std::process::Command;
use std::time::Duration;
use tokio::sync::broadcast;

#[tokio::test]
async fn dead_actor_yields_structured_error_not_panic() {
    tokio::time::timeout(Duration::from_secs(30), async {
        let tmp = tempfile::tempdir().unwrap();
        let actor = spawn_actor(tmp.path(), EventBus::new());

        // The closure panics on the actor thread, dropping the reply sender.
        let dropped = actor
            .call(
                EventIntent::None,
                ReloadIntent::Explicit(true),
                |_svc| -> ActorResult<Vec<TableSchema>> { panic!("verb crashed") },
            )
            .await;
        assert!(
            matches!(&dropped, Err(DoogatError::Validation(m)) if m == "actor dropped reply"),
            "dropped reply must map to the structured FromActorError value"
        );

        // The actor thread is gone: later calls still get a structured error.
        let after = actor
            .call(EventIntent::None, ReloadIntent::Explicit(true), |svc| {
                svc.list_type_schemas()
            })
            .await;
        assert!(
            matches!(&after, Err(DoogatError::Validation(m))
                if m == "actor stopped" || m == "actor dropped reply"),
            "a dead actor must yield a structured error"
        );
    })
    .await
    .expect("dead-actor test timed out");
}

// ---------------------------------------------------------------------------
// Event-bus emission pins for the `ActorHandle` verbs (closure + `EventIntent` +
// `IntentEmit`): each verb emits the expected events only on `Ok`. Events are compared as
// `(kind, doogat_id, doogat_type)`; timestamps are `Utc::now()` and are not
// part of the contract.

type Ev = (EventKind, String, Option<String>);

fn drain(rx: &mut broadcast::Receiver<DoogatEvent>) -> Vec<Ev> {
    let mut out = Vec::new();
    while let Ok(e) = rx.try_recv() {
        out.push((e.kind, e.doogat_id, e.doogat_type));
    }
    out
}

/// Kind and type only, for paths that necessarily touch different ids.
fn shape(events: &[Ev]) -> Vec<(EventKind, Option<String>)> {
    events
        .iter()
        .map(|(k, _, t)| (k.clone(), t.clone()))
        .collect()
}

fn id_of(z: &ParsedDoogat) -> String {
    z.meta.id.as_ref().map(ToString::to_string).unwrap()
}

fn events_for(kind: EventKind, doogats: &[ParsedDoogat]) -> Vec<Ev> {
    doogats
        .iter()
        .map(|z| (kind.clone(), id_of(z), z.meta.doogat_type.clone()))
        .collect()
}

fn item() -> Option<String> {
    Some("item".into())
}

/// Fresh actor with the `item` type registered.
async fn parity_actor(dir: &std::path::Path, bus: EventBus) -> ActorHandle {
    let actor = spawn_actor(dir, bus);
    assert!(
        actor
            .apply_schema(ITEM_SCHEMA.into(), false, false)
            .await
            .unwrap()
            .value
            .applied
    );
    actor
}

async fn new_item(actor: &ActorHandle, title: &str) -> String {
    let out = actor
        .create_doogat(
            Some(title.into()),
            Some("body".into()),
            vec![],
            item(),
            Default::default(),
            ConflictAction::default(),
        )
        .await
        .unwrap();
    id_of(&out.value)
}

fn update_input(id: &str, title: &str) -> BatchUpdateInput {
    BatchUpdateInput {
        id: id.into(),
        title: Some(title.into()),
        body: None,
        tags: None,
        doogat_type: None,
        fields: None,
        unset_fields: None,
    }
}

fn create_input(title: &str) -> BatchCreateInput {
    BatchCreateInput {
        title: Some(title.into()),
        body: Some("body".into()),
        tags: vec![],
        doogat_type: item(),
        fields: Default::default(),
        on_conflict: ConflictAction::default(),
    }
}

#[tokio::test]
async fn create_doogat_emits_one_created_event() {
    tokio::time::timeout(Duration::from_secs(60), async {
        let tmp = tempfile::tempdir().unwrap();
        let bus = EventBus::new();
        let actor = parity_actor(tmp.path(), bus.clone()).await;
        let mut rx = bus.subscribe();

        let value = actor
            .create_doogat(
                Some("intent".into()),
                Some("body".into()),
                vec![],
                item(),
                Default::default(),
                ConflictAction::default(),
            )
            .await
            .unwrap()
            .value;
        let events = drain(&mut rx);

        assert_eq!(events, events_for(EventKind::Created, &[value]));
        assert_eq!(shape(&events), vec![(EventKind::Created, item())]);
    })
    .await
    .expect("create event test timed out");
}

#[tokio::test]
async fn update_doogat_emits_one_updated_event() {
    tokio::time::timeout(Duration::from_secs(60), async {
        let tmp = tempfile::tempdir().unwrap();
        let bus = EventBus::new();
        let actor = parity_actor(tmp.path(), bus.clone()).await;
        let id = new_item(&actor, "target").await;
        let mut rx = bus.subscribe();

        actor
            .update_doogat(UpdateDoogatParams {
                id: id.clone(),
                title: Some("intent".into()),
                body: None,
                tags: None,
                doogat_type: None,
                fields: Default::default(),
                unset_fields: vec![],
            })
            .await
            .unwrap();
        let events = drain(&mut rx);

        assert_eq!(events, vec![(EventKind::Updated, id, item())]);
    })
    .await
    .expect("update event test timed out");
}

#[tokio::test]
async fn delete_doogat_emits_one_deleted_event_failed_delete_emits_none() {
    tokio::time::timeout(Duration::from_secs(60), async {
        let tmp = tempfile::tempdir().unwrap();
        let bus = EventBus::new();
        let actor = parity_actor(tmp.path(), bus.clone()).await;
        let id = new_item(&actor, "intent").await;
        let mut rx = bus.subscribe();

        actor.delete_doogat(id.clone()).await.unwrap();
        let events = drain(&mut rx);
        assert_eq!(events, vec![(EventKind::Deleted, id.clone(), item())]);

        // A failed delete (doogat already gone) emits nothing.
        assert!(actor.delete_doogat(id).await.is_err());
        assert!(
            drain(&mut rx).is_empty(),
            "a failed delete must emit no event"
        );
    })
    .await
    .expect("delete event test timed out");
}

/// Regression pin for the shared-cell mechanism: the closure resolves the type
/// before deleting (the row is gone afterward), and emission reads it back.
#[tokio::test]
async fn delete_emits_exactly_one_deleted_event_with_resolved_type() {
    tokio::time::timeout(Duration::from_secs(60), async {
        let tmp = tempfile::tempdir().unwrap();
        let bus = EventBus::new();
        let actor = parity_actor(tmp.path(), bus.clone()).await;
        let id = new_item(&actor, "doomed").await;
        let resolved = actor.get_doogat(id.clone()).await.unwrap().meta.doogat_type;
        assert_eq!(resolved, item());
        let mut rx = bus.subscribe();

        actor.delete_doogat(id.clone()).await.unwrap();

        assert_eq!(drain(&mut rx), vec![(EventKind::Deleted, id, resolved)]);
    })
    .await
    .expect("delete shared-cell test timed out");
}

// ---------------------------------------------------------------------------
// Delete output: broken backlinks and warnings. The fixtures are committed with
// raw git under fixed ids, so the actor meets them at its next freshness check.

const TARGET: &str = "20250101000001";
/// Differs from `TARGET` in the last digit only.
const DECOY: &str = "20250101000002";
const LINKER_A: &str = "20250101000011";
const LINKER_B: &str = "20250101000012";
const LINKER_C: &str = "20250101000014";
/// Links to `DECOY`, never to `TARGET`; nothing links to it.
const BYSTANDER: &str = "20250101000013";
/// Has no `type:`; nothing links to it.
const UNTYPED: &str = "20250101000015";
const POISON_PATH: &str = "ddb/29990101000000.md";

/// Run git in `dir` and return its trimmed stdout.
fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .expect("git failed to run");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn stage(dir: &Path, path: &str, content: &str) {
    std::fs::write(dir.join(path), content).unwrap();
    git(dir, &["add", "--", path]);
}

/// Commit three linkers to `TARGET`, a bystander that links to `DECOY`, and an
/// untyped doogat.
fn commit_linked_doogats(dir: &Path) {
    for (id, doogat_type, body) in [
        (TARGET, "item", "body".to_string()),
        (DECOY, "item", "body".to_string()),
        (LINKER_A, "note", format!("See [[{TARGET}]].")),
        (LINKER_B, "note", format!("See [[{TARGET}]].")),
        (LINKER_C, "note", format!("See [[{TARGET}]].")),
        (BYSTANDER, "note", format!("See [[{DECOY}]].")),
    ] {
        let content = format!("---\nid: {id}\ntitle: t{id}\ntype: {doogat_type}\n---\n{body}\n");
        stage(dir, &format!("ddb/{id}.md"), &content);
    }
    let untyped = format!("---\nid: {UNTYPED}\ntitle: untyped\n---\nbody\n");
    stage(dir, &format!("ddb/{UNTYPED}.md"), &untyped);
    git(dir, &["commit", "-m", "add linked doogats"]);
}

fn commit_poison_doogat(dir: &Path) {
    stage(dir, POISON_PATH, "---\n: invalid yaml [\n---\nbody\n");
    git(dir, &["commit", "-m", "add poison doogat"]);
}

/// The last commit is the delete of `id`: exact subject, HLC trailer, no more.
fn assert_delete_commit(dir: &Path, id: &str) {
    let message = git(dir, &["log", "-1", "--format=%B"]);
    let hlc = extract_hlc(&message).unwrap_or_else(|| panic!("no HLC trailer in: {message}"));
    assert_eq!(
        message,
        append_hlc_trailer(&format!("delete doogat {id}"), &hlc)
    );
}

/// A doogat that a `NOT NULL REFERENCES` row blocks from deletion.
async fn restricted_doogat(actor: &ActorHandle) -> String {
    for sql in [
        "CREATE TABLE parent (name VARCHAR(255) NOT NULL)",
        "CREATE TABLE blocker (parent_id VARCHAR(255) NOT NULL REFERENCES parent(id))",
        "INSERT INTO parent (name) VALUES ('kept')",
    ] {
        actor.execute_sql(sql.into()).await.unwrap();
    }
    let selected = actor.execute_sql("SELECT id FROM parent".into()).await;
    let Ok(SqlResult::Rows { rows, .. }) = selected else {
        panic!("the parent row must be selectable");
    };
    let id = rows[0][0].clone();
    let insert = format!("INSERT INTO blocker (parent_id) VALUES ('{id}')");
    actor.execute_sql(insert).await.unwrap();
    id
}

/// `(source_id, source_path)` of each broken backlink, sorted.
fn sorted_backlinks(out: &AppOutput<DeleteResult>) -> Vec<(String, String)> {
    let mut links: Vec<_> = out
        .value
        .broken_backlinks
        .iter()
        .map(|b| (b.source_id.clone(), b.source_path.clone()))
        .collect();
    links.sort();
    links
}

/// `(code, message)` of each warning, in output order.
fn warning_pairs(out: &AppOutput<DeleteResult>) -> Vec<(String, String)> {
    out.warnings
        .iter()
        .map(|w| (w.code.to_string(), w.message.clone()))
        .collect()
}

fn backlink(source: &str) -> (String, String) {
    (source.to_string(), format!("ddb/{source}.md"))
}

fn backlink_warning(source: &str) -> (String, String) {
    (
        "BROKEN_BACKLINK".to_string(),
        format!("{source} (ddb/{source}.md) still references the deleted doogat"),
    )
}

#[tokio::test]
async fn delete_returns_an_entry_and_a_warning_for_each_broken_backlink() {
    tokio::time::timeout(Duration::from_secs(60), async {
        let tmp = tempfile::tempdir().unwrap();
        let actor = spawn_actor(tmp.path(), EventBus::new());
        commit_linked_doogats(tmp.path());

        let linkers = [LINKER_A, LINKER_B, LINKER_C];
        let all = actor.delete_doogat(TARGET.into()).await.unwrap();
        assert_eq!(sorted_backlinks(&all), linkers.map(backlink));
        let mut warnings = warning_pairs(&all);
        warnings.sort();
        assert_eq!(warnings, linkers.map(backlink_warning));

        // The bystander is reported for the doogat that it does link to.
        let one = actor.delete_doogat(DECOY.into()).await.unwrap();
        assert_eq!(sorted_backlinks(&one), vec![backlink(BYSTANDER)]);
        assert_eq!(warning_pairs(&one), vec![backlink_warning(BYSTANDER)]);
    })
    .await
    .expect("delete backlink test timed out");
}

/// The first freshness check of a delete consumes the skipped-file report, so a
/// verb that drops that check's warnings loses them for good.
#[tokio::test]
async fn delete_keeps_reindex_warning_first_and_emits_one_deleted_event() {
    tokio::time::timeout(Duration::from_secs(60), async {
        let tmp = tempfile::tempdir().unwrap();
        let bus = EventBus::new();
        let actor = parity_actor(tmp.path(), bus.clone()).await;
        commit_linked_doogats(tmp.path());
        // Index the valid doogats now: only the malformed file is news to the delete.
        actor.get_doogat(DECOY.into()).await.unwrap();
        commit_poison_doogat(tmp.path());
        let mut rx = bus.subscribe();

        let out = actor.delete_doogat(DECOY.into()).await.unwrap();

        let warnings = warning_pairs(&out);
        assert_eq!(
            warnings.len(),
            2,
            "one warning per problem, got: {warnings:?}"
        );
        assert_eq!(warnings[0].0, "REINDEX_SKIPPED_FILES");
        assert!(
            warnings[0].1.contains(POISON_PATH),
            "the warning must name the skipped file, got: {warnings:?}"
        );
        assert_eq!(warnings[1], backlink_warning(BYSTANDER));
        assert_eq!(sorted_backlinks(&out), vec![backlink(BYSTANDER)]);
        assert_eq!(
            drain(&mut rx),
            vec![(EventKind::Deleted, DECOY.to_string(), item())]
        );
    })
    .await
    .expect("delete reindex-warning test timed out");
}

#[tokio::test]
async fn clean_delete_has_no_backlinks_and_no_warnings() {
    tokio::time::timeout(Duration::from_secs(60), async {
        let tmp = tempfile::tempdir().unwrap();
        let actor = spawn_actor(tmp.path(), EventBus::new());
        commit_linked_doogats(tmp.path());

        // The bystander has an outgoing link, but nothing links to it.
        let out = actor.delete_doogat(BYSTANDER.into()).await.unwrap();

        assert_eq!(sorted_backlinks(&out), vec![]);
        assert_eq!(warning_pairs(&out), vec![]);
    })
    .await
    .expect("clean delete test timed out");
}

#[tokio::test]
async fn delete_commit_subject_names_the_deleted_doogat() {
    tokio::time::timeout(Duration::from_secs(60), async {
        let tmp = tempfile::tempdir().unwrap();
        let actor = spawn_actor(tmp.path(), EventBus::new());
        commit_linked_doogats(tmp.path());

        for id in [TARGET, BYSTANDER] {
            actor.delete_doogat(id.into()).await.unwrap();
            assert_delete_commit(tmp.path(), id);
        }
    })
    .await
    .expect("delete commit-subject test timed out");
}

#[tokio::test]
async fn deleted_event_type_is_none_for_an_untyped_doogat() {
    tokio::time::timeout(Duration::from_secs(60), async {
        let tmp = tempfile::tempdir().unwrap();
        let bus = EventBus::new();
        let actor = spawn_actor(tmp.path(), bus.clone());
        commit_linked_doogats(tmp.path());
        let mut rx = bus.subscribe();

        for (id, doogat_type) in [(UNTYPED, None), (BYSTANDER, Some("note".to_string()))] {
            actor.delete_doogat(id.into()).await.unwrap();
            assert_eq!(
                drain(&mut rx),
                vec![(EventKind::Deleted, id.to_string(), doogat_type)]
            );
        }
    })
    .await
    .expect("deleted-event type test timed out");
}

#[tokio::test]
async fn restricted_delete_is_a_references_violation_and_changes_nothing() {
    tokio::time::timeout(Duration::from_secs(60), async {
        let tmp = tempfile::tempdir().unwrap();
        let bus = EventBus::new();
        let actor = spawn_actor(tmp.path(), bus.clone());
        let id = restricted_doogat(&actor).await;
        let head = git(tmp.path(), &["rev-parse", "HEAD"]);
        let mut rx = bus.subscribe();

        match actor.delete_doogat(id).await {
            Err(DoogatError::Structured { code, .. }) => assert_eq!(code, "REFERENCES_VIOLATION"),
            Err(e) => panic!("expected REFERENCES_VIOLATION, got: {e}"),
            Ok(_) => panic!("a restricted delete must fail"),
        }

        assert!(drain(&mut rx).is_empty());
        assert_eq!(git(tmp.path(), &["rev-parse", "HEAD"]), head);
    })
    .await
    .expect("restricted delete test timed out");
}

#[tokio::test]
async fn delete_of_unknown_id_is_not_found_and_changes_nothing() {
    tokio::time::timeout(Duration::from_secs(60), async {
        let tmp = tempfile::tempdir().unwrap();
        let bus = EventBus::new();
        let actor = spawn_actor(tmp.path(), bus.clone());
        commit_linked_doogats(tmp.path());
        let head = git(tmp.path(), &["rev-parse", "HEAD"]);
        let mut rx = bus.subscribe();

        let unknown = "20250101000003";
        match actor.delete_doogat(unknown.into()).await {
            Err(DoogatError::NotFound(m)) => assert!(m.contains(unknown), "got: {m}"),
            Err(e) => panic!("expected NotFound, got: {e}"),
            Ok(_) => panic!("a delete of an unknown id must fail"),
        }

        assert!(drain(&mut rx).is_empty());
        assert_eq!(git(tmp.path(), &["rev-parse", "HEAD"]), head);
    })
    .await
    .expect("unknown-id delete test timed out");
}

#[tokio::test]
async fn batch_update_emits_one_updated_event_per_doogat() {
    tokio::time::timeout(Duration::from_secs(60), async {
        let tmp = tempfile::tempdir().unwrap();
        let bus = EventBus::new();
        let actor = parity_actor(tmp.path(), bus.clone()).await;
        let a = new_item(&actor, "a").await;
        let b = new_item(&actor, "b").await;
        let mut rx = bus.subscribe();

        let updates = vec![update_input(&a, "intent"), update_input(&b, "intent")];
        let list = actor.batch_update(updates).await.unwrap();
        let events = drain(&mut rx);

        assert_eq!(events, events_for(EventKind::Updated, &list));
        assert_eq!(events.len(), 2);
    })
    .await
    .expect("batch-update event test timed out");
}

#[tokio::test]
async fn create_many_emits_one_created_event_per_doogat() {
    tokio::time::timeout(Duration::from_secs(60), async {
        let tmp = tempfile::tempdir().unwrap();
        let bus = EventBus::new();
        let actor = parity_actor(tmp.path(), bus.clone()).await;
        let mut rx = bus.subscribe();

        let inputs = vec![create_input("intent 1"), create_input("intent 2")];
        let list = actor.create_many(inputs).await.unwrap();
        let events = drain(&mut rx);

        assert_eq!(events, events_for(EventKind::Created, &list));
        assert_eq!(shape(&events), vec![(EventKind::Created, item()); 2]);
    })
    .await
    .expect("create-many event test timed out");
}

/// Fresh actor with `item` registered as a SINGLETON typedef.
async fn singleton_actor(dir: &std::path::Path, bus: EventBus) -> ActorHandle {
    let actor = parity_actor(dir, bus).await;
    let schema = format!("{ITEM_SCHEMA}    singleton: true\n");
    assert!(
        actor
            .apply_schema(schema, false, false)
            .await
            .unwrap()
            .value
            .applied
    );
    actor
}

/// Upsert creates then updates the same singleton: first call creates, second
/// call updates the same row.
#[tokio::test]
async fn upsert_singleton_emits_created_then_updated_event() {
    tokio::time::timeout(Duration::from_secs(60), async {
        let tmp = tempfile::tempdir().unwrap();
        let bus = EventBus::new();
        let actor = singleton_actor(tmp.path(), bus.clone()).await;
        let mut rx = bus.subscribe();
        let mut ids = Vec::new();
        for _ in 0..2 {
            let outcome = actor
                .upsert_singleton("item".into(), Default::default())
                .await
                .unwrap();
            ids.push(outcome.id);
        }
        let events = drain(&mut rx);

        assert_eq!(
            events,
            vec![
                (EventKind::Created, ids[0].clone(), item()),
                (EventKind::Updated, ids[1].clone(), item()),
            ]
        );
    })
    .await
    .expect("upsert event test timed out");
}

// ---------------------------------------------------------------------------
// Dropped reply per return-type family: the structured FromActorError value
// reaches the caller over the oneshot, never a panic or an "unexpected reply".

const DROPPED: &[&str] = &["actor dropped reply"];
const GONE: &[&str] = &["actor stopped", "actor dropped reply"];

fn assert_actor_error<T>(result: &ActorResult<T>, allowed: &[&str]) {
    assert!(
        matches!(result, Err(DoogatError::Validation(m)) if allowed.contains(&m.as_str())),
        "expected one of {allowed:?}"
    );
}

/// Kill the actor thread mid-verb with a closure returning `ActorResult<T>`.
async fn crash_verb<T>(actor: &ActorHandle, intent: EventIntent) -> ActorResult<T>
where
    T: Send + 'static,
    ActorResult<T>: IntentEmit + ReloadSignal,
{
    actor
        .call(intent, ReloadIntent::None, |_svc| -> ActorResult<T> {
            panic!("verb crashed")
        })
        .await
}

#[tokio::test]
async fn read_family_dropped_reply_yields_structured_error() {
    tokio::time::timeout(Duration::from_secs(30), async {
        let tmp = tempfile::tempdir().unwrap();
        let actor = spawn_actor(tmp.path(), EventBus::new());
        assert_actor_error(
            &crash_verb::<ParsedDoogat>(&actor, EventIntent::None).await,
            DROPPED,
        );
        assert_actor_error(&actor.get_doogat("20250101000000".into()).await, GONE);
    })
    .await
    .expect("read-family dropped-reply test timed out");
}

#[tokio::test]
async fn create_family_dropped_reply_yields_structured_error_and_no_event() {
    tokio::time::timeout(Duration::from_secs(30), async {
        let tmp = tempfile::tempdir().unwrap();
        let bus = EventBus::new();
        let actor = spawn_actor(tmp.path(), bus.clone());
        let mut rx = bus.subscribe();
        let dropped = crash_verb::<AppOutput<ParsedDoogat>>(&actor, EventIntent::Created).await;
        assert_actor_error(&dropped, DROPPED);
        let after = actor
            .create_doogat(
                Some("t".into()),
                None,
                vec![],
                None,
                Default::default(),
                ConflictAction::default(),
            )
            .await;
        assert_actor_error(&after, GONE);
        assert!(
            drain(&mut rx).is_empty(),
            "a crashed create must emit no event"
        );
    })
    .await
    .expect("create-family dropped-reply test timed out");
}

#[tokio::test]
async fn list_family_dropped_reply_yields_structured_error_and_no_event() {
    tokio::time::timeout(Duration::from_secs(30), async {
        let tmp = tempfile::tempdir().unwrap();
        let bus = EventBus::new();
        let actor = spawn_actor(tmp.path(), bus.clone());
        let mut rx = bus.subscribe();
        let dropped = crash_verb::<Vec<ParsedDoogat>>(&actor, EventIntent::CreateMany).await;
        assert_actor_error(&dropped, DROPPED);
        assert_actor_error(&actor.create_many(vec![create_input("t")]).await, GONE);
        assert!(
            drain(&mut rx).is_empty(),
            "a crashed create-many must emit no event"
        );
    })
    .await
    .expect("list-family dropped-reply test timed out");
}

#[tokio::test]
async fn sql_family_dropped_reply_yields_structured_error() {
    tokio::time::timeout(Duration::from_secs(30), async {
        let tmp = tempfile::tempdir().unwrap();
        let actor = spawn_actor(tmp.path(), EventBus::new());
        assert_actor_error(
            &crash_verb::<SqlResult>(&actor, EventIntent::None).await,
            DROPPED,
        );
        assert_actor_error(&actor.execute_sql("SELECT 1".into()).await, GONE);
    })
    .await
    .expect("sql-family dropped-reply test timed out");
}
