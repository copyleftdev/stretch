use serde::{Deserialize, Serialize};

/// Canonical model IDs — match Anthropic's API exactly, no date suffixes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Model {
    /// Primary reasoning model. Adaptive thinking only (`budget_tokens` removed).
    /// Use for all agentic, planning, and complex reasoning tasks.
    #[serde(rename = "claude-opus-4-7")]
    Opus47,

    /// Previous Opus generation. Adaptive thinking supported.
    #[serde(rename = "claude-opus-4-6")]
    Opus46,

    /// Balanced cost/quality. Adaptive thinking supported.
    #[serde(rename = "claude-sonnet-4-6")]
    Sonnet46,

    /// Fast, cheap. No thinking support.
    #[serde(rename = "claude-haiku-4-5")]
    Haiku45,
}

impl Model {
    pub fn as_str(&self) -> &'static str {
        match self {
            Model::Opus47 => "claude-opus-4-7",
            Model::Opus46 => "claude-opus-4-6",
            Model::Sonnet46 => "claude-sonnet-4-6",
            Model::Haiku45 => "claude-haiku-4-5",
        }
    }

    /// Whether this model supports adaptive thinking.
    pub fn supports_thinking(&self) -> bool {
        matches!(self, Model::Opus47 | Model::Opus46 | Model::Sonnet46)
    }

    /// Whether this model supports the `effort` parameter.
    pub fn supports_effort(&self) -> bool {
        matches!(self, Model::Opus47 | Model::Opus46 | Model::Sonnet46)
    }
}

impl Default for Model {
    /// stretch uses Opus 4.7 by default — never downgrade without explicit instruction.
    fn default() -> Self {
        Model::Opus47
    }
}

impl std::fmt::Display for Model {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A message in the conversation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: MessageContent,
}

impl Message {
    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: MessageContent::Text(text.into()),
        }
    }

    pub fn assistant(text: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            content: MessageContent::Text(text.into()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MessageContent {
    Text(String),
    Blocks(Vec<ContentBlock>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    Text { text: String },
    ToolUse { id: String, name: String, input: serde_json::Value },
    ToolResult { tool_use_id: String, content: String },
    Thinking { thinking: String },
}

/// Thinking configuration — Opus 4.7 accepts only `adaptive`.
/// Do NOT construct `Enabled { budget_tokens }` for Opus 4.7.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ThinkingConfig {
    Adaptive,
    Disabled,
}

/// Effort controls thinking depth and token spend.
/// `Xhigh` is Opus 4.7-only and is the default for agentic work.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    High,
    Max,
    Xhigh,
}
