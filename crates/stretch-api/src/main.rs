use std::net::SocketAddr;
use stretch_api::{app::build_router, state::AppBuilder};
use stretch_observe::{init_tracing, TracingConfig};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    init_tracing(TracingConfig::default());

    let state = AppBuilder::new().build().await?;
    let app = build_router(state);

    let addr: SocketAddr = std::env::var("STRETCH_BIND")
        .unwrap_or_else(|_| "0.0.0.0:8080".into())
        .parse()?;

    tracing::info!(%addr, "stretch kernel listening");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
