//! Axum HTTP/WebSocket router and managed `RunningServer` lifecycle handle.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use lab_loadtest::LoadArena;
use protocol_schema::{PROTOCOL_VERSION, TraceLogEvent};
use serde::Serialize;
use tokio::net::TcpListener;
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;

use crate::assets::{serve_embedded_asset, serve_embedded_index};
use crate::config::ServerConfig;
use crate::error::ServerControlError;
use crate::hub::{AllocSnapshotFn, ControlHub, run_telemetry_loop, run_workload_coordinator};
use crate::ws::ws_upgrade_handler;

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    protocol_version: u16,
    connected_peers: u32,
    queued_count: u16,
    active_job_id: Option<u64>,
}

/// Builds the Control Plane Axum router (explicit SPA routes, `/health`, `/healthz`, `/ws`, and embedded static/download assets).
pub fn build_router(hub: Arc<ControlHub>) -> Router {
    Router::new()
        .route("/", get(root_handler))
        .route("/arlog", get(root_handler))
        .route("/arlog/", get(root_handler))
        .route("/docs", get(root_handler))
        .route("/docs/", get(root_handler))
        .route("/docs/arlog", get(root_handler))
        .route("/docs/skills", get(root_handler))
        .route("/docs/mission-control", get(root_handler))
        .route("/health", get(healthz_handler))
        .route("/healthz", get(healthz_handler))
        .route("/ws", get(ws_upgrade_handler))
        .route("/{*path}", get(asset_handler))
        .with_state(hub)
}

async fn root_handler() -> Response {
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
        config.validate()?;

        let bind_addr = config.bind_addr;
        let listener = TcpListener::bind(bind_addr)
            .await
            .map_err(|_| ServerControlError::BindFailed { addr: bind_addr })?;
        let local_addr = listener
            .local_addr()
            .map_err(|_| ServerControlError::BindFailed { addr: bind_addr })?;

        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let (hub, dispatch_rx) =
            ControlHub::new(config, arena, alloc_snapshot, trace_tx, shutdown_rx.clone());

        let router = build_router(Arc::clone(&hub));

        let telemetry_task = tokio::spawn(run_telemetry_loop(Arc::clone(&hub)));
        let workload_task = tokio::spawn(run_workload_coordinator(
            Arc::clone(&hub),
            dispatch_rx,
            workload_handle,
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
        })
    }

    /// Returns a shared reference to the underlying [`ControlHub`].
    #[must_use]
    pub const fn hub(&self) -> &Arc<ControlHub> {
        &self.hub
    }

    /// Cooperatively stops any active workload, closes WebSocket viewers, and awaits all tasks.
    pub async fn shutdown(self) {
        self.hub.cancel_active_for_shutdown();
        let _ = self.shutdown_tx.send(true);
        let _ = self.server_task.await;
        let _ = self.telemetry_task.await;
        let _ = self.workload_task.await;
    }
}
