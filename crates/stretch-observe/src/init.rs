use tracing_subscriber::{fmt, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

#[derive(Debug, Clone)]
pub struct TracingConfig {
    pub json: bool,
    pub otlp_endpoint: Option<String>,
    pub service_name: String,
}

impl Default for TracingConfig {
    fn default() -> Self {
        Self {
            json: std::env::var("LOG_JSON").map(|v| v == "1" || v == "true").unwrap_or(false),
            otlp_endpoint: std::env::var("OTLP_ENDPOINT").ok(),
            service_name: "stretch".into(),
        }
    }
}

pub fn init_tracing(cfg: TracingConfig) {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("stretch=debug,info"));

    if cfg.json {
        tracing_subscriber::registry()
            .with(filter)
            .with(fmt::layer().json().flatten_event(true))
            .init();
    } else {
        tracing_subscriber::registry()
            .with(filter)
            .with(fmt::layer().compact())
            .init();
    }

    tracing::info!(service = %cfg.service_name, "tracing initialized");
}
