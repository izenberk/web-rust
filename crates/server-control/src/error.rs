//! Typed error taxonomy for `server-control`.

use std::net::SocketAddr;

use thiserror::Error;

/// Fail-closed error enum for configuration, runtime setup, and server lifecycle.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ServerControlError {
    /// A [`crate::ServerConfig`] numeric parameter violated its compile-time bounds.
    #[error("invalid server config field `{field}`: {actual} outside [{min}..={max}]")]
    InvalidConfig {
        field: &'static str,
        actual: u64,
        min: u64,
        max: u64,
    },

    /// A trusted proxy CIDR rule failed syntax or prefix-length validation.
    #[error("invalid trusted proxy CIDR at entry index {index}")]
    InvalidCidr { index: usize },

    /// Configured trusted proxy list exceeded [`crate::MAX_TRUSTED_PROXIES`].
    #[error("too many trusted proxy rules: {actual} exceeds max {max}")]
    TooManyTrustedProxies { actual: usize, max: usize },

    /// Failed to initialize the pre-allocated [`lab_loadtest::LoadArena`].
    #[error("failed to initialize load arena: {0}")]
    ArenaInit(#[from] lab_loadtest::LoadTestError),

    /// Failed to initialize the pre-allocated [`lab_sympathy::SympathyArena`].
    #[error("failed to initialize sympathy arena: {0}")]
    SympathyArenaInit(#[from] lab_sympathy::SympathyError),

    /// Failed to initialize the on-disk [`content_store::ContentStore`].
    #[error("failed to initialize content store: {detail}")]
    ContentStoreInit { detail: String },

    /// Failed to initialize the on-disk [`lab_storage::WalEngine`].
    #[error("failed to initialize binary WAL store: {detail}")]
    WalStoreInit { detail: String },

    /// Building either `rt-control` or `rt-workload` Tokio runtime failed.
    #[error("failed to build Tokio runtime `{name}`")]
    RuntimeBuildFailed { name: &'static str },

    /// Binding the HTTP/WebSocket TCP listener failed.
    #[error("failed to bind TCP listener on {addr}")]
    BindFailed { addr: SocketAddr },

    /// The Axum HTTP server terminated with an I/O error.
    #[error("HTTP server terminated with I/O error")]
    ServeFailed,
}
