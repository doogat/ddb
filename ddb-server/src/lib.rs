pub mod actor;
pub mod auth;
pub mod capabilities;
pub mod config;
pub mod error;
pub mod events;
pub mod filter;
pub mod http_error;
pub mod maintenance;
pub mod nosql_api;
pub mod pgwire;
pub mod read_pool;
pub mod relation_filter;
pub mod reload;
pub mod rest;
pub mod schema;
#[cfg(test)]
mod test_fixtures;
pub mod warning_extension;
pub mod ws;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use arc_swap::ArcSwap;
use async_graphql::dynamic::Schema;
use async_graphql_axum::{GraphQLRequest, GraphQLResponse};
use axum::{middleware, Extension, Router};

use actor::ActorHandle;
use auth::AuthToken;
use config::ServerConfig;
use events::EventBus;

#[derive(Clone)]
struct StartTime(Instant);

/// Run the GraphQL server.
pub async fn run(
    repo_path: PathBuf,
    port: Option<u16>,
    pg_port: Option<u16>,
    bind: Option<&str>,
    playground: bool,
) -> std::io::Result<()> {
    let start_time = Instant::now();
    let cfg = ServerConfig::load(port, pg_port, bind);
    let remote_timeout = std::time::Duration::from_secs(cfg.remote_timeout_secs);
    install_remote_timeouts(remote_timeout)?;

    let token = auth::load_or_create_token(&cfg.token_file)?;
    tracing::info!(path = %cfg.token_file.display(), "auth token");
    eprintln!("auth token: {}", cfg.token_file.display());

    let attachment_root = repo_path.join("reference");
    let event_bus = EventBus::new();
    let actor = ActorHandle::spawn(repo_path.clone(), event_bus, remote_timeout)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    let read_pool = read_pool::ReadPool::new(repo_path, cfg.read_pool_size)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    tracing::info!(slots = cfg.read_pool_size, "read pool");

    let type_schemas = actor.get_type_schemas().await.unwrap_or_default();
    let type_count = type_schemas.len();

    let rest_actor = actor.clone();
    let (reloader, shared_schema) = reload::SchemaReloader::new(actor.clone(), read_pool.clone());
    actor.set_reloader(reloader.clone());
    let gql_schema =
        build_initial_schema(actor, read_pool.clone(), type_schemas, reloader.clone())?;
    reloader.store_initial(gql_schema);

    let app = build_app(
        rest_actor.clone(),
        read_pool.clone(),
        shared_schema,
        token.clone(),
        attachment_root,
        playground,
        start_time,
    );
    spawn_maintenance(&cfg, rest_actor.clone());

    let addr = format!("{}:{}", cfg.bind, cfg.port);
    tracing::info!(%addr, "listening");
    tracing::info!(count = type_count, "type schemas loaded");
    eprintln!("listening on {addr}");

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    let pg = pgwire::start(rest_actor, read_pool, token, &cfg.bind, cfg.pg_port);

    tokio::select! {
        r = axum::serve(listener, app) => r?,
        r = pg => r?,
    };
    Ok(())
}

/// Install libgit2's process-wide remote timeouts once, before any service
/// opens a repository. Startup fails if the linked libgit2 rejects them:
/// running with unbounded remote I/O is not an option.
fn install_remote_timeouts(timeout: std::time::Duration) -> std::io::Result<()> {
    static INSTALLED: std::sync::OnceLock<Result<(), String>> = std::sync::OnceLock::new();
    INSTALLED
        .get_or_init(|| {
            ddb_core::git_ops::set_libgit2_remote_timeouts(timeout).map_err(|e| e.to_string())
        })
        .clone()
        .map_err(|e| {
            std::io::Error::other(format!(
                "cannot install libgit2 remote timeouts (linked libgit2 too old?): {e}"
            ))
        })
}

fn build_initial_schema(
    actor: ActorHandle,
    read_pool: read_pool::ReadPool,
    type_schemas: Vec<ddb_core::types::TableSchema>,
    reloader: Arc<reload::SchemaReloader>,
) -> std::io::Result<Schema> {
    schema::build_schema(actor, read_pool, type_schemas, Some(reloader)).map_err(|e| {
        tracing::error!(%e, "failed to build initial GraphQL schema");
        std::io::Error::other(e)
    })
}

/// Build the combined axum router with auth, WebSocket, and health routes.
fn build_app(
    actor: ActorHandle,
    read_pool: read_pool::ReadPool,
    shared_schema: Arc<ArcSwap<Schema>>,
    token: String,
    attachment_root: PathBuf,
    playground: bool,
    start_time: Instant,
) -> Router {
    let mut auth_routes = Router::new()
        .route("/graphql", axum::routing::post(graphql_handler))
        .route(
            "/attachments/{doogat_id}/{filename}",
            axum::routing::get(serve_attachment),
        )
        .nest("/rest", rest::router())
        .nest("/nosql", nosql_api::router())
        .layer(Extension(attachment_root));

    if playground {
        let playground_token = token.clone();
        auth_routes = auth_routes.route(
            "/graphql",
            axum::routing::get(move || {
                let t = playground_token.clone();
                async move {
                    axum::response::Html(async_graphql::http::playground_source(
                        async_graphql::http::GraphQLPlaygroundConfig::new("/graphql")
                            .with_header("Authorization", &format!("Bearer {t}")),
                    ))
                }
            }),
        );
    }

    let auth_routes = auth_routes.layer(middleware::from_fn(auth::require_auth));
    let ws_routes = Router::new().route("/ws", axum::routing::get(ws::ws_handler));
    let health_routes = Router::new()
        .route("/health", axum::routing::get(health_ready))
        .route("/health/ready", axum::routing::get(health_ready))
        .route("/health/live", axum::routing::get(health_live))
        .layer(Extension(actor.clone()))
        .layer(Extension(StartTime(start_time)));

    auth_routes
        .merge(ws_routes)
        .merge(health_routes)
        .layer(Extension(AuthToken(token)))
        .layer(Extension(actor))
        .layer(Extension(read_pool))
        .layer(Extension(shared_schema))
        .layer(
            tower_http::trace::TraceLayer::new_for_http()
                .on_failure(tower_http::trace::DefaultOnFailure::new().level(tracing::Level::WARN)),
        )
}

fn spawn_maintenance(cfg: &ServerConfig, actor: ActorHandle) {
    if cfg.maintenance_enabled {
        let interval = cfg.maintenance_interval_secs;
        tokio::spawn(async move {
            maintenance::maintenance_loop(actor, interval).await;
        });
        tracing::info!(
            interval_secs = cfg.maintenance_interval_secs,
            "maintenance enabled"
        );
    }
}

async fn graphql_handler(
    Extension(schema): Extension<Arc<ArcSwap<Schema>>>,
    req: GraphQLRequest,
) -> GraphQLResponse {
    let schema = schema.load();
    schema.execute(req.into_inner()).await.into()
}

async fn serve_attachment(
    Extension(attachment_root): Extension<PathBuf>,
    axum::extract::Path((doogat_id, filename)): axum::extract::Path<(String, String)>,
) -> axum::response::Response {
    use axum::http::{header, StatusCode};
    use axum::response::IntoResponse;

    // Prevent path traversal: doogat_id must be 14 digits, filename must be clean
    let id_ok = ddb_core::types::DoogatId::is_valid_shape(&doogat_id);
    let name_ok = !filename.is_empty()
        && !filename.contains("..")
        && !filename.contains('/')
        && !filename.contains('\\');
    if !id_ok || !name_ok {
        return (StatusCode::BAD_REQUEST, "invalid path").into_response();
    }

    let file_path = attachment_root.join(&doogat_id).join(&filename);
    match tokio::fs::read(&file_path).await {
        Ok(bytes) => {
            let mime = ddb_core::types::AttachmentInfo::mime_from_filename(&filename);
            (StatusCode::OK, [(header::CONTENT_TYPE, mime)], bytes).into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND, "attachment not found").into_response(),
    }
}

async fn health_ready(
    Extension(actor): Extension<ActorHandle>,
    Extension(start): Extension<StartTime>,
) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;

    let index_reachable = actor.health_check().await.unwrap_or(false);
    let status = if index_reachable { "ok" } else { "degraded" };
    let code = if index_reachable {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };

    let body = serde_json::json!({
        "status": status,
        "version": env!("CARGO_PKG_VERSION"),
        "uptime_seconds": start.0.elapsed().as_secs(),
        "index_reachable": index_reachable,
        "capabilities": crate::capabilities::capabilities_object(),
    });

    (code, axum::Json(body)).into_response()
}

async fn health_live() -> axum::response::Response {
    use axum::response::IntoResponse;

    (
        axum::http::StatusCode::OK,
        axum::Json(serde_json::json!({"status": "ok"})),
    )
        .into_response()
}

#[cfg(test)]
mod health_ready_tests {
    use super::*;
    use crate::events::EventBus;

    async fn ready_body(started: Instant) -> serde_json::Value {
        let tmp = tempfile::tempdir().unwrap();
        ddb_core::service::DoogatService::init(tmp.path()).expect("init repo");
        let actor = ActorHandle::spawn(
            tmp.path().to_path_buf(),
            EventBus::new(),
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .expect("spawn actor");

        let response = health_ready(Extension(actor), Extension(StartTime(started))).await;
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        assert_eq!(
            response.headers()[axum::http::header::CONTENT_TYPE],
            "application/json"
        );

        use axum::response::IntoResponse;
        let body = axum::body::to_bytes(response.into_response().into_body(), usize::MAX)
            .await
            .unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    #[tokio::test]
    async fn health_ready_body_has_capabilities_object_and_exactly_five_keys() {
        let json = ready_body(Instant::now()).await;

        assert_eq!(
            json["capabilities"],
            serde_json::json!({
                "typed_orderby_base_fields": true,
                "relation_where_filters": true,
                "inline_zone_ddl": true,
                "schema_apply": true,
                "offline_sdl": true,
                "capabilities_handshake": true,
            })
        );
        let keys: std::collections::BTreeSet<&str> = json
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            std::collections::BTreeSet::from([
                "capabilities",
                "index_reachable",
                "status",
                "uptime_seconds",
                "version",
            ])
        );
    }

    #[tokio::test]
    async fn health_ready_body_keeps_version_status_index_and_uptime() {
        let json = ready_body(Instant::now() - std::time::Duration::from_secs(5)).await;

        assert_eq!(
            json["version"].as_str(),
            Some(env!("CARGO_PKG_VERSION")),
            "version key must be unchanged; got: {json}"
        );
        assert_eq!(json["status"], "ok");
        assert_eq!(json["index_reachable"], true);

        let older = ready_body(Instant::now() - std::time::Duration::from_secs(100)).await;
        for (body, seconds) in [(&json, 5.0..60.0), (&older, 100.0..160.0)] {
            let uptime = body["uptime_seconds"]
                .as_f64()
                .unwrap_or_else(|| panic!("uptime_seconds must be a number; got: {body}"));
            assert!(
                seconds.contains(&uptime),
                "uptime must be seconds since start, in {seconds:?}; got: {body}"
            );
        }
    }

    #[tokio::test]
    async fn health_ready_reports_degraded_with_full_body_when_index_is_unreachable() {
        let tmp = tempfile::tempdir().unwrap();
        ddb_core::service::DoogatService::init(tmp.path()).expect("init repo");
        let actor = ActorHandle::spawn(
            tmp.path().to_path_buf(),
            EventBus::new(),
            ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
        )
        .expect("spawn actor");
        // A panicking closure kills the actor thread, so the index check cannot answer.
        let _ = actor
            .call(
                crate::actor::EventIntent::None,
                crate::actor::ReloadIntent::None,
                |_svc| -> crate::actor::ActorResult<bool> { panic!("verb crashed") },
            )
            .await;

        let response = health_ready(Extension(actor), Extension(StartTime(Instant::now()))).await;
        assert_eq!(
            response.status(),
            axum::http::StatusCode::SERVICE_UNAVAILABLE
        );
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let mut json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let uptime = json.as_object_mut().unwrap().remove("uptime_seconds");
        assert!(uptime.is_some_and(|u| u.is_u64()));
        assert_eq!(
            json,
            serde_json::json!({
                "status": "degraded",
                "version": env!("CARGO_PKG_VERSION"),
                "index_reachable": false,
                "capabilities": {
                    "typed_orderby_base_fields": true,
                    "relation_where_filters": true,
                    "inline_zone_ddl": true,
                    "schema_apply": true,
                    "offline_sdl": true,
                    "capabilities_handshake": true,
                },
            })
        );
    }
}
