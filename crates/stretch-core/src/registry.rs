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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    struct ConstTool {
        name: &'static str,
        output: Value,
    }

    #[async_trait::async_trait]
    impl Tool for ConstTool {
        fn name(&self) -> &str { self.name }
        fn description(&self) -> &str { "test tool" }
        fn input_schema(&self) -> Value { serde_json::json!({ "type": "object" }) }
        async fn call(&self, _input: Value) -> crate::error::Result<Value> {
            Ok(self.output.clone())
        }
    }

    struct EchoTool;

    #[async_trait::async_trait]
    impl Tool for EchoTool {
        fn name(&self) -> &str { "echo" }
        fn description(&self) -> &str { "echoes input" }
        fn input_schema(&self) -> Value { serde_json::json!({ "type": "object" }) }
        async fn call(&self, input: Value) -> crate::error::Result<Value> {
            Ok(input)
        }
    }

    fn ping_tool() -> Arc<ConstTool> {
        Arc::new(ConstTool { name: "ping", output: serde_json::json!("pong") })
    }

    fn greet_tool() -> Arc<ConstTool> {
        Arc::new(ConstTool { name: "greet", output: serde_json::json!("hello") })
    }

    #[tokio::test]
    async fn get_on_empty_registry_returns_none() {
        let reg = ToolRegistry::new();
        assert!(reg.get("anything").await.is_none());
    }

    #[tokio::test]
    async fn register_then_get_returns_some() {
        let reg = ToolRegistry::new();
        reg.register(ping_tool(), "srv").await.unwrap();
        assert!(reg.get("ping").await.is_some());
    }

    #[tokio::test]
    async fn get_returns_correct_tool_by_name() {
        let reg = ToolRegistry::new();
        reg.register(ping_tool(), "srv").await.unwrap();
        let tool = reg.get("ping").await.unwrap();
        assert_eq!(tool.name(), "ping");
    }

    #[tokio::test]
    async fn get_wrong_name_returns_none() {
        let reg = ToolRegistry::new();
        reg.register(ping_tool(), "srv").await.unwrap();
        assert!(reg.get("pong").await.is_none());
    }

    #[tokio::test]
    async fn duplicate_registration_returns_conflict_error() {
        let reg = ToolRegistry::new();
        reg.register(ping_tool(), "owner-a").await.unwrap();
        let err = reg.register(ping_tool(), "owner-b").await.unwrap_err();
        assert!(matches!(err, Error::RegistryConflict { .. }));
    }

    #[tokio::test]
    async fn conflict_error_names_correct_existing_owner() {
        let reg = ToolRegistry::new();
        reg.register(ping_tool(), "first-owner").await.unwrap();
        let err = reg.register(ping_tool(), "second-owner").await.unwrap_err();
        if let Error::RegistryConflict { existing_owner, .. } = err {
            assert_eq!(existing_owner, "first-owner");
        } else {
            panic!("expected RegistryConflict");
        }
    }

    #[tokio::test]
    async fn conflict_error_names_correct_tool() {
        let reg = ToolRegistry::new();
        reg.register(ping_tool(), "owner-a").await.unwrap();
        let err = reg.register(ping_tool(), "owner-b").await.unwrap_err();
        if let Error::RegistryConflict { name, .. } = err {
            assert_eq!(name, "ping");
        } else {
            panic!("expected RegistryConflict");
        }
    }

    #[tokio::test]
    async fn unregister_existing_returns_true() {
        let reg = ToolRegistry::new();
        reg.register(ping_tool(), "owner").await.unwrap();
        assert!(reg.unregister("ping").await);
    }

    #[tokio::test]
    async fn unregister_nonexistent_returns_false() {
        let reg = ToolRegistry::new();
        assert!(!reg.unregister("nonexistent").await);
    }

    #[tokio::test]
    async fn after_unregister_get_returns_none() {
        let reg = ToolRegistry::new();
        reg.register(ping_tool(), "owner").await.unwrap();
        reg.unregister("ping").await;
        assert!(reg.get("ping").await.is_none());
    }

    #[tokio::test]
    async fn after_unregister_can_reregister_same_name() {
        let reg = ToolRegistry::new();
        reg.register(ping_tool(), "owner-a").await.unwrap();
        reg.unregister("ping").await;
        reg.register(ping_tool(), "owner-b").await.unwrap();
        let tool = reg.get("ping").await.unwrap();
        assert_eq!(tool.name(), "ping");
    }

    #[tokio::test]
    async fn list_empty_registry() {
        let reg = ToolRegistry::new();
        assert!(reg.list().await.is_empty());
    }

    #[tokio::test]
    async fn list_returns_all_registered_tools() {
        let reg = ToolRegistry::new();
        reg.register(ping_tool(), "srv-a").await.unwrap();
        reg.register(greet_tool(), "srv-b").await.unwrap();
        let list = reg.list().await;
        assert_eq!(list.len(), 2);
    }

    #[tokio::test]
    async fn list_contains_correct_names() {
        let reg = ToolRegistry::new();
        reg.register(ping_tool(), "srv-a").await.unwrap();
        reg.register(greet_tool(), "srv-b").await.unwrap();
        let names: std::collections::HashSet<String> =
            reg.list().await.into_iter().map(|(n, _)| n).collect();
        assert!(names.contains("ping"));
        assert!(names.contains("greet"));
    }

    #[tokio::test]
    async fn list_contains_correct_owners() {
        let reg = ToolRegistry::new();
        reg.register(ping_tool(), "srv-a").await.unwrap();
        let list = reg.list().await;
        assert_eq!(list[0].1, "srv-a");
    }

    #[tokio::test]
    async fn tool_call_returns_correct_constant_output() {
        let reg = ToolRegistry::new();
        reg.register(ping_tool(), "owner").await.unwrap();
        let tool = reg.get("ping").await.unwrap();
        let result = tool.call(serde_json::Value::Null).await.unwrap();
        assert_eq!(result, serde_json::json!("pong"));
    }

    #[tokio::test]
    async fn echo_tool_returns_input_unchanged() {
        let reg = ToolRegistry::new();
        reg.register(Arc::new(EchoTool), "owner").await.unwrap();
        let tool = reg.get("echo").await.unwrap();
        let input = serde_json::json!({ "x": 1, "y": [2, 3] });
        let result = tool.call(input.clone()).await.unwrap();
        assert_eq!(result, input);
    }

    #[tokio::test]
    async fn list_shrinks_after_unregister() {
        let reg = ToolRegistry::new();
        reg.register(ping_tool(), "owner").await.unwrap();
        reg.register(greet_tool(), "owner").await.unwrap();
        reg.unregister("ping").await;
        assert_eq!(reg.list().await.len(), 1);
    }
}
