use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("policy violation: {0}")]
    PolicyViolation(String),

    #[error("no route for intent: {kind}")]
    NoRoute { kind: String },

    #[error("tool not found: {name}")]
    ToolNotFound { name: String },

    #[error("registry conflict: tool '{name}' already registered by '{existing_owner}'")]
    RegistryConflict { name: String, existing_owner: String },

    #[error("intent parse error: {0}")]
    ParseError(String),

    #[error(transparent)]
    Json(#[from] serde_json::Error),

    #[error(transparent)]
    Other(#[from] anyhow::Error),
}
