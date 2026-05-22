use crate::error::{Error, Result};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How stretch connects to an upstream MCP server.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UpstreamTransport {
    /// SSE over HTTP (most common for remote servers)
    Sse { url: String },
    /// stdio subprocess (local servers, e.g. context-forge)
    Stdio { command: String, args: Vec<String> },
    /// In-process (for first-party stretch tools)
    InProcess,
}

/// Descriptor for one upstream MCP server.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpstreamServer {
    pub slug: String,
    pub display_name: String,
    pub transport: UpstreamTransport,
    /// Whether this server's tools survive a registry merge collision by yielding.
    pub yield_on_collision: bool,
}

impl UpstreamServer {
    pub fn sse(slug: impl Into<String>, name: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            slug: slug.into(),
            display_name: name.into(),
            transport: UpstreamTransport::Sse { url: url.into() },
            yield_on_collision: false,
        }
    }

    pub fn stdio(
        slug: impl Into<String>,
        name: impl Into<String>,
        command: impl Into<String>,
        args: Vec<String>,
    ) -> Self {
        Self {
            slug: slug.into(),
            display_name: name.into(),
            transport: UpstreamTransport::Stdio {
                command: command.into(),
                args,
            },
            yield_on_collision: false,
        }
    }
}

/// A live connection to one upstream MCP server.
#[async_trait]
pub trait UpstreamClient: Send + Sync {
    fn slug(&self) -> &str;

    /// Fetch the full tool manifest from this upstream.
    async fn list_tools(&self) -> Result<Vec<ToolManifestEntry>>;

    /// Call a tool on this upstream.
    async fn call_tool(&self, name: &str, input: Value) -> Result<Value>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolManifestEntry {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

/// HTTP/SSE upstream client.
pub struct HttpUpstreamClient {
    pub slug: String,
    pub base_url: String,
    http: reqwest::Client,
}

impl HttpUpstreamClient {
    pub fn new(slug: impl Into<String>, base_url: impl Into<String>) -> Self {
        Self {
            slug: slug.into(),
            base_url: base_url.into(),
            http: reqwest::Client::new(),
        }
    }
}

#[async_trait]
impl UpstreamClient for HttpUpstreamClient {
    fn slug(&self) -> &str {
        &self.slug
    }

    async fn list_tools(&self) -> Result<Vec<ToolManifestEntry>> {
        let resp = self
            .http
            .get(format!("{}/tools/list", self.base_url))
            .send()
            .await?;

        if !resp.status().is_success() {
            return Err(Error::UpstreamError {
                server: self.slug.clone(),
                message: format!("HTTP {}", resp.status()),
            });
        }

        let tools: Vec<ToolManifestEntry> = resp.json().await?;
        Ok(tools)
    }

    async fn call_tool(&self, name: &str, input: Value) -> Result<Value> {
        let resp = self
            .http
            .post(format!("{}/tools/call", self.base_url))
            .json(&serde_json::json!({ "name": name, "arguments": input }))
            .send()
            .await?;

        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(Error::UpstreamError {
                server: self.slug.clone(),
                message: body,
            });
        }

        Ok(resp.json().await?)
    }
}
