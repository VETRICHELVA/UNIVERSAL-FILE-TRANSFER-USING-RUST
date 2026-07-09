pub mod routes;
pub mod session;

use anyhow::Context;
use routes::build_router;
use session::SharedState;
use std::net::SocketAddr;
use tokio::net::TcpListener;
use tower_http::trace::TraceLayer;
use tracing::info;

pub async fn run(bind: &str) -> anyhow::Result<()> {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();

    let addr: SocketAddr = bind.parse().context("invalid bind address")?;
    let state = SharedState::default();
    let app = build_router(state).layer(TraceLayer::new_for_http());
    let listener = TcpListener::bind(addr).await?;
    info!("relay listening on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}
