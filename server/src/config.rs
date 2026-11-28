//! Runtime configuration from environment variables (see `.env.example`).

pub struct Config {
    /// `BIND_ADDR`, default `0.0.0.0:3000`.
    pub bind_addr: String,
    /// `DATABASE_URL`. Unset = run without PostgreSQL.
    pub database_url: Option<String>,
    /// `REDIS_URL`. Unset = run without Redis.
    pub redis_url: Option<String>,
    /// `STATIC_DIR`: the built client (`client/dist`) to serve. Unset = API only
    /// (in development Vite serves the client).
    pub static_dir: Option<std::path::PathBuf>,
    /// `TRUSTED_PROXIES`: the proxies whose `X-Forwarded-For` names the client
    /// (plan auth-throttle D9). Unset = none; a malformed entry fails startup.
    pub trusted_proxies: Vec<ipnet::IpNet>,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        Ok(Self {
            bind_addr: var("BIND_ADDR").unwrap_or_else(|| "0.0.0.0:3000".into()),
            database_url: var("DATABASE_URL"),
            redis_url: var("REDIS_URL"),
            static_dir: var("STATIC_DIR").map(Into::into),
            trusted_proxies: crate::services::throttle::parse_trusted(
                &var("TRUSTED_PROXIES").unwrap_or_default(),
            )?,
        })
    }
}
