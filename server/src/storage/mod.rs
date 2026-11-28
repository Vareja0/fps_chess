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

/// Fresh PostgreSQL databases for the `pg_` tests (plan postgres-ci-tests D1–D3).
#[cfg(test)]
pub mod test_db {
    /// `TEST_DATABASE_URL` if the tests should run (D2): `None` (skip) when
    /// it is unset or empty, a panic when that happens in CI.
    pub fn skip_or_panic(url: Option<&str>, ci: bool) -> Option<&str> {
        match url.filter(|u| !u.is_empty()) {
            Some(url) => Some(url),
            None if ci => panic!("TEST_DATABASE_URL must be set in CI"),
            None => None,
        }
    }

    /// One test's own database, every migration applied (D3).
    pub struct TestDb {
        pub pool: sqlx::PgPool,
        name: String,
        admin_url: String,
    }

    impl TestDb {
        /// A fresh database with every migration, or `None` to skip (D2).
        pub async fn fresh() -> Option<TestDb> {
            let db = Self::create().await?;
            sqlx::migrate!("./migrations")
                .run(&db.pool)
                .await
                .expect("migrations apply");
            Some(db)
        }

        /// An empty fresh database.
        async fn create() -> Option<TestDb> {
            use sqlx::{postgres::PgConnectOptions, Connection, Executor};
            use std::str::FromStr;
            let env = std::env::var("TEST_DATABASE_URL").ok();
            let ci = std::env::var("CI").is_ok_and(|v| !v.is_empty());
            let Some(admin_url) = skip_or_panic(env.as_deref(), ci) else {
                eprintln!("skipped: TEST_DATABASE_URL unset");
                return None;
            };
            let name = format!("fps_test_{}", uuid::Uuid::new_v4().simple());
            let mut admin = sqlx::PgConnection::connect(admin_url)
                .await
                .expect("connect to TEST_DATABASE_URL");
            admin
                .execute(format!("CREATE DATABASE {name}").as_str())
                .await
                .expect("create the test database");
            admin.close().await.ok();
            let options = PgConnectOptions::from_str(admin_url)
                .expect("TEST_DATABASE_URL parses")
                .database(&name);
            let pool = sqlx::postgres::PgPoolOptions::new()
                .max_connections(5)
                .connect_with(options)
                .await
                .expect("connect to the test database");
            Some(TestDb {
                pool,
                name,
                admin_url: admin_url.to_string(),
            })
        }

        /// Close the pool and drop the database; a failed drop only warns.
        pub async fn close(self) {
            use sqlx::{Connection, Executor};
            self.pool.close().await;
            let dropped = async {
                let mut admin = sqlx::PgConnection::connect(&self.admin_url).await?;
                admin
                    .execute(format!("DROP DATABASE {} WITH (FORCE)", self.name).as_str())
                    .await?;
                admin.close().await
            };
            if let Err(e) = dropped.await {
                eprintln!("warning: test database {} not dropped: {e}", self.name);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// H1: every migration applies to an empty database.
    #[tokio::test]
    async fn pg_migrations_apply_from_empty() {
        let Some(db) = test_db::TestDb::fresh().await else {
            return;
        };
        for table in ["accounts", "progress", "matches", "duels"] {
            let exists: bool = sqlx::query_scalar("SELECT to_regclass($1) IS NOT NULL")
                .bind(format!("public.{table}"))
                .fetch_one(&db.pool)
                .await
                .unwrap();
            assert!(exists, "{table}");
        }
        let applied: Vec<(i64, bool)> =
            sqlx::query_as("SELECT version, success FROM _sqlx_migrations ORDER BY version")
                .fetch_all(&db.pool)
                .await
                .unwrap();
        let expected: Vec<(i64, bool)> = sqlx::migrate!("./migrations")
            .iter()
            .map(|m| (m.version, true))
            .collect();
        assert_eq!(applied, expected);
        db.close().await;
    }

    #[test]
    fn pg_tests_skip_locally_but_never_in_ci() {
        // H2
        use test_db::skip_or_panic;
        assert_eq!(skip_or_panic(None, false), None);
        assert_eq!(skip_or_panic(Some(""), false), None);
        assert_eq!(
            skip_or_panic(Some("postgres://x/y"), false),
            Some("postgres://x/y")
        );
        assert_eq!(
            skip_or_panic(Some("postgres://x/y"), true),
            Some("postgres://x/y")
        );
        let ci_without_url = std::panic::catch_unwind(|| skip_or_panic(None, true));
        let message = ci_without_url.expect_err("CI without a URL panics");
        let text = message
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| message.downcast_ref::<String>().cloned())
            .unwrap();
        assert_eq!(text, "TEST_DATABASE_URL must be set in CI");
    }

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
