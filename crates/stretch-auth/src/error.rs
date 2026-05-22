use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("token invalid: {0}")]
    InvalidToken(String),

    #[error("token expired")]
    TokenExpired,

    #[error("permission denied: need '{required}' on '{resource}'")]
    PermissionDenied { required: String, resource: String },

    #[error("role not found: {0}")]
    RoleNotFound(String),

    #[error("secret not found: {key}")]
    SecretNotFound { key: String },

    #[error("JWKS fetch failed: {0}")]
    JwksFetchFailed(String),

    #[error(transparent)]
    Jwt(#[from] jsonwebtoken::errors::Error),

    #[error(transparent)]
    Http(#[from] reqwest::Error),

    #[error(transparent)]
    Json(#[from] serde_json::Error),

    #[error(transparent)]
    Other(#[from] anyhow::Error),
}
