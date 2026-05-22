use crate::{
    client::{ClaudeClient, MessageOptions},
    error::Result,
    models::{Message, MessageContent},
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Mutex;

/// A stateful multi-turn session with Claude.
/// Maintains conversation history with automatic prompt-cache-friendly ordering:
///   stable system prompt (cached) → stable tool list (cached) → live messages
///
/// For Managed Agents (server-side sessions with per-session containers), use the
/// Anthropic REST API directly via ClaudeClient — managed agents require the
/// `POST /v1/agents` → `POST /v1/sessions` flow with SSE streaming.
/// This struct handles self-managed in-process sessions.
pub struct AgentSession {
    client: Arc<ClaudeClient>,
    system: Option<String>,
    history: Arc<Mutex<Vec<Message>>>,
    opts: MessageOptions,
}

impl AgentSession {
    pub fn new(client: Arc<ClaudeClient>) -> Self {
        Self {
            client,
            system: None,
            history: Arc::new(Mutex::new(Vec::new())),
            opts: MessageOptions::default(),
        }
    }

    pub fn with_system(mut self, system: impl Into<String>) -> Self {
        self.system = Some(system.into());
        self
    }

    pub fn with_options(mut self, opts: MessageOptions) -> Self {
        self.opts = opts;
        self
    }

    /// Send a user message and return Claude's text response.
    pub async fn turn(&self, user_input: impl Into<String>) -> Result<String> {
        let mut history = self.history.lock().await;
        history.push(Message::user(user_input));

        let opts = MessageOptions {
            system: self.system.clone(),
            max_tokens: self.opts.max_tokens,
            tools: self.opts.tools.clone(),
            effort: self.opts.effort,
            task_budget_tokens: self.opts.task_budget_tokens,
        };

        let response = self.client.message(history.clone(), opts).await?;
        let text = response.text().unwrap_or("").to_owned();

        // Append Claude's reply to history
        history.push(Message::assistant(&text));

        Ok(text)
    }

    pub async fn history(&self) -> Vec<Message> {
        self.history.lock().await.clone()
    }

    pub async fn clear(&self) {
        self.history.lock().await.clear();
    }
}

/// Snapshot of a session for checkpoint / resume.
#[derive(Debug, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub system: Option<String>,
    pub messages: Vec<SnapshotMessage>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SnapshotMessage {
    pub role: String,
    pub text: String,
}

impl From<&Message> for SnapshotMessage {
    fn from(m: &Message) -> Self {
        let text = match &m.content {
            MessageContent::Text(t) => t.clone(),
            MessageContent::Blocks(_) => "[multi-block content]".into(),
        };
        Self {
            role: format!("{:?}", m.role).to_lowercase(),
            text,
        }
    }
}
