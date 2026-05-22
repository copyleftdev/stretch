use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("Anthropic API error {status}: {body}")]
    Api { status: u16, body: String },

    #[error("streaming error: {0}")]
    Stream(String),

    #[error("model does not support this feature: {0}")]
    UnsupportedFeature(String),

    #[error("tool runner loop limit exceeded ({limit} iterations)")]
    LoopLimitExceeded { limit: u32 },

    #[error("no API key — set ANTHROPIC_API_KEY")]
    NoApiKey,

    #[error(transparent)]
    Http(#[from] reqwest::Error),

    #[error(transparent)]
    Json(#[from] serde_json::Error),

    #[error(transparent)]
    Other(#[from] anyhow::Error),
}
