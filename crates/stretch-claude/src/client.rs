use crate::{
    error::{Error, Result},
    models::{Effort, Message, Model},
};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;
use tracing::{debug, instrument, warn};

const ANTHROPIC_API_BASE: &str = "https://api.anthropic.com/v1";
const ANTHROPIC_VERSION: &str = "2023-06-01";
// Beta headers for features in use
const BETA_HEADERS: &str = "interleaved-thinking-2025-05-14,tool-runner-2025-07-01,compact-2026-01-12";
const DEFAULT_MAX_TOKENS: u32 = 16_000;

#[derive(Debug, Clone)]
pub struct ClaudeClient {
    http: Client,
    api_key: String,
    default_model: Model,
}

impl ClaudeClient {
    pub fn new(api_key: impl Into<String>) -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(300))
            .build()
            .expect("reqwest client build");
        Self {
            http,
            api_key: api_key.into(),
            default_model: Model::default(),
        }
    }

    pub fn from_env() -> Result<Self> {
        let key = std::env::var("ANTHROPIC_API_KEY").map_err(|_| Error::NoApiKey)?;
        Ok(Self::new(key))
    }

    pub fn with_model(mut self, model: Model) -> Self {
        self.default_model = model;
        self
    }

    /// Non-streaming message — for short, bounded responses.
    #[instrument(skip(self, messages), fields(model = %self.default_model))]
    pub async fn message(&self, messages: Vec<Message>, opts: MessageOptions) -> Result<Response> {
        let body = self.build_request_body(messages, opts)?;
        debug!(body = ?body, "sending message request");

        let resp = self
            .http
            .post(format!("{ANTHROPIC_API_BASE}/messages"))
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .header("anthropic-beta", BETA_HEADERS)
            .json(&body)
            .send()
            .await?;

        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            warn!(status, %body, "API error");
            return Err(Error::Api { status, body });
        }

        let response: Response = resp.json().await?;
        Ok(response)
    }

    fn build_request_body(&self, messages: Vec<Message>, opts: MessageOptions) -> Result<Value> {
        let mut body = serde_json::json!({
            "model": self.default_model.as_str(),
            "max_tokens": opts.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS),
            "messages": messages,
        });

        if let Some(system) = opts.system {
            body["system"] = Value::String(system);
        }

        // Adaptive thinking — Opus 4.7 only supports this mode
        if self.default_model.supports_thinking() {
            body["thinking"] = serde_json::json!({ "type": "adaptive" });
            // Show summarized thinking so streaming users see reasoning progress
            body["thinking"]["display"] = Value::String("summarized".into());
        }

        // Effort — xhigh is the sweet spot for Opus 4.7 agentic work
        if self.default_model.supports_effort() {
            let effort = opts.effort.unwrap_or(match self.default_model {
                Model::Opus47 => Effort::Xhigh,
                _ => Effort::High,
            });
            body["output_config"] = serde_json::json!({ "effort": effort });
        }

        if let Some(tools) = opts.tools {
            body["tools"] = tools;
        }

        Ok(body)
    }
}

#[derive(Debug, Default)]
pub struct MessageOptions {
    pub system: Option<String>,
    pub max_tokens: Option<u32>,
    pub tools: Option<Value>,
    pub effort: Option<Effort>,
    /// Task budget in tokens (Opus 4.7 Task Budgets beta).
    pub task_budget_tokens: Option<u32>,
}

impl MessageOptions {
    pub fn with_system(mut self, s: impl Into<String>) -> Self {
        self.system = Some(s.into());
        self
    }

    pub fn with_tools(mut self, tools: Value) -> Self {
        self.tools = Some(tools);
        self
    }

    pub fn with_effort(mut self, e: Effort) -> Self {
        self.effort = Some(e);
        self
    }
}

/// Parsed API response.
#[derive(Debug, Deserialize)]
pub struct Response {
    pub id: String,
    pub model: String,
    pub content: Vec<ContentItem>,
    pub stop_reason: Option<String>,
    pub usage: Usage,
}

impl Response {
    /// Extract the first text block from the response.
    pub fn text(&self) -> Option<&str> {
        self.content.iter().find_map(|c| {
            if let ContentItem::Text { text } = c {
                Some(text.as_str())
            } else {
                None
            }
        })
    }

    /// Check if Claude wants to call tools.
    pub fn has_tool_use(&self) -> bool {
        self.content
            .iter()
            .any(|c| matches!(c, ContentItem::ToolUse { .. }))
    }

    pub fn tool_uses(&self) -> impl Iterator<Item = &ToolUseBlock> {
        self.content.iter().filter_map(|c| {
            if let ContentItem::ToolUse(b) = c {
                Some(b)
            } else {
                None
            }
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentItem {
    Text { text: String },
    ToolUse(ToolUseBlock),
    Thinking { thinking: String },
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ToolUseBlock {
    pub id: String,
    pub name: String,
    pub input: Value,
}

#[derive(Debug, Deserialize)]
pub struct Usage {
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub cache_read_input_tokens: Option<u32>,
    pub cache_creation_input_tokens: Option<u32>,
}
