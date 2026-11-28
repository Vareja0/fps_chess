//! Persistence. PostgreSQL holds accounts and progress; Redis holds session
//! tokens and pub/sub between server processes. Both are optional so the
//! game runs locally with no infrastructure: a missing store, a failed
//! connect, or a failed migration degrades to running without it (D9).

use crate::config::Config;

#[derive(Clone)]
pub struct Storage {
    pub db: Option<sqlx::PgPool>,
    pub redis: Option<redis::aio::MultiplexedConnection>,
}

impl Storage {
    /// No PostgreSQL, no Redis (tests).
    #[cfg(test)]
    pub fn none() -> Self {
        Self {
            db: None,
            redis: None,
        }
    }

    pub async fn connect(config: &Config) -> anyhow::Result<Self> {
        let db = match &config.database_url {
            Some(url) => match connect_db(url).await {
                Ok(pool) => {
                    tracing::info!("connected to PostgreSQL, migrations applied");
                    Some(pool)
                }
                Err(e) => {
                    tracing::warn!(error = %e, "PostgreSQL unavailable, running without accounts persistence");
                    None
                }
            },
            None => {
                tracing::warn!("DATABASE_URL unset, running without PostgreSQL");
                None
            }
        };
        let redis = match &config.redis_url {
            Some(url) => match connect_redis(url).await {
                Ok(conn) => {
                    tracing::info!("connected to Redis");
                    Some(conn)
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Redis unavailable, running without session tokens");
                    None
                }
            },
            None => {
                tracing::warn!("REDIS_URL unset, running without Redis");
                None
            }
        };
        Ok(Self { db, redis })
    }
}

async fn connect_db(url: &str) -> anyhow::Result<sqlx::PgPool> {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(10)
        .connect(url)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

async fn connect_redis(url: &str) -> anyhow::Result<redis::aio::MultiplexedConnection> {
    Ok(redis::Client::open(url)?
        .get_multiplexed_async_connection()
        .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A store that can't be reached must not abort startup: the game runs
    /// guest-only (D9).
    #[tokio::test]
    async fn failed_connect_degrades_to_none() {
        let config = Config {
            bind_addr: "0.0.0.0:0".into(),
            database_url: Some("postgres://127.0.0.1:1/nope".into()),
            redis_url: Some("redis://127.0.0.1:1/".into()),
            static_dir: None,
            trusted_proxies: Vec::new(),
        };
        let storage = Storage::connect(&config).await.unwrap();
        assert!(storage.db.is_none());
        assert!(storage.redis.is_none());
    }
}
