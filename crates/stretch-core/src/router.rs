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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        intent::{Caller, CallerKind},
        policy::PolicyChain,
        registry::{Tool, ToolRegistry},
    };
    use std::sync::Arc;

    // ── Test doubles ──────────────────────────────────────────────────────

    struct ConstTool {
        name: &'static str,
        output: serde_json::Value,
    }

    #[async_trait::async_trait]
    impl Tool for ConstTool {
        fn name(&self) -> &str { self.name }
        fn description(&self) -> &str { "test" }
        fn input_schema(&self) -> serde_json::Value { serde_json::json!({}) }
        async fn call(&self, _: serde_json::Value) -> crate::error::Result<serde_json::Value> {
            Ok(self.output.clone())
        }
    }

    struct EchoTool;

    #[async_trait::async_trait]
    impl Tool for EchoTool {
        fn name(&self) -> &str { "echo" }
        fn description(&self) -> &str { "echoes input" }
        fn input_schema(&self) -> serde_json::Value { serde_json::json!({}) }
        async fn call(&self, input: serde_json::Value) -> crate::error::Result<serde_json::Value> {
            Ok(input)
        }
    }

    // ── Helpers ───────────────────────────────────────────────────────────

    fn authed_caller() -> Caller {
        Caller { id: "u1".into(), kind: CallerKind::Human, tenant: Some("t1".into()) }
    }

    fn system_caller() -> Caller {
        Caller { id: "sys".into(), kind: CallerKind::System, tenant: None }
    }

    fn unauthed_caller() -> Caller {
        Caller { id: "anon".into(), kind: CallerKind::Human, tenant: None }
    }

    async fn router_with_tools(tools: Vec<(&'static str, serde_json::Value)>) -> Router {
        let reg = ToolRegistry::new();
        for (name, output) in tools {
            reg.register(Arc::new(ConstTool { name, output }), "test-srv").await.unwrap();
        }
        Router::new(PolicyChain::default(), reg)
    }

    fn tool_call_intent(caller: Caller, tool_name: &str, input: Option<serde_json::Value>) -> Intent {
        let mut payload = serde_json::json!({ "tool_name": tool_name });
        if let Some(i) = input {
            payload["input"] = i;
        }
        Intent::new(IntentKind::ToolCall, caller, payload)
    }

    // ── Policy gate ───────────────────────────────────────────────────────

    #[tokio::test]
    async fn unauthenticated_caller_gets_policy_denied() {
        let router = router_with_tools(vec![]).await;
        let intent = Intent::new(IntentKind::PolicyQuery, unauthed_caller(), serde_json::Value::Null);
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.status, OutcomeStatus::PolicyDenied);
    }

    #[tokio::test]
    async fn policy_denied_outcome_has_empty_trace() {
        let router = router_with_tools(vec![]).await;
        let intent = Intent::new(IntentKind::PolicyQuery, unauthed_caller(), serde_json::Value::Null);
        let outcome = router.dispatch(intent).await;
        assert!(outcome.trace.is_empty());
    }

    #[tokio::test]
    async fn policy_denied_payload_contains_error_key() {
        let router = router_with_tools(vec![]).await;
        let intent = Intent::new(IntentKind::PolicyQuery, unauthed_caller(), serde_json::Value::Null);
        let outcome = router.dispatch(intent).await;
        assert!(outcome.payload.get("error").is_some());
    }

    #[tokio::test]
    async fn policy_denied_preserves_intent_id() {
        let router = router_with_tools(vec![]).await;
        let intent = Intent::new(IntentKind::PolicyQuery, unauthed_caller(), serde_json::Value::Null);
        let id = intent.id;
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.intent_id, id);
    }

    // ── PolicyQuery ───────────────────────────────────────────────────────

    #[tokio::test]
    async fn policy_query_returns_ok_status() {
        let router = router_with_tools(vec![]).await;
        let intent = Intent::new(IntentKind::PolicyQuery, authed_caller(), serde_json::Value::Null);
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.status, OutcomeStatus::Ok);
    }

    #[tokio::test]
    async fn policy_query_returns_allowed_true_payload() {
        let router = router_with_tools(vec![]).await;
        let intent = Intent::new(IntentKind::PolicyQuery, authed_caller(), serde_json::Value::Null);
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.payload, serde_json::json!({ "allowed": true }));
    }

    #[tokio::test]
    async fn policy_query_has_policy_passed_trace_entry() {
        let router = router_with_tools(vec![]).await;
        let intent = Intent::new(IntentKind::PolicyQuery, authed_caller(), serde_json::Value::Null);
        let outcome = router.dispatch(intent).await;
        assert!(outcome.trace.iter().any(|e| e.step == "policy_passed"));
    }

    // ── ToolCall — registered tool ─────────────────────────────────────────

    #[tokio::test]
    async fn tool_call_to_registered_tool_returns_ok() {
        let router = router_with_tools(vec![("ping", serde_json::json!("pong"))]).await;
        let intent = tool_call_intent(authed_caller(), "ping", None);
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.status, OutcomeStatus::Ok);
    }

    #[tokio::test]
    async fn tool_call_returns_correct_payload() {
        let router = router_with_tools(vec![("greet", serde_json::json!("hello"))]).await;
        let intent = tool_call_intent(authed_caller(), "greet", None);
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.payload, serde_json::json!("hello"));
    }

    #[tokio::test]
    async fn tool_call_trace_contains_policy_passed_and_tool_entry() {
        let router = router_with_tools(vec![("ping", serde_json::json!("pong"))]).await;
        let intent = tool_call_intent(authed_caller(), "ping", None);
        let outcome = router.dispatch(intent).await;
        assert!(outcome.trace.iter().any(|e| e.step == "policy_passed"));
        assert!(outcome.trace.iter().any(|e| e.step == "tool:ping"));
    }

    #[tokio::test]
    async fn tool_call_trace_step_includes_tool_name() {
        let router = router_with_tools(vec![("special_tool", serde_json::json!(1))]).await;
        let intent = tool_call_intent(authed_caller(), "special_tool", None);
        let outcome = router.dispatch(intent).await;
        assert!(outcome.trace.iter().any(|e| e.step == "tool:special_tool"));
    }

    #[tokio::test]
    async fn tool_receives_input_from_payload() {
        let reg = ToolRegistry::new();
        reg.register(Arc::new(EchoTool), "owner").await.unwrap();
        let router = Router::new(PolicyChain::default(), reg);
        let input_val = serde_json::json!({ "x": 42 });
        let intent = tool_call_intent(authed_caller(), "echo", Some(input_val.clone()));
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.status, OutcomeStatus::Ok);
        assert_eq!(outcome.payload, input_val);
    }

    #[tokio::test]
    async fn tool_receives_null_input_when_payload_has_no_input_key() {
        let reg = ToolRegistry::new();
        reg.register(Arc::new(EchoTool), "owner").await.unwrap();
        let router = Router::new(PolicyChain::default(), reg);
        let intent = tool_call_intent(authed_caller(), "echo", None);
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.status, OutcomeStatus::Ok);
        assert_eq!(outcome.payload, serde_json::Value::Null);
    }

    // ── ToolCall — errors ─────────────────────────────────────────────────

    #[tokio::test]
    async fn tool_call_to_unregistered_tool_returns_tool_error() {
        let router = router_with_tools(vec![]).await;
        let intent = tool_call_intent(authed_caller(), "nonexistent", None);
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.status, OutcomeStatus::ToolError);
    }

    #[tokio::test]
    async fn tool_not_found_payload_contains_error() {
        let router = router_with_tools(vec![]).await;
        let intent = tool_call_intent(authed_caller(), "missing", None);
        let outcome = router.dispatch(intent).await;
        assert!(outcome.payload.get("error").is_some());
    }

    #[tokio::test]
    async fn missing_tool_name_in_payload_returns_tool_error() {
        let router = router_with_tools(vec![]).await;
        // payload has no "tool_name" key
        let intent = Intent::new(
            IntentKind::ToolCall,
            authed_caller(),
            serde_json::json!({}),
        );
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.status, OutcomeStatus::ToolError);
    }

    // ── Unknown/unrouted intent kinds ──────────────────────────────────────

    #[tokio::test]
    async fn agent_delegate_returns_tool_error() {
        let router = router_with_tools(vec![]).await;
        let intent = Intent::new(IntentKind::AgentDelegate, authed_caller(), serde_json::Value::Null);
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.status, OutcomeStatus::ToolError);
    }

    #[tokio::test]
    async fn resource_fetch_returns_tool_error() {
        let router = router_with_tools(vec![]).await;
        let intent = Intent::new(IntentKind::ResourceFetch, authed_caller(), serde_json::Value::Null);
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.status, OutcomeStatus::ToolError);
    }

    #[tokio::test]
    async fn custom_kind_returns_tool_error() {
        let router = router_with_tools(vec![]).await;
        let intent = Intent::new(
            IntentKind::Custom("unknown_action".into()),
            authed_caller(),
            serde_json::Value::Null,
        );
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.status, OutcomeStatus::ToolError);
    }

    // ── ID preservation ────────────────────────────────────────────────────

    #[tokio::test]
    async fn ok_outcome_preserves_intent_id() {
        let router = router_with_tools(vec![]).await;
        let intent = Intent::new(IntentKind::PolicyQuery, authed_caller(), serde_json::Value::Null);
        let id = intent.id;
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.intent_id, id);
    }

    #[tokio::test]
    async fn tool_error_outcome_preserves_intent_id() {
        let router = router_with_tools(vec![]).await;
        let intent = tool_call_intent(authed_caller(), "missing", None);
        let id = intent.id;
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.intent_id, id);
    }

    // ── System caller bypass ───────────────────────────────────────────────

    #[tokio::test]
    async fn system_caller_can_invoke_tools() {
        let router = router_with_tools(vec![("sys_tool", serde_json::json!(99))]).await;
        let intent = tool_call_intent(system_caller(), "sys_tool", None);
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.status, OutcomeStatus::Ok);
        assert_eq!(outcome.payload, serde_json::json!(99));
    }

    #[tokio::test]
    async fn system_caller_can_query_policy() {
        let router = router_with_tools(vec![]).await;
        let intent = Intent::new(IntentKind::PolicyQuery, system_caller(), serde_json::Value::Null);
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.status, OutcomeStatus::Ok);
    }

    // ── Denied tool constraint respected by router via policy ──────────────

    #[tokio::test]
    async fn denied_tool_constraint_prevents_dispatch() {
        let router = router_with_tools(vec![("secret", serde_json::json!("data"))]).await;
        let mut intent = tool_call_intent(authed_caller(), "secret", None);
        intent.constraints.denied_tools = vec!["secret".into()];
        let outcome = router.dispatch(intent).await;
        assert_eq!(outcome.status, OutcomeStatus::PolicyDenied);
    }
}
