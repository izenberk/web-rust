//! Mission Control server binary installing `TrackingAllocator` and dual Tokio runtimes.

#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

use std::process::ExitCode;
use std::sync::Arc;

use lab_loadtest::LoadArena;
use lab_sympathy::SympathyArena;
use server_control::{
    AllocSnapshotFn, DualRuntime, RunningServer, ServerConfig, ServerControlError,
    TraceForwardLayer, new_trace_channel,
};
use telemetry_alloc::TrackingAllocator;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

#[global_allocator]
static GLOBAL_ALLOC: TrackingAllocator = TrackingAllocator::new();

fn main() -> ExitCode {
    match run_server() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("server-control fatal startup error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run_server() -> Result<(), ServerControlError> {
    let (trace_tx, _trace_keepalive) = new_trace_channel();

    let env_filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        EnvFilter::new(
            "info,server_control=info,lab_loadtest=info,lab_sympathy=info,lab_storage=info",
        )
    });

    let _ = tracing_subscriber::registry()
        .with(env_filter)
        .with(tracing_subscriber::fmt::layer().compact())
        .with(TraceForwardLayer::new(trace_tx.clone()))
        .try_init();

    let config = ServerConfig::from_env()?;
    let arena = Arc::new(LoadArena::new()?);
    let sympathy_arena = Arc::new(SympathyArena::new()?);
    tracing::info!(
        load_arena_bytes = arena.allocated_bytes(),
        sympathy_arena_bytes = sympathy_arena.allocated_bytes(),
        bind_addr = %config.bind_addr,
        control_threads = config.control_worker_threads,
        workload_max_threads = config.runner.max_worker_threads,
        "initialized pre-allocated workload arenas"
    );

    let runtimes = DualRuntime::build(&config)?;
    let workload_handle = runtimes.workload.handle().clone();
    let alloc_snapshot: AllocSnapshotFn = Arc::new(|| GLOBAL_ALLOC.snapshot());

    let outcome = runtimes.control.block_on(async move {
        let server = RunningServer::spawn_with_arenas(
            config,
            arena,
            sympathy_arena,
            alloc_snapshot,
            workload_handle,
            trace_tx,
        )
        .await?;
        wait_for_shutdown_signal().await;
        tracing::info!("shutdown signal received; stopping control plane and workload");
        server.shutdown().await;
        Ok::<(), ServerControlError>(())
    });

    drop(runtimes);
    outcome
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        let ctrl_c = async {
            let _ = tokio::signal::ctrl_c().await;
        };
        let sigterm = async {
            match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
                Ok(mut sig) => {
                    let _ = sig.recv().await;
                }
                Err(_) => std::future::pending::<()>().await,
            }
        };
        tokio::select! {
            _ = ctrl_c => {}
            _ = sigterm => {}
        }
    }

    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
