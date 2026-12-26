//! Read-only connection pool for concurrent query execution.
//!
//! Routes read operations to `spawn_blocking` tasks with fresh
//! `DoogatService` handles, bypassing the single-writer actor.

use std::path::PathBuf;
use std::sync::Arc;

use ddb_core::app_contract::{AppOutput, AppSearchResult, ReadCommand, ReadResult, SearchCommand};
use ddb_core::error::DoogatError;
use ddb_core::service::DoogatService;
use ddb_core::sql_engine::SqlResult;
use ddb_core::types::{
    BrokenSequence, ListFilter, OrphanDoogat, PaginatedSearchResult, ParsedDoogat, QueryValue,
    SearchFilters, SequenceInfo, SequenceNode, StaleDoogat, Suggestion, TableSchema, TagEntry,
    TagQueryFilter, TypedListQuery, UnlinkedMention,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

type Result<T> = std::result::Result<T, DoogatError>;

/// Pool of read-only connections for concurrent query execution.
///
/// Each read acquires a semaphore permit and runs on `spawn_blocking`
/// with its own `DoogatService` handle. Write operations must still
/// go through [`crate::actor::ActorHandle`].
#[derive(Clone)]
pub struct ReadPool {
    inner: Arc<Inner>,
}

struct Inner {
    repo_path: PathBuf,
    semaphore: Arc<Semaphore>,
}

impl ReadPool {
    pub fn new(repo_path: PathBuf, pool_size: usize) -> Result<Self> {
        let pool_size = pool_size.max(1);

        Ok(Self {
            inner: Arc::new(Inner {
                repo_path,
                semaphore: Arc::new(Semaphore::new(pool_size)),
            }),
        })
    }

    pub fn default_pool_size() -> usize {
        std::thread::available_parallelism()
            .map(|n| n.get().min(4))
            .unwrap_or(2)
    }

    // --- DoogatService reads ---

    pub async fn get_doogat(&self, id: String) -> Result<AppOutput<ReadResult>> {
        self.with_service(move |svc| svc.read(ReadCommand { id }))
            .await
    }

    pub async fn get_doogats_batch(&self, ids: Vec<String>) -> Result<Vec<ParsedDoogat>> {
        self.with_service(move |svc| svc.get_doogats_batch(&ids))
            .await
    }

    pub async fn list_doogats(&self, filter: ListFilter) -> Result<Vec<ParsedDoogat>> {
        self.with_service(move |svc| svc.list_doogats_filtered(&filter))
            .await
    }

    pub async fn filtered_list(&self, q: TypedListQuery) -> Result<Vec<ParsedDoogat>> {
        self.with_service(move |svc| svc.typed_filtered_list(&q))
            .await
    }

    pub async fn get_type_schemas(&self) -> Result<Vec<TableSchema>> {
        self.with_service(move |svc| svc.list_type_schemas()).await
    }

    pub async fn execute_select(&self, sql: String) -> Result<SqlResult> {
        self.with_service_mut(move |svc| svc.execute_sql(&sql))
            .await
    }

    pub async fn search(
        &self,
        query: String,
        limit: usize,
        offset: usize,
        filters: SearchFilters,
    ) -> Result<PaginatedSearchResult> {
        self.with_service(move |svc| svc.search_paginated_filtered(&query, limit, offset, &filters))
            .await
    }

    pub async fn search_command(&self, cmd: SearchCommand) -> Result<AppOutput<AppSearchResult>> {
        self.with_service(move |svc| svc.search_command(cmd)).await
    }

    pub async fn count_doogats(
        &self,
        doogat_type: Option<String>,
        tag: Option<String>,
        backlinks_of: Option<String>,
        field_filters: Vec<(String, String)>,
    ) -> Result<i64> {
        self.with_service(move |svc| {
            svc.count_doogats_filtered(&ListFilter {
                doogat_type,
                tag,
                backlinks_of,
                field_filters,
                limit: None,
                offset: None,
                ..Default::default()
            })
        })
        .await
    }

    pub async fn get_backlinks(&self, id: String) -> Result<Vec<String>> {
        self.with_service(move |svc| svc.backlink_ids(&id)).await
    }

    pub async fn query_checkboxes(
        &self,
        state: Option<String>,
        doogat_id: Option<String>,
        limit: Option<i64>,
        offset: Option<i64>,
    ) -> Result<Vec<Vec<String>>> {
        self.with_service(move |svc| {
            let mut conditions = Vec::new();
            let mut params: Vec<QueryValue> = Vec::new();

            if let Some(s) = state {
                conditions.push(format!("c.state = ?{}", params.len() + 1));
                params.push(QueryValue::Text(s));
            }
            if let Some(id) = doogat_id {
                conditions.push(format!("c.doogat_id = ?{}", params.len() + 1));
                params.push(QueryValue::Text(id));
            }

            let where_clause = if conditions.is_empty() {
                String::new()
            } else {
                format!(" WHERE {}", conditions.join(" AND "))
            };

            let limit_clause = match (limit, offset) {
                (Some(l), Some(o)) => format!(" LIMIT {l} OFFSET {o}"),
                (Some(l), None) => format!(" LIMIT {l}"),
                (None, Some(o)) => format!(" LIMIT -1 OFFSET {o}"),
                (None, None) => String::new(),
            };

            let sql = format!(
                "SELECT c.doogat_id, z.title, c.state, c.content, c.date, c.due_date, c.line_number, c.indent_level \
                 FROM _ddb_checkboxes c \
                 JOIN doogats z ON c.doogat_id = z.id{where_clause} \
                 ORDER BY c.doogat_id DESC, c.line_number ASC{limit_clause}"
            );

            svc.query_raw_with_params(&sql, &params)
        })
        .await
    }

    pub async fn aggregate_query(
        &self,
        sql: String,
        params: Vec<QueryValue>,
    ) -> Result<Vec<String>> {
        self.with_service(move |svc| svc.aggregate_query(&sql, &params))
            .await
    }

    pub async fn aggregate_query_rows(
        &self,
        sql: String,
        params: Vec<QueryValue>,
    ) -> Result<Vec<Vec<String>>> {
        self.with_service(move |svc| svc.query_raw_with_params(&sql, &params))
            .await
    }

    // --- Discovery reads ---

    pub async fn unlinked_mentions(&self, id: String) -> Result<Vec<UnlinkedMention>> {
        self.with_service(move |svc| svc.unlinked_mentions(&id))
            .await
    }

    pub async fn suggest_links(&self, id: String, limit: usize) -> Result<Vec<Suggestion>> {
        self.with_service(move |svc| svc.suggest_links(&id, limit))
            .await
    }

    pub async fn stale_doogats(&self, type_filter: Option<String>) -> Result<Vec<StaleDoogat>> {
        self.with_service(move |svc| svc.stale_doogats(type_filter.as_deref()))
            .await
    }

    pub async fn orphan_doogats(&self, type_filter: Option<String>) -> Result<Vec<OrphanDoogat>> {
        self.with_service(move |svc| svc.orphan_doogats(type_filter.as_deref()))
            .await
    }

    pub async fn sequence_info(&self, id: String) -> Result<SequenceInfo> {
        self.with_service(move |svc| svc.sequence_info(&id)).await
    }

    pub async fn sequence_children(&self, id: String) -> Result<Vec<SequenceNode>> {
        self.with_service(move |svc| svc.sequence_children(&id))
            .await
    }

    pub async fn sequence_breadcrumb(&self, id: String) -> Result<Vec<SequenceNode>> {
        self.with_service(move |svc| svc.sequence_breadcrumb(&id))
            .await
    }

    pub async fn broken_sequences(&self) -> Result<Vec<BrokenSequence>> {
        self.with_service(move |svc| svc.broken_sequences()).await
    }

    pub async fn list_tags(&self) -> Result<Vec<(String, i64)>> {
        self.with_service(move |svc| svc.list_tags()).await
    }

    pub async fn query_tags(&self, filter: TagQueryFilter) -> Result<Vec<TagEntry>> {
        self.with_service(move |svc| svc.query_tags(&filter)).await
    }

    // --- Dispatch helpers ---

    async fn acquire(&self) -> Result<OwnedSemaphorePermit> {
        Arc::clone(&self.inner.semaphore)
            .acquire_owned()
            .await
            .map_err(|_| DoogatError::Validation("read pool closed".into()))
    }

    async fn with_service<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&DoogatService) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let permit = self.acquire().await?;
        let inner = self.inner.clone();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let mut svc = DoogatService::open(&inner.repo_path)?;
            // Actor keeps index fresh; skip integrity/staleness checks
            // to avoid PRAGMA integrity_check lock contention on Windows.
            svc.set_skip_stale_check(true);
            f(&svc)
        })
        .await
        .map_err(|e| DoogatError::Validation(format!("read task panicked: {e}")))?
    }

    async fn with_service_mut<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&mut DoogatService) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let permit = self.acquire().await?;
        let inner = self.inner.clone();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let mut svc = DoogatService::open(&inner.repo_path)?;
            svc.set_skip_stale_check(true);
            f(&mut svc)
        })
        .await
        .map_err(|e| DoogatError::Validation(format!("read task panicked: {e}")))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_fixtures::{commit_files, BYSTANDER, DECOY, TARGET, UNKNOWN};
    use ddb_core::app_contract::ReadCommand;

    #[test]
    fn default_pool_size_is_bounded() {
        let size = ReadPool::default_pool_size();
        assert!(
            (1..=4).contains(&size),
            "pool size {size} out of range 1..=4"
        );
    }

    fn setup_repo() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::TempDir::new().unwrap();
        let svc = DoogatService::init(dir.path()).unwrap();
        // Ensure index is built
        svc.reindex().unwrap();
        let path = dir.path().to_path_buf();
        (dir, path)
    }

    #[tokio::test]
    async fn read_fails_on_invalid_path() {
        let pool = ReadPool::new(PathBuf::from("/nonexistent/repo"), 2).unwrap();
        let result = pool
            .search("anything".to_string(), 10, 0, SearchFilters::default())
            .await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn get_doogat_not_found() {
        let (_dir, path) = setup_repo();
        commit_and_index(&path, &[(TARGET, &note(TARGET, "Soup", "body\n"))]);
        let pool = ReadPool::new(path, 2).unwrap();

        // `UNKNOWN` differs from the stored id in the last digit only.
        for id in [UNKNOWN, "99999999999999"] {
            let result = pool.get_doogat(id.to_string()).await;
            assert!(matches!(result, Err(DoogatError::NotFound(_))), "{id}");
        }
    }

    fn note(id: &str, title: &str, body: &str) -> String {
        format!("---\nid: {id}\ntitle: {title}\ntype: note\n---\n{body}")
    }

    /// Commit the files with raw git, then index them.
    fn commit_and_index(path: &std::path::Path, files: &[(&str, &str)]) {
        commit_files(path, files);
        DoogatService::open(path).unwrap().reindex().unwrap();
    }

    #[tokio::test]
    async fn get_doogat_returns_the_stored_file_and_its_parsed_doogat() {
        let (_dir, path) = setup_repo();
        let soup = format!("---\nid: {TARGET}\ntitle: Soup\ntype: note\ntags: [hot]\nservings: 4\n---\nSee [[{DECOY}]].\n\n\n---\n- origin:: [[{DECOY}]]\n");
        let crlf = "Cr\u{e8}me br\u{fb}l\u{e9}e\r\n\r\n  two  \r\nno final newline";
        let place = format!("---\ntype: place\ntitle: Caf\u{e9}\nid: {DECOY}\n---\n{crlf}");
        let empty = note(BYSTANDER, "Empty", "");
        let soup_body = format!("See [[{DECOY}]].\n\n");
        let place_body = crlf.replace("\r\n", "\n");
        let cases = [
            (TARGET, "Soup", "note", soup_body.as_str(), soup.as_str()),
            (DECOY, "Caf\u{e9}", "place", &place_body, &place),
            (BYSTANDER, "Empty", "note", "", &empty),
        ];
        commit_and_index(&path, &cases.map(|(id, _, _, _, raw)| (id, raw)));
        let direct = DoogatService::open(&path).unwrap();
        let pool = ReadPool::new(path, 2).unwrap();

        for (id, title, doogat_type, body, raw) in cases {
            let out = pool.get_doogat(id.to_string()).await.unwrap();

            assert_eq!(out.value.raw_content, raw);
            let doogat = &out.value.doogat;
            assert_eq!(doogat.meta.id.as_ref().map(|z| z.0.as_str()), Some(id));
            assert_eq!(doogat.meta.title.as_deref(), Some(title));
            assert_eq!(doogat.meta.doogat_type.as_deref(), Some(doogat_type));
            assert_eq!(doogat.body, body);
            assert_eq!(doogat.path, format!("ddb/{id}.md"));
            assert!(doogat.updated_at.is_some(), "{id} has no updated_at");
            // Every other member is the one that a direct read gives.
            let expected = direct.read(ReadCommand { id: id.into() }).unwrap();
            assert_eq!(
                serde_json::to_value(doogat).unwrap(),
                serde_json::to_value(&expected.value.doogat).unwrap()
            );
            assert!(out.warnings.is_empty(), "a pooled read has no warnings");
        }
    }

    #[tokio::test]
    async fn get_doogat_reports_only_a_missing_doogat_as_not_found() {
        let no_repo = ReadPool::new(PathBuf::from("/nonexistent/repo"), 1).unwrap();
        let (_dir, path) = setup_repo();
        commit_and_index(&path, &[(TARGET, &note(TARGET, "Soup", "body\n"))]);
        // Indexed, but its newer committed content does not parse.
        commit_files(&path, &[(TARGET, "---\n: invalid yaml [\n---\nbody\n")]);
        let malformed = ReadPool::new(path, 1).unwrap();

        for (case, pool) in [("no repository", no_repo), ("malformed file", malformed)] {
            let Err(e) = pool.get_doogat(TARGET.to_string()).await else {
                panic!("{case}: the read must fail");
            };
            assert!(!matches!(e, DoogatError::NotFound(_)), "{case}: {e}");
        }
    }

    /// The writer refreshes the index; a pool reader skips the freshness check.
    #[tokio::test]
    async fn get_doogat_does_not_refresh_the_index() {
        let (_dir, path) = setup_repo();
        commit_and_index(&path, &[(TARGET, &note(TARGET, "Soup", "body\n"))]);
        commit_files(&path, &[(DECOY, &note(DECOY, "Late", "body\n"))]);
        let pool = ReadPool::new(path.clone(), 2).unwrap();

        let unindexed = pool.get_doogat(DECOY.to_string()).await;
        assert!(matches!(unindexed, Err(DoogatError::NotFound(_))));
        assert!(pool.get_doogat(TARGET.to_string()).await.is_ok());

        DoogatService::open(&path).unwrap().reindex().unwrap();
        assert!(pool.get_doogat(DECOY.to_string()).await.is_ok());
    }

    #[tokio::test]
    async fn get_doogat_ignores_an_uncommitted_change_of_the_file() {
        let (_dir, path) = setup_repo();
        let committed = note(TARGET, "Committed", "old body\n");
        commit_and_index(&path, &[(TARGET, &committed)]);
        let edited = note(TARGET, "Edited", "new body\n");
        std::fs::write(path.join(format!("ddb/{TARGET}.md")), edited).unwrap();
        let pool = ReadPool::new(path, 2).unwrap();

        let out = pool.get_doogat(TARGET.to_string()).await.unwrap();

        assert_eq!(out.value.raw_content, committed);
        assert_eq!(
            out.value.doogat.meta.title.as_deref(),
            Some("Committed"),
            "the parsed doogat must come from the same file"
        );
    }

    #[tokio::test]
    async fn search_empty_repo() {
        let (_dir, path) = setup_repo();
        let pool = ReadPool::new(path, 2).unwrap();
        let result = pool
            .search("anything".to_string(), 10, 0, SearchFilters::default())
            .await
            .unwrap();
        assert!(result.hits.is_empty());
        assert_eq!(result.total_count, 0);
    }

    #[tokio::test]
    async fn count_doogats_empty_repo() {
        let (_dir, path) = setup_repo();
        let pool = ReadPool::new(path, 2).unwrap();
        let count = pool.count_doogats(None, None, None, vec![]).await.unwrap();
        assert_eq!(count, 0);
    }

    #[tokio::test]
    async fn concurrent_reads_succeed() {
        let (_dir, path) = setup_repo();
        let pool = ReadPool::new(path, 4).unwrap();

        // Fire 8 concurrent searches — all should succeed
        let mut handles = Vec::new();
        for i in 0..8 {
            let p = pool.clone();
            handles.push(tokio::spawn(async move {
                p.search(format!("query{i}"), 10, 0, SearchFilters::default())
                    .await
            }));
        }
        for h in handles {
            let result = h.await.unwrap();
            assert!(result.is_ok());
        }
    }

    #[tokio::test]
    async fn execute_select_works() {
        let (_dir, path) = setup_repo();
        let pool = ReadPool::new(path, 2).unwrap();
        let result = pool
            .execute_select("SELECT 1 AS n".to_string())
            .await
            .unwrap();
        match result {
            SqlResult::Rows { rows, columns, .. } => {
                assert_eq!(columns, vec!["n"]);
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0][0], "1");
            }
            _ => panic!("expected Rows result"),
        }
    }

    #[tokio::test]
    async fn backlinks_empty() {
        let (_dir, path) = setup_repo();
        let pool = ReadPool::new(path, 2).unwrap();
        let links = pool
            .get_backlinks("20260101000000".to_string())
            .await
            .unwrap();
        assert!(links.is_empty());
    }

    #[tokio::test]
    async fn read_after_write_visible() {
        let (_dir, path) = setup_repo();

        // Write a doogat via DoogatService (the writer path)
        let svc = DoogatService::open(&path).unwrap();
        let id = svc
            .create_doogat("ReadAfterWrite", &[], Some("note"), "Body text.")
            .unwrap();

        // Read via ReadPool — should see the write immediately (WAL)
        let pool = ReadPool::new(path, 2).unwrap();
        let result = pool.get_doogat(id.clone()).await.unwrap();
        let meta = &result.value.doogat.meta;
        assert_eq!(meta.id.as_ref().map(|z| z.0.as_str()), Some(id.as_str()));
        assert_eq!(meta.title.as_deref(), Some("ReadAfterWrite"));
    }

    // --- search_command (app-contract facade through the pool) ---

    use ddb_core::app_contract::{PageRequest, SearchCommand};

    fn search_cmd(
        query: &str,
        limit: usize,
        offset: usize,
        types: Option<Vec<&str>>,
        tag: Option<&str>,
    ) -> SearchCommand {
        SearchCommand {
            query: query.to_string(),
            page: PageRequest { limit, offset },
            types: types.map(|t| t.into_iter().map(str::to_string).collect()),
            tag: tag.map(str::to_string),
        }
    }

    /// Three doogats sharing `poolterm`, differing in type and tags.
    /// Returns (soup_id, cake_id, note_id).
    fn seed_search_fixtures(path: &std::path::Path) -> (String, String, String) {
        let svc = DoogatService::open(path).unwrap();
        let soup = svc
            .create_doogat(
                "Soup",
                &["dinner".to_string()],
                Some("recipe"),
                "poolterm soup",
            )
            .unwrap();
        let cake = svc
            .create_doogat(
                "Cake",
                &["dinner".to_string(), "sweet".to_string()],
                Some("dessert"),
                "poolterm cake",
            )
            .unwrap();
        let note = svc
            .create_doogat("Note", &[], None, "poolterm note")
            .unwrap();
        (soup, cake, note)
    }

    fn sorted_hit_ids(items: &[ddb_core::types::SearchResult]) -> Vec<String> {
        let mut ids: Vec<String> = items.iter().map(|h| h.id.clone()).collect();
        ids.sort();
        ids
    }

    #[tokio::test]
    async fn search_command_through_pool_matches_direct_service_output() {
        let (_dir, path) = setup_repo();
        seed_search_fixtures(&path);

        let direct = DoogatService::open(&path)
            .unwrap()
            .search_command(search_cmd("poolterm", 10, 0, None, None))
            .unwrap();
        let pool = ReadPool::new(path, 2).unwrap();
        let pooled = pool
            .search_command(search_cmd("poolterm", 10, 0, None, None))
            .await
            .expect("search_command through the pool must succeed");

        assert_eq!(pooled.value.total, 3);
        assert_eq!(pooled.value.total, direct.value.total);
        assert_eq!(pooled.value.query, "poolterm");
        assert_eq!(pooled.value.query, direct.value.query);
        assert_eq!(pooled.value.items.len(), direct.value.items.len());
        for (p, d) in pooled.value.items.iter().zip(direct.value.items.iter()) {
            assert_eq!(p.id, d.id, "id changed through the pool");
            assert_eq!(p.title, d.title, "title changed through the pool");
            assert_eq!(p.path, d.path, "path changed through the pool");
            assert_eq!(p.snippet, d.snippet, "snippet changed through the pool");
            assert_eq!(p.rank, d.rank, "rank changed through the pool");
            assert_eq!(p.updated_at, d.updated_at, "updated_at changed");
            assert_eq!(p.tags, d.tags, "tags changed through the pool");
            assert_eq!(p.doogat_type, d.doogat_type, "doogat_type changed");
            assert_eq!(p.fields, d.fields, "fields changed through the pool");
            assert_eq!(p.created_at, d.created_at, "created_at changed");
        }
        assert!(
            pooled.warnings.is_empty(),
            "a clean index must produce no warnings through the pool"
        );
    }

    #[tokio::test]
    async fn search_command_through_pool_applies_types_filter() {
        let (_dir, path) = setup_repo();
        let (soup, _cake, _note) = seed_search_fixtures(&path);
        let pool = ReadPool::new(path, 2).unwrap();

        let out = pool
            .search_command(search_cmd("poolterm", 10, 0, Some(vec!["recipe"]), None))
            .await
            .unwrap();

        assert_eq!(sorted_hit_ids(&out.value.items), vec![soup]);
        assert_eq!(out.value.total, 1, "total must respect the types filter");
    }

    #[tokio::test]
    async fn search_command_through_pool_applies_tag_filter() {
        let (_dir, path) = setup_repo();
        let (_soup, cake, _note) = seed_search_fixtures(&path);
        let pool = ReadPool::new(path, 2).unwrap();

        let out = pool
            .search_command(search_cmd("poolterm", 10, 0, None, Some("sweet")))
            .await
            .unwrap();

        assert_eq!(sorted_hit_ids(&out.value.items), vec![cake]);
        assert_eq!(out.value.total, 1, "total must respect the tag filter");
    }

    #[tokio::test]
    async fn search_command_through_pool_honours_page_and_reports_full_total() {
        let (_dir, path) = setup_repo();
        seed_search_fixtures(&path);
        let pool = ReadPool::new(path, 2).unwrap();

        let first = pool
            .search_command(search_cmd("poolterm", 2, 0, None, None))
            .await
            .unwrap();
        let second = pool
            .search_command(search_cmd("poolterm", 2, 2, None, None))
            .await
            .unwrap();

        assert_eq!(first.value.items.len(), 2, "limit 2 caps the first page");
        assert_eq!(second.value.items.len(), 1, "offset 2 leaves one hit");
        assert_eq!(first.value.total, 3, "total is the full match count");
        assert_eq!(second.value.total, 3, "total is the full match count");
        let mut all: Vec<String> = first
            .value
            .items
            .iter()
            .chain(second.value.items.iter())
            .map(|h| h.id.clone())
            .collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 3, "the two pages must not overlap");
    }

    #[tokio::test]
    async fn search_command_through_pool_fails_on_invalid_path() {
        let pool = ReadPool::new(PathBuf::from("/nonexistent/repo"), 2).unwrap();
        let result = pool
            .search_command(search_cmd("anything", 10, 0, None, None))
            .await;
        assert!(result.is_err(), "an unopenable repo must surface an error");
    }

    #[tokio::test]
    async fn pool_exhaustion_queues_reads() {
        let (_dir, path) = setup_repo();
        // Pool of 1 — second read must queue behind the first
        let pool = ReadPool::new(path, 1).unwrap();

        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let p1 = pool.clone();
        // Occupy the single slot with a blocking service call
        let slow = tokio::spawn(async move {
            p1.with_service(move |svc| {
                // Hold the permit until signaled
                rx.blocking_recv().ok();
                svc.search("hold").map(|_| ())
            })
            .await
        });

        // Give the slow task time to acquire the permit
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        // This read should queue (not error) and complete once the slot frees
        let p2 = pool.clone();
        let queued = tokio::spawn(async move {
            p2.search("queued".into(), 10, 0, SearchFilters::default())
                .await
        });

        // Release the slow task
        tx.send(()).unwrap();
        slow.await.unwrap().unwrap();

        // Queued read should now complete
        let result = tokio::time::timeout(std::time::Duration::from_secs(5), queued)
            .await
            .expect("queued read timed out")
            .unwrap();
        assert!(result.is_ok());
    }
}
