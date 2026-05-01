use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid arguments: {0}")]
    BadArgs(String),

    #[error("permission denied: {0}")]
    PermissionDenied(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("cancelled")]
    Cancelled,

    #[error("internal: {0}")]
    Internal(String),

    #[error(transparent)]
    Host(#[from] carbon_plugin::Error),

    #[error(transparent)]
    Config(#[from] carbon_plugin::ConfigError),

    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

impl Error {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::BadArgs(_)          => "bad_args",
            Self::PermissionDenied(_) => "permission_denied",
            Self::NotFound(_)         => "not_found",
            Self::Cancelled           => "cancelled",
            Self::Internal(_) | Self::Host(_) | Self::Config(_) | Self::Io(_) => "internal",
        }
    }
}

impl From<Error> for carbon_plugin::Reply {
    fn from(err: Error) -> Self {
        carbon_plugin::Reply::error(err.kind(), err.to_string())
    }
}
