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

/// Fresh PostgreSQL databases for the `pg_` tests (plan postgres-ci-tests
/// D1–D3) and Redis connections for the `redis_` tests (plan redis-ci-tests).
#[cfg(test)]
pub mod test_db {
    /// The URL in variable `name` if the tests should run (postgres-ci-tests
    /// D2): `None` (skip) when it is unset or empty, a panic when that
    /// happens in CI.
    pub fn skip_or_panic<'a>(name: &str, url: Option<&'a str>, ci: bool) -> Option<&'a str> {
        match url.filter(|u| !u.is_empty()) {
            Some(url) => Some(url),
            None if ci => panic!("{name} must be set in CI"),
            None => None,
        }
    }

    /// `name`'s URL, or `None` under the skip rule, after printing `skipped: <name> unset`.
    fn url_of(name: &str) -> Option<String> {
        let env = std::env::var(name).ok();
        let ci = std::env::var("CI").is_ok_and(|v| !v.is_empty());
        let url = skip_or_panic(name, env.as_deref(), ci).map(str::to_string);
        if url.is_none() {
            eprintln!("skipped: {name} unset");
        }
        url
    }

    /// A connection to `TEST_REDIS_URL`'s server on logical database `db`
    /// (overriding any `/N` in the URL), or `None` to skip (redis-ci-tests D2).
    pub async fn redis(db: i64) -> Option<redis::aio::MultiplexedConnection> {
        use redis::IntoConnectionInfo;
        let mut info = url_of("TEST_REDIS_URL")?
            .into_connection_info()
            .expect("TEST_REDIS_URL parses");
        info.redis.db = db;
        Some(
            redis::Client::open(info)
                .expect("a Redis client")
                .get_multiplexed_async_connection()
                .await
                .expect("connect to TEST_REDIS_URL"),
        )
    }

    /// A fixed instant `minute` minutes after a reference time (D11).
    pub fn when(minute: i64) -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::from_timestamp(1_800_000_000 + minute * 60, 0).unwrap()
    }

    /// The password every test account is created with.
    pub const PASSWORD: &str = "hunter2hunter2";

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

        /// A fresh database with only the migrations up to `version`
        /// (D3), to seed rows a later migration must rewrite.
        pub async fn at(version: i64) -> Option<TestDb> {
            let db = Self::create().await?;
            // `Migrator` is not `Clone`: a new one over the first migrations.
            let all = sqlx::migrate!("./migrations");
            let first = sqlx::migrate::Migrator {
                migrations: std::borrow::Cow::Owned(
                    all.iter()
                        .filter(|m| m.version <= version)
                        .cloned()
                        .collect(),
                ),
                ignore_missing: false,
                locking: true,
                no_tx: false,
            };
            first
                .run(&db.pool)
                .await
                .expect("the first migrations apply");
            Some(db)
        }

        /// Apply the migrations [`TestDb::at`] left out.
        pub async fn migrate_rest(&self) {
            sqlx::migrate!("./migrations")
                .run(&self.pool)
                .await
                .expect("the remaining migrations apply");
        }

        /// An empty fresh database.
        async fn create() -> Option<TestDb> {
            use sqlx::{postgres::PgConnectOptions, Connection, Executor};
            use std::str::FromStr;
            let admin_url = url_of("TEST_DATABASE_URL")?;
            let admin_url = admin_url.as_str();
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

        /// A new account `name` (with its progress row), through the production store (D7).
        pub async fn account(&self, name: &str) -> uuid::Uuid {
            use crate::services::accounts::{AccountStore, PgAccountStore};
            PgAccountStore::new(self.pool.clone())
                .create(name, PASSWORD)
                .await
                .expect("test account created")
                .0
                .id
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
mod balance_report;

#[cfg(test)]
mod tests {
    use super::*;

    /// H3: 0007 gives every existing account a deviation from its games played.
    #[tokio::test]
    async fn pg_0007_backfills_deviation_from_games_played() {
        let Some(db) = test_db::TestDb::at(6).await else {
            return;
        };
        let mut ids = Vec::new();
        for (i, played) in [0, 15, 30, 45].into_iter().enumerate() {
            let id = uuid::Uuid::new_v4();
            sqlx::query("INSERT INTO accounts (id, username, password_hash) VALUES ($1, $2, 'x')")
                .bind(id)
                .bind(format!("player{i}"))
                .execute(&db.pool)
                .await
                .unwrap();
            sqlx::query(
                "INSERT INTO progress (account_id, matches_played, matches_won, rating) \
                 VALUES ($1, $2, 0, 1300)",
            )
            .bind(id)
            .bind(played)
            .execute(&db.pool)
            .await
            .unwrap();
            ids.push(id);
        }
        db.migrate_rest().await;
        for (id, expected) in ids.into_iter().zip([350.0, 250.0, 150.0, 150.0]) {
            let (deviation, volatility, last, rating): (
                f64,
                f64,
                Option<chrono::DateTime<chrono::Utc>>,
                i32,
            ) = sqlx::query_as(
                "SELECT rating_deviation, volatility, last_rated_at, rating \
                     FROM progress WHERE account_id = $1",
            )
            .bind(id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
            assert!(
                (deviation - expected).abs() < 1e-9,
                "{deviation} != {expected}"
            );
            assert!((volatility - 0.06).abs() < 1e-12);
            assert_eq!(last, None);
            assert_eq!(rating, 1300);
        }
        db.close().await;
    }

    /// H4 (time-controls H4): matches from before 0006 read 10+0.
    #[tokio::test]
    async fn pg_0006_old_matches_read_10_0() {
        let Some(db) = test_db::TestDb::at(5).await else {
            return;
        };
        let id = uuid::Uuid::new_v4();
        sqlx::query(
            "INSERT INTO matches (id, white_name, black_name, winner, reason, started_at, finished_at) \
             VALUES ($1, 'a', 'b', 'white', 'checkmate', now(), now())",
        )
        .bind(id)
        .execute(&db.pool)
        .await
        .unwrap();
        db.migrate_rest().await;
        let tc: String = sqlx::query_scalar("SELECT time_control FROM matches WHERE id = $1")
            .bind(id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert_eq!(tc, "10+0");
        db.close().await;
    }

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
    fn skip_rule_skips_locally_but_panics_in_ci() {
        // postgres-ci-tests H2, redis-ci-tests H1
        use test_db::skip_or_panic;
        const PG: &str = "TEST_DATABASE_URL";
        const REDIS: &str = "TEST_REDIS_URL";
        assert_eq!(skip_or_panic(PG, None, false), None);
        assert_eq!(skip_or_panic(PG, Some(""), false), None);
        assert_eq!(skip_or_panic(REDIS, Some(""), false), None);
        assert_eq!(
            skip_or_panic(PG, Some("postgres://x/y"), false),
            Some("postgres://x/y")
        );
        assert_eq!(
            skip_or_panic(PG, Some("postgres://x/y"), true),
            Some("postgres://x/y")
        );
        let panic_text = |name: &'static str| {
            let message = std::panic::catch_unwind(|| skip_or_panic(name, None, true))
                .expect_err("CI without a URL panics");
            message
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| message.downcast_ref::<String>().cloned())
                .unwrap()
        };
        assert_eq!(panic_text(PG), "TEST_DATABASE_URL must be set in CI");
        assert_eq!(panic_text(REDIS), "TEST_REDIS_URL must be set in CI");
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
            metrics_addr: None,
            build_id: "dev".into(),
            duel_time_limit: crate::game::DUEL_TIME_LIMIT,
            shutdown_grace: std::time::Duration::from_secs(300),
        };
        let storage = Storage::connect(&config).await.unwrap();
        assert!(storage.db.is_none());
        assert!(storage.redis.is_none());
    }
}
