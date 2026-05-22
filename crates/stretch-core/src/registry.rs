use crate::error::{Error, Result};
use async_trait::async_trait;
use serde_json::Value;
use std::{collections::HashMap, sync::Arc};
use tokio::sync::RwLock;

/// A tool that the kernel can dispatch to.
#[async_trait]
pub trait Tool: Send + Sync + 'static {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    /// JSON Schema for input validation (subset of JSON Schema draft-07).
    fn input_schema(&self) -> Value;
    async fn call(&self, input: Value) -> Result<Value>;
}

#[derive(Clone)]
pub struct ToolEntry {
    pub tool: Arc<dyn Tool>,
    pub owner: String,
}

/// Thread-safe registry of all tools visible to the kernel.
/// Tools from different MCP servers register here during federation.
#[derive(Default, Clone)]
pub struct ToolRegistry {
    inner: Arc<RwLock<HashMap<String, ToolEntry>>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn register(&self, tool: Arc<dyn Tool>, owner: impl Into<String>) -> Result<()> {
        let name = tool.name().to_owned();
        let owner = owner.into();
        let mut map = self.inner.write().await;
        if let Some(existing) = map.get(&name) {
            return Err(Error::RegistryConflict {
                name,
                existing_owner: existing.owner.clone(),
            });
        }
        map.insert(name, ToolEntry { tool, owner });
        Ok(())
    }

    pub async fn unregister(&self, name: &str) -> bool {
        let mut map = self.inner.write().await;
        map.remove(name).is_some()
    }

    pub async fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.inner.read().await.get(name).map(|e| e.tool.clone())
    }

    pub async fn list(&self) -> Vec<(String, String)> {
        self.inner
            .read()
            .await
            .values()
            .map(|e| (e.tool.name().to_owned(), e.owner.clone()))
            .collect()
    }
}
