use crate::{
    error::{Error, Result},
    intent::{Intent, IntentKind, IntentOutcome, OutcomeStatus, TraceEntry},
    policy::PolicyChain,
    registry::ToolRegistry,
};
use std::time::Instant;

/// The kernel router — applies policy then dispatches to the right handler.
pub struct Router {
    policy: PolicyChain,
    tools: ToolRegistry,
}

impl Router {
    pub fn new(policy: PolicyChain, tools: ToolRegistry) -> Self {
        Self { policy, tools }
    }

    pub async fn dispatch(&self, intent: Intent) -> IntentOutcome {
        let mut trace: Vec<TraceEntry> = Vec::new();
        let t0 = Instant::now();

        // Policy gate
        if let Err(e) = self.policy.evaluate(&intent).await {
            return IntentOutcome {
                intent_id: intent.id,
                status: OutcomeStatus::PolicyDenied,
                payload: serde_json::json!({ "error": e.to_string() }),
                trace,
            };
        }
        trace.push(TraceEntry {
            step: "policy_passed".into(),
            latency_ms: t0.elapsed().as_millis() as u64,
            metadata: serde_json::Value::Null,
        });

        // Dispatch
        let result = self.route(&intent, &mut trace).await;
        let (status, payload) = match result {
            Ok(v) => (OutcomeStatus::Ok, v),
            Err(Error::NoRoute { ref kind }) => {
                tracing::error!(%kind, "no route for intent kind");
                (
                    OutcomeStatus::ToolError,
                    serde_json::json!({ "error": result.unwrap_err().to_string() }),
                )
            }
            Err(e) => (
                OutcomeStatus::ToolError,
                serde_json::json!({ "error": e.to_string() }),
            ),
        };

        IntentOutcome {
            intent_id: intent.id,
            status,
            payload,
            trace,
        }
    }

    async fn route(
        &self,
        intent: &Intent,
        trace: &mut Vec<TraceEntry>,
    ) -> Result<serde_json::Value> {
        match &intent.kind {
            IntentKind::ToolCall => self.dispatch_tool_call(intent, trace).await,
            IntentKind::PolicyQuery => Ok(serde_json::json!({ "allowed": true })),
            kind => Err(Error::NoRoute {
                kind: kind.to_string(),
            }),
        }
    }

    async fn dispatch_tool_call(
        &self,
        intent: &Intent,
        trace: &mut Vec<TraceEntry>,
    ) -> Result<serde_json::Value> {
        let tool_name = intent
            .payload
            .get("tool_name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| Error::ParseError("missing 'tool_name' in payload".into()))?;

        let tool = self
            .tools
            .get(tool_name)
            .await
            .ok_or_else(|| Error::ToolNotFound {
                name: tool_name.to_owned(),
            })?;

        let t0 = Instant::now();
        let input = intent
            .payload
            .get("input")
            .cloned()
            .unwrap_or(serde_json::Value::Null);

        let result = tool.call(input).await;
        trace.push(TraceEntry {
            step: format!("tool:{tool_name}"),
            latency_ms: t0.elapsed().as_millis() as u64,
            metadata: serde_json::json!({ "tool": tool_name }),
        });
        result
    }
}
