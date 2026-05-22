use axum::{
    middleware,
    routing::{get, post},
    Router,
};
use tower_http::cors::CorsLayer;

use crate::{
    handlers::{dispatch_intent, health, list_tools},
    middleware::request_trace,
    state::AppState,
};

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/v1/intent", post(dispatch_intent))
        .route("/v1/tools", get(list_tools))
        .layer(middleware::from_fn(request_trace))
        .layer(CorsLayer::permissive())
        .with_state(state)
}
