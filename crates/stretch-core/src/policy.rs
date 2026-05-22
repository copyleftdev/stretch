use crate::{
    error::{Error, Result},
    intent::{CallerKind, Intent},
};
use async_trait::async_trait;

/// A policy evaluates an Intent before the router dispatches it.
/// Policies compose: the kernel runs them in declared order and short-circuits on Deny.
#[async_trait]
pub trait Policy: Send + Sync + 'static {
    fn name(&self) -> &'static str;
    async fn evaluate(&self, intent: &Intent) -> PolicyDecision;
}

#[derive(Debug, Clone)]
pub enum PolicyDecision {
    Allow,
    Deny { reason: String },
    /// Mutate the intent before allowing (e.g. inject rate-limit headers, strip fields)
    AllowWithMutation(Box<Intent>),
}

/// Built-in: requires a non-None tenant claim on every non-System caller.
pub struct AuthenticatedCallerPolicy;

#[async_trait]
impl Policy for AuthenticatedCallerPolicy {
    fn name(&self) -> &'static str {
        "authenticated_caller"
    }

    async fn evaluate(&self, intent: &Intent) -> PolicyDecision {
        if intent.caller.kind == CallerKind::System {
            return PolicyDecision::Allow;
        }
        match &intent.caller.tenant {
            Some(_) => PolicyDecision::Allow,
            None => PolicyDecision::Deny {
                reason: "unauthenticated caller — tenant claim missing".into(),
            },
        }
    }
}

/// Built-in: rejects intents that name a denied tool.
pub struct DeniedToolsPolicy;

#[async_trait]
impl Policy for DeniedToolsPolicy {
    fn name(&self) -> &'static str {
        "denied_tools"
    }

    async fn evaluate(&self, intent: &Intent) -> PolicyDecision {
        if let Some(tool) = intent.payload.get("tool_name").and_then(|v| v.as_str()) {
            if intent.constraints.denied_tools.iter().any(|d| d == tool) {
                return PolicyDecision::Deny {
                    reason: format!("tool '{tool}' is in the caller's deny list"),
                };
            }
        }
        PolicyDecision::Allow
    }
}

/// Evaluates a chain of policies. Stops at first Deny.
pub struct PolicyChain {
    policies: Vec<Box<dyn Policy>>,
}

impl PolicyChain {
    pub fn new(policies: Vec<Box<dyn Policy>>) -> Self {
        Self { policies }
    }

    pub async fn evaluate(&self, intent: &Intent) -> Result<()> {
        for policy in &self.policies {
            match policy.evaluate(intent).await {
                PolicyDecision::Allow => {}
                PolicyDecision::AllowWithMutation(_) => {
                    // Mutation support: caller must handle the mutated intent.
                    // For now we allow and log — full mutation threading is a v0.2 feature.
                    tracing::debug!(policy = policy.name(), "policy allowed with mutation (not applied)");
                }
                PolicyDecision::Deny { reason } => {
                    tracing::warn!(
                        policy = policy.name(),
                        intent_id = %intent.id,
                        %reason,
                        "intent denied by policy"
                    );
                    return Err(Error::PolicyViolation(reason));
                }
            }
        }
        Ok(())
    }
}

impl Default for PolicyChain {
    fn default() -> Self {
        Self::new(vec![
            Box::new(AuthenticatedCallerPolicy),
            Box::new(DeniedToolsPolicy),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intent::{Caller, CallerKind, Intent, IntentKind};

    fn make_intent(kind: IntentKind, caller: Caller, payload: serde_json::Value) -> Intent {
        Intent::new(kind, caller, payload)
    }

    fn caller(kind: CallerKind, tenant: Option<&str>) -> Caller {
        Caller { id: "test".into(), kind, tenant: tenant.map(Into::into) }
    }

    // ── AuthenticatedCallerPolicy ──────────────────────────────────────────

    #[tokio::test]
    async fn auth_policy_name() {
        assert_eq!(AuthenticatedCallerPolicy.name(), "authenticated_caller");
    }

    #[tokio::test]
    async fn auth_policy_allows_system_without_tenant() {
        let intent = make_intent(
            IntentKind::PolicyQuery,
            caller(CallerKind::System, None),
            serde_json::Value::Null,
        );
        assert!(matches!(
            AuthenticatedCallerPolicy.evaluate(&intent).await,
            PolicyDecision::Allow
        ));
    }

    #[tokio::test]
    async fn auth_policy_allows_human_with_tenant() {
        let intent = make_intent(
            IntentKind::PolicyQuery,
            caller(CallerKind::Human, Some("acme")),
            serde_json::Value::Null,
        );
        assert!(matches!(
            AuthenticatedCallerPolicy.evaluate(&intent).await,
            PolicyDecision::Allow
        ));
    }

    #[tokio::test]
    async fn auth_policy_allows_agent_with_tenant() {
        let intent = make_intent(
            IntentKind::PolicyQuery,
            caller(CallerKind::Agent, Some("acme")),
            serde_json::Value::Null,
        );
        assert!(matches!(
            AuthenticatedCallerPolicy.evaluate(&intent).await,
            PolicyDecision::Allow
        ));
    }

    #[tokio::test]
    async fn auth_policy_allows_service_with_tenant() {
        let intent = make_intent(
            IntentKind::PolicyQuery,
            caller(CallerKind::Service, Some("acme")),
            serde_json::Value::Null,
        );
        assert!(matches!(
            AuthenticatedCallerPolicy.evaluate(&intent).await,
            PolicyDecision::Allow
        ));
    }

    #[tokio::test]
    async fn auth_policy_denies_human_without_tenant() {
        let intent = make_intent(
            IntentKind::PolicyQuery,
            caller(CallerKind::Human, None),
            serde_json::Value::Null,
        );
        let decision = AuthenticatedCallerPolicy.evaluate(&intent).await;
        assert!(matches!(decision, PolicyDecision::Deny { .. }));
        if let PolicyDecision::Deny { reason } = decision {
            assert!(reason.contains("unauthenticated"), "got: {reason}");
        }
    }

    #[tokio::test]
    async fn auth_policy_denies_agent_without_tenant() {
        let intent = make_intent(
            IntentKind::PolicyQuery,
            caller(CallerKind::Agent, None),
            serde_json::Value::Null,
        );
        assert!(matches!(
            AuthenticatedCallerPolicy.evaluate(&intent).await,
            PolicyDecision::Deny { .. }
        ));
    }

    // ── DeniedToolsPolicy ─────────────────────────────────────────────────

    #[tokio::test]
    async fn denied_tools_policy_name() {
        assert_eq!(DeniedToolsPolicy.name(), "denied_tools");
    }

    #[tokio::test]
    async fn denied_tools_allows_when_no_tool_name_in_payload() {
        let mut intent = make_intent(
            IntentKind::ToolCall,
            caller(CallerKind::Human, Some("t")),
            serde_json::json!({}),
        );
        intent.constraints.denied_tools = vec!["bad".into()];
        assert!(matches!(
            DeniedToolsPolicy.evaluate(&intent).await,
            PolicyDecision::Allow
        ));
    }

    #[tokio::test]
    async fn denied_tools_allows_tool_not_in_deny_list() {
        let mut intent = make_intent(
            IntentKind::ToolCall,
            caller(CallerKind::Human, Some("t")),
            serde_json::json!({ "tool_name": "safe_tool" }),
        );
        intent.constraints.denied_tools = vec!["other_tool".into()];
        assert!(matches!(
            DeniedToolsPolicy.evaluate(&intent).await,
            PolicyDecision::Allow
        ));
    }

    #[tokio::test]
    async fn denied_tools_allows_when_deny_list_empty() {
        let intent = make_intent(
            IntentKind::ToolCall,
            caller(CallerKind::Human, Some("t")),
            serde_json::json!({ "tool_name": "any_tool" }),
        );
        // constraints.denied_tools defaults to empty
        assert!(matches!(
            DeniedToolsPolicy.evaluate(&intent).await,
            PolicyDecision::Allow
        ));
    }

    #[tokio::test]
    async fn denied_tools_denies_listed_tool() {
        let mut intent = make_intent(
            IntentKind::ToolCall,
            caller(CallerKind::Human, Some("t")),
            serde_json::json!({ "tool_name": "danger_tool" }),
        );
        intent.constraints.denied_tools = vec!["danger_tool".into()];
        let decision = DeniedToolsPolicy.evaluate(&intent).await;
        assert!(matches!(decision, PolicyDecision::Deny { .. }));
        if let PolicyDecision::Deny { reason } = decision {
            assert!(reason.contains("danger_tool"), "got: {reason}");
        }
    }

    #[tokio::test]
    async fn denied_tools_deny_reason_contains_deny_list_phrase() {
        let mut intent = make_intent(
            IntentKind::ToolCall,
            caller(CallerKind::Human, Some("t")),
            serde_json::json!({ "tool_name": "target" }),
        );
        intent.constraints.denied_tools = vec!["target".into()];
        let decision = DeniedToolsPolicy.evaluate(&intent).await;
        if let PolicyDecision::Deny { reason } = decision {
            assert!(reason.contains("deny list"), "got: {reason}");
        } else {
            panic!("expected Deny");
        }
    }

    #[tokio::test]
    async fn denied_tools_only_blocks_exact_name_match() {
        let mut intent = make_intent(
            IntentKind::ToolCall,
            caller(CallerKind::Human, Some("t")),
            serde_json::json!({ "tool_name": "tool" }),
        );
        // "tool_extended" should NOT block "tool"
        intent.constraints.denied_tools = vec!["tool_extended".into()];
        assert!(matches!(
            DeniedToolsPolicy.evaluate(&intent).await,
            PolicyDecision::Allow
        ));
    }

    // ── PolicyChain ───────────────────────────────────────────────────────

    #[tokio::test]
    async fn empty_chain_passes_any_intent() {
        let chain = PolicyChain::new(vec![]);
        let intent = make_intent(
            IntentKind::PolicyQuery,
            caller(CallerKind::Human, None), // unauthenticated — still passes empty chain
            serde_json::Value::Null,
        );
        assert!(chain.evaluate(&intent).await.is_ok());
    }

    #[tokio::test]
    async fn chain_short_circuits_on_first_deny() {
        // Two deny policies: the chain error should come from the FIRST one.
        // We verify this by checking the error message matches the first policy's reason.
        let chain = PolicyChain::new(vec![
            Box::new(AuthenticatedCallerPolicy), // denies unauthenticated
            Box::new(DeniedToolsPolicy),
        ]);
        let intent = make_intent(
            IntentKind::ToolCall,
            caller(CallerKind::Human, None), // no tenant → first policy denies
            serde_json::json!({ "tool_name": "t" }),
        );
        let err = chain.evaluate(&intent).await.unwrap_err();
        // Should contain auth-policy's reason, not the tool deny reason
        assert!(err.to_string().contains("unauthenticated"), "got: {err}");
    }

    #[tokio::test]
    async fn default_chain_rejects_unauthenticated_human() {
        let chain = PolicyChain::default();
        let intent = make_intent(
            IntentKind::PolicyQuery,
            caller(CallerKind::Human, None),
            serde_json::Value::Null,
        );
        assert!(chain.evaluate(&intent).await.is_err());
    }

    #[tokio::test]
    async fn default_chain_accepts_authenticated_human() {
        let chain = PolicyChain::default();
        let intent = make_intent(
            IntentKind::PolicyQuery,
            caller(CallerKind::Human, Some("tenant-x")),
            serde_json::Value::Null,
        );
        assert!(chain.evaluate(&intent).await.is_ok());
    }

    #[tokio::test]
    async fn default_chain_accepts_system_without_tenant() {
        let chain = PolicyChain::default();
        let intent = make_intent(
            IntentKind::ToolCall,
            caller(CallerKind::System, None),
            serde_json::json!({ "tool_name": "any" }),
        );
        assert!(chain.evaluate(&intent).await.is_ok());
    }

    #[tokio::test]
    async fn default_chain_blocks_denied_tool_for_authenticated_caller() {
        let chain = PolicyChain::default();
        let mut intent = make_intent(
            IntentKind::ToolCall,
            caller(CallerKind::Human, Some("t")),
            serde_json::json!({ "tool_name": "forbidden" }),
        );
        intent.constraints.denied_tools = vec!["forbidden".into()];
        assert!(chain.evaluate(&intent).await.is_err());
    }

    #[tokio::test]
    async fn chain_error_is_policy_violation_variant() {
        let chain = PolicyChain::default();
        let intent = make_intent(
            IntentKind::PolicyQuery,
            caller(CallerKind::Human, None),
            serde_json::Value::Null,
        );
        let err = chain.evaluate(&intent).await.unwrap_err();
        assert!(matches!(err, Error::PolicyViolation(_)));
    }

    #[tokio::test]
    async fn chain_ok_is_unit() {
        let chain = PolicyChain::default();
        let intent = make_intent(
            IntentKind::PolicyQuery,
            caller(CallerKind::Human, Some("t")),
            serde_json::Value::Null,
        );
        let result = chain.evaluate(&intent).await;
        assert_eq!(result.unwrap(), ());
    }
}
