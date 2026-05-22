use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A structured request from any caller — human, agent, or MCP client.
/// The kernel routes an Intent to the appropriate policy + tool chain.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Intent {
    pub id: Uuid,
    pub kind: IntentKind,
    pub caller: Caller,
    pub payload: serde_json::Value,
    pub constraints: Constraints,
}

impl Intent {
    pub fn new(kind: IntentKind, caller: Caller, payload: serde_json::Value) -> Self {
        Self {
            id: Uuid::new_v4(),
            kind,
            caller,
            payload,
            constraints: Constraints::default(),
        }
    }

    pub fn with_constraints(mut self, c: Constraints) -> Self {
        self.constraints = c;
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum IntentKind {
    ToolCall,
    AgentDelegate,
    ResourceFetch,
    PolicyQuery,
    ObservabilityEvent,
    Custom(String),
}

impl std::fmt::Display for IntentKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IntentKind::ToolCall => write!(f, "tool_call"),
            IntentKind::AgentDelegate => write!(f, "agent_delegate"),
            IntentKind::ResourceFetch => write!(f, "resource_fetch"),
            IntentKind::PolicyQuery => write!(f, "policy_query"),
            IntentKind::ObservabilityEvent => write!(f, "observability_event"),
            IntentKind::Custom(s) => write!(f, "custom:{s}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Caller {
    pub id: String,
    pub kind: CallerKind,
    /// Authenticated tenant — None means unauthenticated (rejected at policy layer)
    pub tenant: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CallerKind {
    Human,
    Agent,
    Service,
    System,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Constraints {
    /// Wall-clock budget for the full intent lifecycle, in milliseconds.
    pub timeout_ms: Option<u64>,
    /// Maximum LLM thinking tokens (forwarded to Claude layer).
    pub max_think_tokens: Option<u32>,
    /// Deny list — these tools must not be invoked as part of fulfilling this intent.
    pub denied_tools: Vec<String>,
}

/// Outcome returned after an intent is routed and executed.
#[derive(Debug, Serialize, Deserialize)]
pub struct IntentOutcome {
    pub intent_id: Uuid,
    pub status: OutcomeStatus,
    pub payload: serde_json::Value,
    pub trace: Vec<TraceEntry>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeStatus {
    Ok,
    PolicyDenied,
    ToolError,
    Timeout,
    Delegated,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TraceEntry {
    pub step: String,
    pub latency_ms: u64,
    pub metadata: serde_json::Value,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn human_caller(tenant: Option<&str>) -> Caller {
        Caller {
            id: "u1".into(),
            kind: CallerKind::Human,
            tenant: tenant.map(Into::into),
        }
    }

    #[test]
    fn new_generates_unique_ids() {
        let i1 = Intent::new(IntentKind::PolicyQuery, human_caller(Some("t")), serde_json::Value::Null);
        let i2 = Intent::new(IntentKind::PolicyQuery, human_caller(Some("t")), serde_json::Value::Null);
        assert_ne!(i1.id, i2.id);
    }

    #[test]
    fn new_preserves_kind() {
        let i = Intent::new(IntentKind::ToolCall, human_caller(None), serde_json::Value::Null);
        assert_eq!(i.kind, IntentKind::ToolCall);
    }

    #[test]
    fn new_preserves_payload() {
        let payload = serde_json::json!({ "key": "value", "n": 42 });
        let i = Intent::new(IntentKind::ToolCall, human_caller(None), payload.clone());
        assert_eq!(i.payload, payload);
    }

    #[test]
    fn new_sets_default_constraints() {
        let i = Intent::new(IntentKind::PolicyQuery, human_caller(None), serde_json::Value::Null);
        assert!(i.constraints.timeout_ms.is_none());
        assert!(i.constraints.max_think_tokens.is_none());
        assert!(i.constraints.denied_tools.is_empty());
    }

    #[test]
    fn with_constraints_replaces_timeout() {
        let i = Intent::new(IntentKind::PolicyQuery, human_caller(None), serde_json::Value::Null)
            .with_constraints(Constraints { timeout_ms: Some(5000), ..Default::default() });
        assert_eq!(i.constraints.timeout_ms, Some(5000));
    }

    #[test]
    fn with_constraints_replaces_think_tokens() {
        let i = Intent::new(IntentKind::PolicyQuery, human_caller(None), serde_json::Value::Null)
            .with_constraints(Constraints { max_think_tokens: Some(2048), ..Default::default() });
        assert_eq!(i.constraints.max_think_tokens, Some(2048));
    }

    #[test]
    fn with_constraints_replaces_denied_tools() {
        let i = Intent::new(IntentKind::PolicyQuery, human_caller(None), serde_json::Value::Null)
            .with_constraints(Constraints {
                denied_tools: vec!["bad_tool".into()],
                ..Default::default()
            });
        assert_eq!(i.constraints.denied_tools, vec!["bad_tool"]);
    }

    #[test]
    fn intent_kind_display_tool_call() {
        assert_eq!(IntentKind::ToolCall.to_string(), "tool_call");
    }

    #[test]
    fn intent_kind_display_agent_delegate() {
        assert_eq!(IntentKind::AgentDelegate.to_string(), "agent_delegate");
    }

    #[test]
    fn intent_kind_display_resource_fetch() {
        assert_eq!(IntentKind::ResourceFetch.to_string(), "resource_fetch");
    }

    #[test]
    fn intent_kind_display_policy_query() {
        assert_eq!(IntentKind::PolicyQuery.to_string(), "policy_query");
    }

    #[test]
    fn intent_kind_display_observability_event() {
        assert_eq!(IntentKind::ObservabilityEvent.to_string(), "observability_event");
    }

    #[test]
    fn intent_kind_display_custom_prefixes_with_custom_colon() {
        assert_eq!(IntentKind::Custom("my_action".into()).to_string(), "custom:my_action");
    }

    #[test]
    fn intent_kind_equality_same_variant() {
        assert_eq!(IntentKind::ToolCall, IntentKind::ToolCall);
        assert_eq!(IntentKind::PolicyQuery, IntentKind::PolicyQuery);
    }

    #[test]
    fn intent_kind_inequality_different_variants() {
        assert_ne!(IntentKind::ToolCall, IntentKind::PolicyQuery);
        assert_ne!(IntentKind::AgentDelegate, IntentKind::ResourceFetch);
    }

    #[test]
    fn custom_intent_kind_equality_by_string() {
        assert_eq!(IntentKind::Custom("a".into()), IntentKind::Custom("a".into()));
        assert_ne!(IntentKind::Custom("a".into()), IntentKind::Custom("b".into()));
    }

    #[test]
    fn outcome_status_equality() {
        assert_eq!(OutcomeStatus::Ok, OutcomeStatus::Ok);
        assert_eq!(OutcomeStatus::PolicyDenied, OutcomeStatus::PolicyDenied);
        assert_eq!(OutcomeStatus::ToolError, OutcomeStatus::ToolError);
    }

    #[test]
    fn outcome_status_inequality() {
        assert_ne!(OutcomeStatus::Ok, OutcomeStatus::PolicyDenied);
        assert_ne!(OutcomeStatus::PolicyDenied, OutcomeStatus::ToolError);
        assert_ne!(OutcomeStatus::Timeout, OutcomeStatus::Delegated);
    }

    #[test]
    fn caller_preserves_tenant() {
        let c = Caller { id: "u".into(), kind: CallerKind::Human, tenant: Some("acme".into()) };
        assert_eq!(c.tenant, Some("acme".into()));
    }

    #[test]
    fn caller_none_tenant() {
        let c = Caller { id: "anon".into(), kind: CallerKind::Human, tenant: None };
        assert!(c.tenant.is_none());
    }
}
