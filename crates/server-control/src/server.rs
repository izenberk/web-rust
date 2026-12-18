//! Axum HTTP/WebSocket router and managed `RunningServer` lifecycle handle.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use content_store::{ContentStore, MAX_ADMIN_FORM_BYTES};
use lab_consensus::RaftCluster;
use lab_loadtest::LoadArena;
use lab_storage::{WalConfig, WalEngine};
use lab_sympathy::SympathyArena;
use protocol_schema::{PROTOCOL_VERSION, RAFT_DEFAULT_SEED, TraceLogEvent};
use serde::Serialize;
use tokio::net::TcpListener;
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;
use web_ssr::{EDITORIAL_CSS_PATH, EDITORIAL_JS_PATH, STUDIO_JS_PATH};

use crate::admin_routes::{
    admin_articles_redirect_get, admin_create_article_post, admin_dashboard_get,
    admin_delete_article_post, admin_edit_about_get, admin_edit_article_get, admin_login_get,
    admin_login_post, admin_logout_post, admin_new_article_get, admin_preview_post,
    admin_update_about_post, admin_update_article_post,
};
use crate::assets::{serve_embedded_asset, serve_embedded_index};
use crate::config::ServerConfig;
use crate::editorial::{
    about_handler, article_detail_handler, article_detail_lang_handler, articles_index_handler,
    editorial_css_handler, editorial_js_handler, home_handler, permanent_redirect_response,
    robots_handler, rss_handler, sitemap_handler, studio_js_handler, tool_detail_handler,
    tools_index_handler,
};
use crate::error::ServerControlError;
use crate::hub::{AllocSnapshotFn, ControlHub, run_telemetry_loop, run_workload_coordinator};
use crate::raft_worker::run_raft_worker;
use crate::wal_worker::run_wal_worker;
use crate::ws::ws_upgrade_handler;

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    protocol_version: u16,
    connected_peers: u32,
    queued_count: u16,
    active_job_id: Option<u64>,
}

/// Builds the Control Plane Axum router:
/// - Clean SSR editorial routes (`/`, `/articles`, `/articles/{slug}`, `/tools`, `/tools/{slug}`, `/about`)
/// - Isolated interactive Systems Lab (`/lab`, `/ws`)
/// - Owner-authenticated Article Studio (`/admin/*`, fail-closed `404` when unconfigured)
/// - SEO feeds (`/robots.txt`, `/sitemap.xml`, `/rss.xml`), `308` legacy redirects, `/health`, `/healthz`, and embedded `/downloads/*` & `/assets/*`.
pub fn build_router(hub: Arc<ControlHub>) -> Router {
    let admin_router = Router::new()
        .route("/admin", get(admin_dashboard_get))
        .route("/admin/", get(admin_dashboard_get))
        .route("/admin/login", get(admin_login_get).post(admin_login_post))
        .route("/admin/logout", post(admin_logout_post))
        .route("/admin/about/edit", get(admin_edit_about_get))
        .route("/admin/about", post(admin_update_about_post))
        .route(
            "/admin/articles",
            get(admin_articles_redirect_get).post(admin_create_article_post),
        )
        .route("/admin/articles/new", get(admin_new_article_get))
        .route("/admin/articles/preview", post(admin_preview_post))
        .route("/admin/articles/{slug}/edit", get(admin_edit_article_get))
        .route("/admin/articles/{slug}", post(admin_update_article_post))
        .route(
            "/admin/articles/{slug}/delete",
            post(admin_delete_article_post),
        )
        .layer(DefaultBodyLimit::max(MAX_ADMIN_FORM_BYTES));

    Router::new()
        // Public editorial SSR routes (zero Runtime HUD, zero WS)
        .route("/", get(home_handler))
        .route("/articles", get(articles_index_handler))
        .route(
            "/articles/",
            get(|| async { permanent_redirect_response("/articles") }),
        )
        .route("/articles/{slug}", get(article_detail_handler))
        .route("/articles/{slug}/{lang}", get(article_detail_lang_handler))
        .route("/tools", get(tools_index_handler))
        .route(
            "/tools/",
            get(|| async { permanent_redirect_response("/tools") }),
        )
        .route("/tools/{slug}", get(tool_detail_handler))
        .route("/about", get(about_handler))
        .route(
            "/about/",
            get(|| async { permanent_redirect_response("/about") }),
        )
        // SEO feeds & embedded editorial assets
        .route("/robots.txt", get(robots_handler))
        .route("/sitemap.xml", get(sitemap_handler))
        .route("/rss.xml", get(rss_handler))
        .route(EDITORIAL_CSS_PATH, get(editorial_css_handler))
        .route(EDITORIAL_JS_PATH, get(editorial_js_handler))
        .route(STUDIO_JS_PATH, get(studio_js_handler))
        // Dedicated Systems Lab workspace & live telemetry WebSocket
        .route("/lab", get(lab_handler))
        .route("/lab/", get(lab_handler))
        .route("/ws", get(ws_upgrade_handler))
        // Legacy permanent redirects (308) preserving bookmarks & docs links
        .route(
            "/arlog",
            get(|| async { permanent_redirect_response("/tools/arlog") }),
        )
        .route(
            "/arlog/",
            get(|| async { permanent_redirect_response("/tools/arlog") }),
        )
        .route(
            "/docs",
            get(|| async { permanent_redirect_response("/tools") }),
        )
        .route(
            "/docs/",
            get(|| async { permanent_redirect_response("/tools") }),
        )
        .route(
            "/docs/arlog",
            get(|| async { permanent_redirect_response("/tools/arlog") }),
        )
        .route(
            "/docs/skills",
            get(|| async { permanent_redirect_response("/tools/agent-skills") }),
        )
        .route(
            "/docs/mission-control",
            get(|| async { permanent_redirect_response("/tools/mission-control") }),
        )
        // Ops health endpoints
        .route("/health", get(healthz_handler))
        .route("/healthz", get(healthz_handler))
        // Owner Article Studio
        .merge(admin_router)
        // Embedded static assets (/assets/*, /downloads/*) — unknown paths fail closed 404
        .route("/{*path}", get(asset_handler))
        .with_state(hub)
}

async fn lab_handler() -> Response {
    serve_embedded_index()
}

async fn asset_handler(uri: Uri) -> Response {
    serve_embedded_asset(uri.path())
}

async fn healthz_handler(State(hub): State<Arc<ControlHub>>) -> impl IntoResponse {
    let (connected_peers, queued_count, active_job_id) = hub.health_summary();
    let payload = HealthResponse {
        status: "ok",
        protocol_version: PROTOCOL_VERSION,
        connected_peers,
        queued_count,
        active_job_id,
    };
    match serde_json::to_string(&payload) {
        Ok(body) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json")],
            body,
        )
            .into_response(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "health encode error").into_response(),
    }
}

/// Running Control Plane server handle supporting deterministic startup and graceful shutdown.
pub struct RunningServer {
    /// Actual bound TCP address (useful when binding to port `0` in tests).
    pub local_addr: SocketAddr,
    hub: Arc<ControlHub>,
    shutdown_tx: watch::Sender<bool>,
    server_task: JoinHandle<Result<(), ServerControlError>>,
    telemetry_task: JoinHandle<()>,
    workload_task: JoinHandle<()>,
    wal_task: JoinHandle<()>,
    raft_task: JoinHandle<()>,
}

impl RunningServer {
    /// Validates `config`, binds the TCP listener, spawns the 100 ms HUD telemetry loop,
    /// the isolated workload coordinator, and the Axum HTTP/WebSocket server on the active
    /// `rt-control` runtime.
    pub async fn spawn(
        config: ServerConfig,
        arena: Arc<LoadArena>,
        alloc_snapshot: AllocSnapshotFn,
        workload_handle: tokio::runtime::Handle,
        trace_tx: broadcast::Sender<TraceLogEvent>,
    ) -> Result<Self, ServerControlError> {
        let sympathy_arena = Arc::new(SympathyArena::new()?);
        Self::spawn_with_arenas(
            config,
            arena,
            sympathy_arena,
            alloc_snapshot,
            workload_handle,
            trace_tx,
        )
        .await
    }

    /// Validates `config`, binds the TCP listener, and spawns the server using caller-provided
    /// pre-allocated [`LoadArena`] and [`SympathyArena`] instances.
    pub async fn spawn_with_arenas(
        config: ServerConfig,
        arena: Arc<LoadArena>,
        sympathy_arena: Arc<SympathyArena>,
        alloc_snapshot: AllocSnapshotFn,
        workload_handle: tokio::runtime::Handle,
        trace_tx: broadcast::Sender<TraceLogEvent>,
    ) -> Result<Self, ServerControlError> {
        config.validate()?;

        let bind_addr = config.bind_addr;
        let listener = TcpListener::bind(bind_addr)
            .await
            .map_err(|_| ServerControlError::BindFailed { addr: bind_addr })?;
        let local_addr = listener
            .local_addr()
            .map_err(|_| ServerControlError::BindFailed { addr: bind_addr })?;

        let content_store = Arc::new(
            ContentStore::load_or_seed(config.content_data_dir.clone()).map_err(|err| {
                ServerControlError::ContentStoreInit {
                    detail: err.to_string(),
                }
            })?,
        );

        let wal_engine =
            WalEngine::open(WalConfig::new(config.wal_data_dir.clone())).map_err(|err| {
                ServerControlError::WalStoreInit {
                    detail: err.to_string(),
                }
            })?;
        let initial_wal_snapshot = wal_engine.snapshot();
        if wal_engine.boot_truncated_bytes() > 0 {
            tracing::warn!(
                truncated_bytes = wal_engine.boot_truncated_bytes(),
                "binary WAL boot replay truncated damaged tail bytes"
            );
        }

        let raft_cluster = RaftCluster::new_warmed(RAFT_DEFAULT_SEED);
        let initial_raft_snapshot = raft_cluster.snapshot();

        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let (hub, dispatch_rx, wal_rx, raft_rx, viewers_active_rx) = ControlHub::new(
            config,
            arena,
            sympathy_arena,
            content_store,
            initial_wal_snapshot,
            initial_raft_snapshot,
            alloc_snapshot,
            trace_tx,
            shutdown_rx.clone(),
        );

        let router = build_router(Arc::clone(&hub));

        let telemetry_task = tokio::spawn(run_telemetry_loop(Arc::clone(&hub)));
        let workload_task = tokio::spawn(run_workload_coordinator(
            Arc::clone(&hub),
            dispatch_rx,
            workload_handle.clone(),
        ));
        let wal_task = tokio::spawn(run_wal_worker(
            Arc::clone(&hub),
            wal_engine,
            wal_rx,
            workload_handle.clone(),
        ));
        let raft_task = workload_handle.spawn(run_raft_worker(
            Arc::clone(&hub),
            raft_cluster,
            raft_rx,
            viewers_active_rx,
        ));

        let mut server_shutdown = shutdown_rx;
        let server_task = tokio::spawn(async move {
            axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(async move {
                let _ = server_shutdown.wait_for(|&stopped| stopped).await;
            })
            .await
            .map_err(|_| ServerControlError::ServeFailed)
        });

        tracing::info!(%local_addr, "mission-control server listening");

        Ok(Self {
            local_addr,
            hub,
            shutdown_tx,
            server_task,
            telemetry_task,
            workload_task,
            wal_task,
            raft_task,
        })
    }

    /// Returns a shared reference to the underlying [`ControlHub`].
    #[must_use]
    pub const fn hub(&self) -> &Arc<ControlHub> {
        &self.hub
    }

    /// Cooperatively stops any active workload, closes WebSocket viewers, and awaits all tasks.
    pub async fn shutdown(self) {
        let _ = self.shutdown_tx.send(true);
        self.hub.cancel_active_for_shutdown();
        let _ = self.server_task.await;
        let _ = self.telemetry_task.await;
        let _ = self.workload_task.await;
        let _ = self.wal_task.await;
        let _ = self.raft_task.await;
    }
}
