//! Plugin error type.
//!
//! Implements `From<…>` for the common host-shaped errors and
//! `Into<carbon_plugin::Reply>` so command handlers can `?` freely
//! and the host receives a structured ErrorEnvelope (see
//! ../../../docs/03-ipc-protocol.md §3).

use thiserror::Error;

/// Plugin-local Result alias. Don't reach for `std::result::Result` in
/// command bodies — use this so `?` carries the right error.
pub type Result<T> = std::result::Result<T, Error>;

/// {{plugin_name}}'s error set.
///
/// The variants align loosely with the reserved `kind` values in the
/// IPC error envelope — `BadArgs` becomes `kind: "bad_args"`,
/// `PermissionDenied` becomes `kind: "permission_denied"`, etc.
/// `Internal` is the catch-all for "this shouldn't have happened".
#[derive(Debug, Error)]
pub enum Error {
    /// Caller's args failed validation. Maps to `kind: "bad_args"`.
    #[error("invalid arguments: {0}")]
    BadArgs(String),

    /// Required capability missing — surfaced from a command, not init.
    #[error("permission denied: {0}")]
    PermissionDenied(String),

    /// Resource the caller asked for doesn't exist.
    #[error("not found: {0}")]
    NotFound(String),

    /// Caller sent a HandleId we don't know (or know is stale).
    #[error("invalid handle: {0}")]
    BadHandle(String),

    /// Cancellation observed mid-command; we returned cooperatively.
    #[error("cancelled")]
    Cancelled,

    /// Catch-all. Prefer a more specific variant when you can.
    #[error("internal: {0}")]
    Internal(String),

    /// Configuration mismatch between host and plugin (rare in prod).
    #[error("config error: {0}")]
    Config(#[from] carbon_plugin::ConfigError),

    /// Bubbled up from a host call.
    #[error(transparent)]
    Host(#[from] carbon_plugin::Error),

    /// Bubbled up from MessagePack codec.
    #[error("codec: {0}")]
    Codec(#[from] carbon_plugin::CodecError),
}

impl Error {
    /// Stable kind string used in the wire ErrorEnvelope. Keep this in
    /// sync with the reserved set in docs/03-ipc-protocol.md §3.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::BadArgs(_)          => "bad_args",
            Self::PermissionDenied(_) => "permission_denied",
            Self::NotFound(_)         => "not_found",
            Self::BadHandle(_)        => "bad_handle",
            Self::Cancelled           => "cancelled",
            Self::Internal(_)         => "internal",
            Self::Config(_)           => "config",
            Self::Host(_)             => "internal",
            Self::Codec(_)            => "bad_args",
        }
    }
}

impl From<Error> for carbon_plugin::Reply {
    fn from(err: Error) -> Self {
        carbon_plugin::Reply::error(err.kind(), err.to_string())
    }
}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Self::Internal(format!("io: {err}"))
    }
}
