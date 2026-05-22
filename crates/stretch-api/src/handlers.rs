use axum::{
    extract::State,
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use stretch_core::intent::{Caller, CallerKind, Intent, IntentKind};
use uuid::Uuid;

use crate::state::AppState;

/// GET /health
pub async fn health() -> impl IntoResponse {
    Json(serde_json::json!({
        "status": "ok",
        "kernel": stretch_core::KERNEL_NAME,
        "version": stretch_core::KERNEL_VERSION,
    }))
}

/// POST /v1/intent
#[derive(Debug, Deserialize)]
pub struct IntentRequest {
    pub kind: String,
    pub caller_id: String,
    pub tenant: Option<String>,
    pub payload: serde_json::Value,
}

#[derive(Debug, Serialize)]
pub struct IntentResponse {
    pub id: Uuid,
    pub status: String,
    pub payload: serde_json::Value,
}

pub async fn dispatch_intent(
    State(state): State<AppState>,
    Json(req): Json<IntentRequest>,
) -> impl IntoResponse {
    let kind = match req.kind.as_str() {
        "tool_call" => IntentKind::ToolCall,
        "policy_query" => IntentKind::PolicyQuery,
        "agent_delegate" => IntentKind::AgentDelegate,
        "resource_fetch" => IntentKind::ResourceFetch,
        other => IntentKind::Custom(other.to_owned()),
    };

    let caller = Caller {
        id: req.caller_id,
        kind: CallerKind::Human,
        tenant: req.tenant,
    };

    let intent = Intent::new(kind, caller, req.payload);
    let outcome = state.router.dispatch(intent).await;

    let status_code = match outcome.status {
        stretch_core::intent::OutcomeStatus::Ok => StatusCode::OK,
        stretch_core::intent::OutcomeStatus::PolicyDenied => StatusCode::FORBIDDEN,
        stretch_core::intent::OutcomeStatus::Timeout => StatusCode::GATEWAY_TIMEOUT,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };

    (
        status_code,
        Json(IntentResponse {
            id: outcome.intent_id,
            status: format!("{:?}", outcome.status).to_lowercase(),
            payload: outcome.payload,
        }),
    )
}

/// GET /v1/tools — list all tools visible through the federation gateway
pub async fn list_tools(State(state): State<AppState>) -> impl IntoResponse {
    let tools = state.gateway.all_tools().await;
    Json(serde_json::json!({ "tools": tools }))
}
