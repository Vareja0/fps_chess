use std::sync::Arc;

use anyhow::Context;
use tracing_subscriber::EnvFilter;

mod config;
mod game;
mod gateway;
// Not wired into matches until #5 (chess phase).
#[allow(dead_code)]
mod rules;
mod services;
mod storage;

use config::Config;
use services::matchmaking::Matchmaker;

/// Shared handles every request/session can reach.
pub struct AppState {
    pub matchmaker: Matchmaker,
    pub storage: storage::Storage,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,server=debug")),
        )
        .init();

    let config = Config::from_env()?;
    let storage = storage::Storage::connect(&config).await?;
    let state = Arc::new(AppState {
        matchmaker: Matchmaker::new(),
        storage,
    });

    let app = gateway::router(state);
    let listener = tokio::net::TcpListener::bind(&config.bind_addr)
        .await
        .with_context(|| format!("bind {}", config.bind_addr))?;
    tracing::info!("listening on {}", config.bind_addr);
    axum::serve(listener, app).await?;
    Ok(())
}
