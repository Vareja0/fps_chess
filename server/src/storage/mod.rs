//! Persistence. PostgreSQL holds accounts and progress; Redis holds sessions
//! and pub/sub between server processes. Both are optional so the game
//! runs locally with no infrastructure.

use crate::config::Config;

pub struct Storage {
    #[allow(dead_code)] // read once accounts are implemented
    pub db: Option<sqlx::PgPool>,
    #[allow(dead_code)] // read once sessions/pub-sub are implemented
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
            Some(url) => {
                let pool = sqlx::postgres::PgPoolOptions::new()
                    .max_connections(10)
                    .connect(url)
                    .await?;
                tracing::info!("connected to PostgreSQL");
                Some(pool)
            }
            None => {
                tracing::warn!("DATABASE_URL unset, running without PostgreSQL");
                None
            }
        };
        let redis = match &config.redis_url {
            Some(url) => {
                let conn = redis::Client::open(url.as_str())?
                    .get_multiplexed_async_connection()
                    .await?;
                tracing::info!("connected to Redis");
                Some(conn)
            }
            None => {
                tracing::warn!("REDIS_URL unset, running without Redis");
                None
            }
        };
        Ok(Self { db, redis })
    }
}
