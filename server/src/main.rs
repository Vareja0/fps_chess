use std::sync::Arc;

use anyhow::Context;
use tracing_subscriber::EnvFilter;

mod config;
mod game;
mod gateway;
mod metrics;
mod rules;
mod services;
mod shutdown;
mod storage;

use config::Config;
use services::matchmaking::Matchmaker;

/// Shared handles every request/session can reach.
pub struct AppState {
    pub matchmaker: Matchmaker,
    pub storage: storage::Storage,
    /// Account signup/login (`None` without PostgreSQL, D9).
    pub accounts: Option<std::sync::Arc<dyn services::accounts::AccountStore>>,
    /// Session tokens (`None` without Redis, D9).
    pub sessions: Option<std::sync::Arc<dyn services::session_tokens::SessionStore>>,
    /// Match history reads (`None` without PostgreSQL, plan match-history D12).
    pub history: Option<std::sync::Arc<dyn services::history::MatchHistoryStore>>,
    /// Attempt limits on login and signup (`None` without Redis, plan auth-throttle D13).
    pub throttle: Option<services::throttle::Throttle>,
    /// The server's **Metrics** (plan observability D3).
    pub metrics: metrics::Metrics,
    /// `TRUSTED_PROXIES`, for the client IP of a **Client error report**
    /// (plan observability D6; `throttle` has its own copy).
    pub trusted_proxies: Vec<ipnet::IpNet>,
    /// The **Report limit** (plan observability D6).
    pub report_limit: services::report_limit::ReportLimit,
    /// The **Socket limits** (plan socket-limits D5).
    pub socket_limits: gateway::limits::SocketLimits,
    /// The **Server restart** (plan server-restart D3).
    pub shutdown: shutdown::Shutdown,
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
    // First, so every part that counts gets the same set (plan observability D3).
    let metrics = metrics::Metrics::new(&config.build_id);
    let storage = storage::Storage::connect(&config).await?;
    // Tokens from before the per-account index (plan account-settings D4),
    // indexed before any request is served; a failure is logged, not fatal.
    let sessions = match storage.redis.clone() {
        Some(conn) => {
            let store =
                services::session_tokens::RedisSessionStore::new(conn).metered(metrics.clone());
            match store.index_existing().await {
                Ok(n) => tracing::info!(indexed = n, "session tokens indexed"),
                Err(_) => tracing::warn!("session tokens only partly indexed"),
            }
            Some(Arc::new(store) as Arc<dyn services::session_tokens::SessionStore>)
        }
        None => None,
    };
    let shutdown = shutdown::Shutdown::default();
    let state = Arc::new(AppState {
        socket_limits: Default::default(),
        shutdown: shutdown.clone(),
        matchmaker: Matchmaker::new(storage.clone())
            .metered(metrics.clone())
            .duel_limit(config.duel_time_limit)
            .shutdown(shutdown.clone()),
        accounts: storage.db.clone().map(|pool| {
            Arc::new(services::accounts::PgAccountStore::new(pool).metered(metrics.clone()))
                as Arc<dyn services::accounts::AccountStore>
        }),
        history: storage.db.clone().map(|pool| {
            Arc::new(services::history::PgMatchHistoryStore::new(pool).metered(metrics.clone()))
                as Arc<dyn services::history::MatchHistoryStore>
        }),
        sessions,
        throttle: storage.redis.clone().map(|conn| {
            services::throttle::Throttle::new(
                Arc::new(services::throttle::RedisAttemptStore::new(conn).metered(metrics.clone())),
                config.trusted_proxies.clone(),
            )
        }),
        storage,
        metrics,
        trusted_proxies: config.trusted_proxies.clone(),
        report_limit: Default::default(),
    });

    if let Some(addr) = config.metrics_addr {
        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .with_context(|| format!("bind METRICS_ADDR {addr}"))?;
        tracing::info!("metrics on {addr}");
        let metrics_app = gateway::metrics_router(state.clone());
        // A failure here is logged; the game server keeps running (D1).
        tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, metrics_app).await {
                tracing::error!(error = %e, "metrics listener stopped");
            }
        });
    }
    let app = gateway::router(state, config.static_dir.clone());
    let listener = tokio::net::TcpListener::bind(&config.bind_addr)
        .await
        .with_context(|| format!("bind {}", config.bind_addr))?;
    tracing::info!("listening on {}", config.bind_addr);
    tokio::select! {
        served = gateway::serve(listener, app) => served?,
        () = restart(shutdown, config.shutdown_grace) => {}
    }
    Ok(())
}

/// How long after the last match the process stays up, so the last notices
/// leave their sockets (plan server-restart D2).
const FLUSH: std::time::Duration = std::time::Duration::from_secs(1);

/// The **Server restart** (plan server-restart D2): on the first SIGTERM or
/// Ctrl-C, begin it and wait until nothing holds it up (at most the grace and
/// 5 s), then `FLUSH`; a second signal ends the wait at once.
async fn restart(shutdown: shutdown::Shutdown, grace: std::time::Duration) {
    // Registered once, so a quick second signal is never lost between two.
    let mut signals = StopSignals::new();
    signals.next().await;
    tracing::warn!(
        grace_secs = grace.as_secs(),
        "server restart: finishing running matches"
    );
    shutdown.begin(grace);
    tokio::select! {
        () = shutdown.drained() => tracing::info!("server restart: no match left"),
        () = tokio::time::sleep(grace + std::time::Duration::from_secs(5)) => {
            tracing::warn!("server restart: grace over");
        }
        () = signals.next() => {
            tracing::warn!("server restart: second signal, exiting now");
            return;
        }
    }
    tokio::time::sleep(FLUSH).await;
}

/// SIGTERM (Docker's stop) and SIGINT (Ctrl-C), as one stream.
struct StopSignals {
    #[cfg(unix)]
    term: Option<tokio::signal::unix::Signal>,
    #[cfg(unix)]
    int: Option<tokio::signal::unix::Signal>,
}

impl StopSignals {
    fn new() -> Self {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{signal, SignalKind};
            Self {
                term: signal(SignalKind::terminate()).ok(),
                int: signal(SignalKind::interrupt()).ok(),
            }
        }
        #[cfg(not(unix))]
        Self {}
    }

    /// The next stop signal.
    async fn next(&mut self) {
        #[cfg(unix)]
        {
            async fn recv(s: &mut Option<tokio::signal::unix::Signal>) {
                match s {
                    Some(s) => {
                        s.recv().await;
                    }
                    None => std::future::pending().await,
                }
            }
            tokio::select! {
                () = recv(&mut self.term) => {}
                () = recv(&mut self.int) => {}
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
        }
    }
}
