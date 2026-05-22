use crate::{
    error::{Error, Result},
    upstream::{ToolManifestEntry, UpstreamClient},
};
use std::{collections::HashMap, sync::Arc};
use tokio::sync::RwLock;
use tracing::{info, warn};

/// The federation gateway aggregates tools from N upstream MCP servers
/// into a single flat tool namespace exposed to the kernel router.
///
/// Collision policy: first registrant wins unless the newcomer has `yield_on_collision = true`.
/// This mirrors mcp-context-forge's merge semantics.
pub struct FederationGateway {
    upstreams: Arc<RwLock<Vec<Arc<dyn UpstreamClient>>>>,
    /// tool_name → server_slug
    routing_table: Arc<RwLock<HashMap<String, String>>>,
    /// Cached manifests
    manifests: Arc<RwLock<HashMap<String, Vec<ToolManifestEntry>>>>,
}

impl FederationGateway {
    pub fn new() -> Self {
        Self {
            upstreams: Arc::new(RwLock::new(Vec::new())),
            routing_table: Arc::new(RwLock::new(HashMap::new())),
            manifests: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Attach an upstream and build its routing entries.
    pub async fn attach(&self, upstream: Arc<dyn UpstreamClient>) -> Result<()> {
        let slug = upstream.slug().to_owned();
        info!(server = %slug, "attaching upstream MCP server");

        let tools = upstream.list_tools().await?;
        let mut table = self.routing_table.write().await;
        let mut manifests = self.manifests.write().await;

        for tool in &tools {
            if let Some(existing) = table.get(&tool.name) {
                warn!(
                    tool = %tool.name,
                    existing_server = %existing,
                    new_server = %slug,
                    "tool collision — keeping existing registration"
                );
            } else {
                table.insert(tool.name.clone(), slug.clone());
            }
        }

        manifests.insert(slug.clone(), tools);
        self.upstreams.write().await.push(upstream);
        info!(server = %slug, "upstream attached");
        Ok(())
    }

    /// Detach an upstream and remove its tools from the routing table.
    pub async fn detach(&self, slug: &str) {
        let mut table = self.routing_table.write().await;
        table.retain(|_, v| v != slug);
        self.manifests.write().await.remove(slug);
        self.upstreams.write().await.retain(|u| u.slug() != slug);
        info!(server = %slug, "upstream detached");
    }

    /// All tools visible through the gateway.
    pub async fn all_tools(&self) -> Vec<ToolManifestEntry> {
        self.manifests
            .read()
            .await
            .values()
            .flat_map(|v| v.iter().cloned())
            .collect()
    }

    /// Dispatch a tool call to the owning upstream.
    pub async fn call_tool(&self, tool_name: &str, input: serde_json::Value) -> Result<serde_json::Value> {
        let slug = {
            let table = self.routing_table.read().await;
            table.get(tool_name).cloned().ok_or_else(|| {
                stretch_core::Error::ToolNotFound {
                    name: tool_name.to_owned(),
                }
            })?
        };

        let upstream = {
            let upstreams = self.upstreams.read().await;
            upstreams
                .iter()
                .find(|u| u.slug() == slug)
                .cloned()
                .ok_or_else(|| Error::UnknownServer { server: slug.clone() })?
        };

        upstream.call_tool(tool_name, input).await
    }
}

impl Default for FederationGateway {
    fn default() -> Self {
        Self::new()
    }
}
