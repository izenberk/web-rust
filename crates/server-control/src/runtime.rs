//! Dual isolated Tokio runtimes (`rt-control` and `rt-workload`).

use tokio::runtime::{Builder, Runtime};

use crate::config::ServerConfig;
use crate::error::ServerControlError;
use crate::{WORKLOAD_RT_MAX_BLOCKING_THREADS, WORKLOAD_RT_WORKER_THREADS};

/// Owns the two isolated Tokio runtimes defined by the system architecture:
///
/// - `control`: hosts Axum HTTP/WebSocket I/O, the 100 ms HUD telemetry loop,
///   the multiplayer queue hub, and the independent workload timeout watchdog.
/// - `workload`: isolates blocking CPU-heavy benchmark coordination (`LoadArena::run_job`)
///   so heavy Load Arena traffic cannot starve the Control Plane.
pub struct DualRuntime {
    pub control: Runtime,
    pub workload: Runtime,
}

impl DualRuntime {
    /// Builds both `rt-control` and `rt-workload` runtimes after validating `config`.
    pub fn build(config: &ServerConfig) -> Result<Self, ServerControlError> {
        config.validate()?;

        let control = Builder::new_multi_thread()
            .worker_threads(config.control_worker_threads)
            .thread_name("rt-control")
            .enable_all()
            .build()
            .map_err(|_| ServerControlError::RuntimeBuildFailed { name: "rt-control" })?;

        let workload = Builder::new_multi_thread()
            .worker_threads(WORKLOAD_RT_WORKER_THREADS)
            .max_blocking_threads(WORKLOAD_RT_MAX_BLOCKING_THREADS)
            .thread_name("rt-workload")
            .enable_all()
            .build()
            .map_err(|_| ServerControlError::RuntimeBuildFailed {
                name: "rt-workload",
            })?;

        Ok(Self { control, workload })
    }
}
