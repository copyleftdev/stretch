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
