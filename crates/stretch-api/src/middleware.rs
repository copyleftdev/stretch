use axum::{
    body::Body,
    http::{Request, Response},
    middleware::Next,
};

/// Emit a structured log line per request.
pub async fn request_trace(req: Request<Body>, next: Next) -> Response<Body> {
    let method = req.method().clone();
    let uri = req.uri().clone();
    let span = tracing::info_span!("http_request", %method, %uri);
    let _guard = span.enter();

    let resp = next.run(req).await;
    tracing::info!(status = resp.status().as_u16(), "request complete");
    resp
}
