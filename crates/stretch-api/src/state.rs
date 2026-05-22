use std::sync::Arc;
use stretch_auth::vault::SecretVault;
use stretch_claude::ClaudeClient;
use stretch_core::{policy::PolicyChain, registry::ToolRegistry, router::Router};
use stretch_mcp::FederationGateway;

/// Shared application state — one instance, cloned into every handler via Arc.
#[derive(Clone)]
pub struct AppState {
    pub router: Arc<Router>,
    pub gateway: Arc<FederationGateway>,
    pub vault: Arc<SecretVault>,
    pub claude: Arc<ClaudeClient>,
}

impl AppState {
    pub fn new(
        router: Arc<Router>,
        gateway: Arc<FederationGateway>,
        vault: Arc<SecretVault>,
        claude: Arc<ClaudeClient>,
    ) -> Self {
        Self { router, gateway, vault, claude }
    }
}

pub struct AppBuilder {
    policy: PolicyChain,
    tools: ToolRegistry,
    gateway: FederationGateway,
    vault: SecretVault,
}

impl AppBuilder {
    pub fn new() -> Self {
        Self {
            policy: PolicyChain::default(),
            tools: ToolRegistry::new(),
            gateway: FederationGateway::new(),
            vault: SecretVault::from_env(&["ANTHROPIC_API_KEY", "STRETCH_JWT_SECRET"]),
        }
    }

    pub fn with_policy(mut self, policy: PolicyChain) -> Self {
        self.policy = policy;
        self
    }

    pub async fn build(self) -> anyhow::Result<AppState> {
        let api_key = self.vault.get("ANTHROPIC_API_KEY").await
            .map_err(|_| anyhow::anyhow!("ANTHROPIC_API_KEY not set"))?;

        let claude = ClaudeClient::new(api_key);
        let router = Router::new(self.policy, self.tools);

        Ok(AppState::new(
            Arc::new(router),
            Arc::new(self.gateway),
            Arc::new(self.vault),
            Arc::new(claude),
        ))
    }
}

impl Default for AppBuilder {
    fn default() -> Self {
        Self::new()
    }
}
