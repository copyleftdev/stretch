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
