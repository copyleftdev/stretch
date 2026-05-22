use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("upstream '{server}' returned error: {message}")]
    UpstreamError { server: String, message: String },

    #[error("tool name collision: '{tool}' claimed by both '{a}' and '{b}'")]
    ToolCollision { tool: String, a: String, b: String },

    #[error("upstream '{server}' not found")]
    UnknownServer { server: String },

    #[error("upstream '{server}' connect failed: {reason}")]
    ConnectFailed { server: String, reason: String },

    #[error(transparent)]
    Http(#[from] reqwest::Error),

    #[error(transparent)]
    Json(#[from] serde_json::Error),

    #[error(transparent)]
    Core(#[from] stretch_core::Error),

    #[error(transparent)]
    Other(#[from] anyhow::Error),
}
