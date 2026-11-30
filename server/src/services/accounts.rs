//! Accounts: signup and login (plan accounts, ADR-0009). Usernames are
//! unique case-insensitively; passwords are argon2id PHC strings.

use argon2::password_hash::phc::{PasswordHash, SaltString};
use argon2::{Argon2, PasswordHasher, PasswordVerifier};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Serialize;
use shared::protocol::AccountSummary;

use crate::services::{
    leaderboard::Standing,
    progress::{provisional_now, Stored},
};
use uuid::Uuid;

/// A registered player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: Uuid,
    pub username: String,
}

/// What the **Profile page** shows about an account (plan player-hub D4,
/// D18): `GET /api/me`'s body. Mirrored by hand in `client/src/net/profile.ts`
/// (`Profile`, `parseProfile`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccountProfile {
    pub username: String,
    pub member_since: DateTime<Utc>,
    pub rating: i32,
    pub matches_played: u32,
    pub matches_won: u32,
    pub matches_drawn: u32,
    /// A **Provisional rating** (plan glicko-ratings D6); never the f64 deviation itself.
    pub provisional: bool,
}

impl AccountProfile {
    /// The login summary (no draws: `AccountSummary` is unchanged, D18).
    pub fn summary(&self) -> AccountSummary {
        AccountSummary {
            username: self.username.clone(),
            matches_played: self.matches_played,
            matches_won: self.matches_won,
            rating: self.rating,
            provisional: self.provisional,
        }
    }
}

/// The account store could not be read (a 503).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfileUnavailable;

/// Why `AccountStore::create` refused: maps to 400 (invalid) and 409
/// (taken); `Unavailable` is any store failure (500) (D1/D14).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateError {
    InvalidUsername,
    InvalidPassword,
    UsernameTaken,
    Unavailable,
}

/// Why a password change was refused (plan account-settings D9), checked in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordChangeError {
    NoAccount,
    WrongPassword,
    InvalidPassword,
    Unavailable,
}

/// Why an **Account deletion** was refused (plan account-settings D9), checked in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteError {
    NoAccount,
    WrongPassword,
    Unavailable,
}

/// Why `AccountStore::verify_login` refused: `WrongCredentials` is one
/// variant on purpose — unknown user and bad password are
/// indistinguishable (401). `Unavailable` is a store failure (503).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginError {
    WrongCredentials,
    Unavailable,
}

/// Username rules (D9): 3–20 characters of `A–Z a–z 0–9 _ -`.
pub fn check_username(username: &str) -> Result<(), CreateError> {
    let ascii = username
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if !(3..=20).contains(&username.len()) || !ascii {
        return Err(CreateError::InvalidUsername);
    }
    Ok(())
}

/// Password rules (D9): 8 to 128 characters. The cap keeps an
/// unauthenticated request from making argon2 hash megabytes.
pub fn check_password(password: &str) -> Result<(), CreateError> {
    if !(8..=128).contains(&password.chars().count()) {
        return Err(CreateError::InvalidPassword);
    }
    Ok(())
}

/// argon2id with the OWASP parameters (Argon2's defaults: m=19 MiB, t=2,
/// p=1), PHC-encoded with a random salt.
pub fn hash_password(password: &str) -> Result<String, argon2::password_hash::Error> {
    let salt = SaltString::generate();
    let hash = Argon2::default().hash_password_with_salt(password.as_bytes(), &salt.to_salt())?;
    Ok(hash.to_string())
}

pub fn verify_password(password: &str, phc: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// `hash_password` off the async runtime: argon2 takes tens of ms of CPU,
/// which would stall match tick loops on the same worker.
async fn hash_blocking(password: &str) -> Option<String> {
    let password = password.to_owned();
    match tokio::task::spawn_blocking(move || hash_password(&password)).await {
        Ok(Ok(hash)) => Some(hash),
        Ok(Err(e)) => {
            tracing::error!(error = %e, "password hashing failed");
            None
        }
        Err(e) => {
            tracing::error!(error = %e, "password hashing task failed");
            None
        }
    }
}

/// `verify_password` off the async runtime. With no stored hash (unknown
/// user) it still runs argon2 against a fixed hash and answers `false`, so
/// login time doesn't reveal whether a username exists.
async fn verify_blocking(password: &str, phc: Option<String>) -> bool {
    static DUMMY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let password = password.to_owned();
    tokio::task::spawn_blocking(move || match phc {
        Some(phc) => verify_password(&password, &phc),
        None => {
            let dummy =
                DUMMY.get_or_init(|| hash_password("not a real password").unwrap_or_default());
            verify_password(&password, dummy);
            false
        }
    })
    .await
    .unwrap_or(false)
}

/// Account persistence behind a seam (D14): the sqlx impl talks to
/// PostgreSQL, the in-memory impl (tests) keeps the endpoint behaviour —
/// case-insensitive uniqueness, real argon2 verify — without either.
#[async_trait]
pub trait AccountStore: Send + Sync {
    async fn create(
        &self,
        username: &str,
        password: &str,
    ) -> Result<(Account, AccountSummary), CreateError>;
    async fn verify_login(
        &self,
        username: &str,
        password: &str,
    ) -> Result<(Account, AccountSummary), LoginError>;
    /// Account `id`'s profile; `None` only when there is no such account
    /// (a missing progress row reads as fresh progress, D5).
    async fn profile(&self, id: Uuid) -> Result<Option<AccountProfile>, ProfileUnavailable>;
    /// Replace account `id`'s password after verifying `current` (D3).
    async fn change_password(
        &self,
        id: Uuid,
        current: &str,
        new: &str,
    ) -> Result<(), PasswordChangeError>;
    /// Delete account `id` after verifying `password` (D6); progress goes with it.
    async fn delete(&self, id: Uuid, password: &str) -> Result<(), DeleteError>;
    /// Every account that may be ranked (plan leaderboard D7): a superset of
    /// the established ones, for `leaderboard::rank`.
    async fn standings(&self) -> Result<Vec<Standing>, ProfileUnavailable>;
}

/// Default stats for a fresh account (`progress` defaults, 0001).
fn fresh_summary(username: &str) -> AccountSummary {
    AccountSummary {
        username: username.into(),
        matches_played: 0,
        matches_won: 0,
        rating: 1200,
        provisional: true,
    }
}

pub struct PgAccountStore {
    pool: sqlx::PgPool,
    /// Counts every PostgreSQL error (plan observability D4).
    metrics: crate::metrics::Metrics,
}

impl PgAccountStore {
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self {
            pool,
            metrics: Default::default(),
        }
    }

    /// Count PostgreSQL errors in `metrics`.
    pub fn metered(mut self, metrics: crate::metrics::Metrics) -> Self {
        self.metrics = metrics;
        self
    }

    /// Account `id`'s password hash, `None` when there is no such account.
    async fn password_hash(&self, id: Uuid) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .inspect_err(|e| {
                self.metrics.postgres_failed();
                tracing::error!(error = %e, "password hash lookup failed");
            })
    }
}

#[async_trait]
impl AccountStore for PgAccountStore {
    async fn create(
        &self,
        username: &str,
        password: &str,
    ) -> Result<(Account, AccountSummary), CreateError> {
        check_username(username)?;
        check_password(password)?;
        let hash = hash_blocking(password)
            .await
            .ok_or(CreateError::Unavailable)?;
        let id = Uuid::new_v4();
        // One statement, so one transaction: the account and its progress row
        // exist together or not at all (a lone account could never log in).
        sqlx::query(
            "WITH a AS (INSERT INTO accounts (id, username, password_hash) \
             VALUES ($1, $2, $3) RETURNING id) \
             INSERT INTO progress (account_id) SELECT id FROM a",
        )
        .bind(id)
        .bind(username)
        .bind(&hash)
        .execute(&self.pool)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(db) if db.code().as_deref() == Some("23505") => {
                CreateError::UsernameTaken
            }
            _ => {
                self.metrics.postgres_failed();
                tracing::error!(error = %e, "account insert failed");
                CreateError::Unavailable
            }
        })?;
        Ok((
            Account {
                id,
                username: username.into(),
            },
            fresh_summary(username),
        ))
    }

    async fn verify_login(
        &self,
        username: &str,
        password: &str,
    ) -> Result<(Account, AccountSummary), LoginError> {
        // No account has a password over the signup cap; don't hash one.
        if password.chars().count() > 128 {
            return Err(LoginError::WrongCredentials);
        }
        #[allow(clippy::type_complexity)]
        let row = sqlx::query_as::<
            _,
            (
                Uuid,
                String,
                String,
                i32,
                i32,
                i32,
                f64,
                f64,
                Option<DateTime<Utc>>,
            ),
        >(
            "SELECT a.id, a.username, a.password_hash, p.matches_played, p.matches_won, p.rating, \
             p.rating_deviation, p.volatility, p.last_rated_at \
             FROM accounts a JOIN progress p ON p.account_id = a.id \
             WHERE lower(a.username) = lower($1)",
        )
        .bind(username)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| {
            self.metrics.postgres_failed();
            tracing::error!(error = %e, "login lookup failed");
            LoginError::Unavailable
        })?;
        let Some((id, name, hash, played, won, rating, deviation, volatility, last_rated_at)) = row
        else {
            verify_blocking(password, None).await; // same time as a wrong password
            return Err(LoginError::WrongCredentials);
        };
        if !verify_blocking(password, Some(hash)).await {
            return Err(LoginError::WrongCredentials);
        }
        Ok((
            Account {
                id,
                username: name.clone(),
            },
            AccountSummary {
                username: name,
                matches_played: played as u32,
                matches_won: won as u32,
                rating,
                provisional: provisional_now(
                    &Stored {
                        rating,
                        deviation,
                        volatility,
                        last_rated_at,
                    },
                    Utc::now(),
                ),
            },
        ))
    }

    async fn change_password(
        &self,
        id: Uuid,
        current: &str,
        new: &str,
    ) -> Result<(), PasswordChangeError> {
        let Some(old) = self
            .password_hash(id)
            .await
            .map_err(|_| PasswordChangeError::Unavailable)?
        else {
            return Err(PasswordChangeError::NoAccount);
        };
        if current.chars().count() > 128 || !verify_blocking(current, Some(old.clone())).await {
            return Err(PasswordChangeError::WrongPassword);
        }
        check_password(new).map_err(|_| PasswordChangeError::InvalidPassword)?;
        let hash = hash_blocking(new)
            .await
            .ok_or(PasswordChangeError::Unavailable)?;
        // Only over the hash just verified: a concurrent change wins (D9).
        let done = sqlx::query(
            "UPDATE accounts SET password_hash = $3 WHERE id = $1 AND password_hash = $2",
        )
        .bind(id)
        .bind(&old)
        .bind(&hash)
        .execute(&self.pool)
        .await
        .map_err(|e| {
            self.metrics.postgres_failed();
            tracing::error!(error = %e, "password update failed");
            PasswordChangeError::Unavailable
        })?;
        if done.rows_affected() == 0 {
            return Err(PasswordChangeError::WrongPassword);
        }
        Ok(())
    }

    async fn delete(&self, id: Uuid, password: &str) -> Result<(), DeleteError> {
        let Some(old) = self
            .password_hash(id)
            .await
            .map_err(|_| DeleteError::Unavailable)?
        else {
            return Err(DeleteError::NoAccount);
        };
        if password.chars().count() > 128 || !verify_blocking(password, Some(old.clone())).await {
            return Err(DeleteError::WrongPassword);
        }
        // Progress cascades; matches keep their names (ON DELETE SET NULL).
        let done = sqlx::query("DELETE FROM accounts WHERE id = $1 AND password_hash = $2")
            .bind(id)
            .bind(&old)
            .execute(&self.pool)
            .await
            .map_err(|e| {
                self.metrics.postgres_failed();
                tracing::error!(error = %e, "account delete failed");
                DeleteError::Unavailable
            })?;
        if done.rows_affected() == 0 {
            return Err(DeleteError::WrongPassword);
        }
        Ok(())
    }

    async fn standings(&self) -> Result<Vec<Standing>, ProfileUnavailable> {
        // Aging only widens the deviation, so the stored one at or under the
        // threshold is a superset of the established accounts (D7). A
        // deliberate full scan: cache the ranking if it ever matters.
        let rows: Vec<StandingRow> = sqlx::query_as(
            "SELECT a.id, a.username, p.rating, p.matches_played, p.matches_won, \
             p.rating_deviation, p.volatility, p.last_rated_at \
             FROM accounts a JOIN progress p ON p.account_id = a.id \
             WHERE p.rating_deviation <= $1",
        )
        .bind(crate::services::rating::PROVISIONAL_ABOVE)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| {
            self.metrics.postgres_failed();
            tracing::error!(error = %e, "leaderboard read failed");
            ProfileUnavailable
        })?;
        Ok(rows
            .into_iter()
            .map(|r| Standing {
                account_id: r.id,
                username: r.username,
                matches_played: r.matches_played.max(0) as u32,
                matches_won: r.matches_won.max(0) as u32,
                stored: Stored {
                    rating: r.rating,
                    deviation: r.rating_deviation,
                    volatility: r.volatility,
                    last_rated_at: r.last_rated_at,
                },
            })
            .collect())
    }

    async fn profile(&self, id: Uuid) -> Result<Option<AccountProfile>, ProfileUnavailable> {
        let row: Option<ProfileRow> = sqlx::query_as(
            "SELECT a.username, a.created_at, \
             COALESCE(p.matches_played, 0) AS matches_played, \
             COALESCE(p.matches_won, 0) AS matches_won, \
             COALESCE(p.matches_drawn, 0) AS matches_drawn, \
             COALESCE(p.rating, 1200) AS rating, \
             COALESCE(p.rating_deviation, 350) AS rating_deviation, \
             COALESCE(p.volatility, 0.06) AS volatility, \
             p.last_rated_at \
             FROM accounts a LEFT JOIN progress p ON p.account_id = a.id WHERE a.id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| {
            self.metrics.postgres_failed();
            tracing::error!(error = %e, "profile lookup failed");
            ProfileUnavailable
        })?;
        let count = |n: i32| u32::try_from(n).unwrap_or(0);
        let now = Utc::now();
        Ok(row.map(|r| AccountProfile {
            username: r.username,
            member_since: r.created_at,
            rating: r.rating,
            matches_played: count(r.matches_played),
            matches_won: count(r.matches_won),
            matches_drawn: count(r.matches_drawn),
            // Judged at read time: a long-absent account is provisional again (D6).
            provisional: provisional_now(
                &Stored {
                    rating: r.rating,
                    deviation: r.rating_deviation,
                    volatility: r.volatility,
                    last_rated_at: r.last_rated_at,
                },
                now,
            ),
        }))
    }
}

/// One row of the leaderboard read (plan leaderboard D7).
#[derive(sqlx::FromRow)]
struct StandingRow {
    id: Uuid,
    username: String,
    rating: i32,
    matches_played: i32,
    matches_won: i32,
    rating_deviation: f64,
    volatility: f64,
    last_rated_at: Option<DateTime<Utc>>,
}

/// One profile row as selected (`COALESCE`d progress).
#[derive(sqlx::FromRow)]
struct ProfileRow {
    username: String,
    created_at: DateTime<Utc>,
    matches_played: i32,
    matches_won: i32,
    matches_drawn: i32,
    rating: i32,
    rating_deviation: f64,
    volatility: f64,
    last_rated_at: Option<DateTime<Utc>>,
}

/// In-memory `AccountStore` for tests (D14): case-insensitive uniqueness
/// via a lowercased key, real argon2 hashes.
/// Each account keeps its hash and an `AccountProfile`; login summaries are
/// derived from that profile, so the two never disagree (player-hub D5).
#[cfg(test)]
pub struct MemoryAccountStore {
    accounts:
        std::sync::Mutex<std::collections::HashMap<String, (Account, String, AccountProfile)>>,
}

#[cfg(test)]
impl MemoryAccountStore {
    pub fn new() -> Self {
        Self {
            accounts: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }

    fn with_profile(&self, username: &str, change: impl FnOnce(&mut AccountProfile)) {
        let mut accounts = self.accounts.lock().expect("memory accounts poisoned");
        let (_, _, profile) = accounts
            .get_mut(&username.to_lowercase())
            .expect("no such memory account");
        change(profile);
    }

    /// Set an account's progress, as matches would have.
    pub fn set_progress(&self, username: &str, played: u32, won: u32, drawn: u32, rating: i32) {
        self.with_profile(username, |p| {
            p.matches_played = played;
            p.matches_won = won;
            p.matches_drawn = drawn;
            p.rating = rating;
        });
    }

    /// Set an account's **Rating deviation** (never rated since: no aging).
    pub fn set_deviation(&self, username: &str, deviation: f64) {
        self.with_profile(username, |p| {
            p.provisional = crate::services::rating::provisional(deviation)
        });
    }

    pub fn set_created_at(&self, username: &str, at: DateTime<Utc>) {
        self.with_profile(username, |p| p.member_since = at);
    }
}

#[cfg(test)]
#[async_trait]
impl AccountStore for MemoryAccountStore {
    async fn create(
        &self,
        username: &str,
        password: &str,
    ) -> Result<(Account, AccountSummary), CreateError> {
        check_username(username)?;
        check_password(password)?;
        let hash = hash_password(password).map_err(|_| CreateError::Unavailable)?;
        let key = username.to_lowercase();
        let mut accounts = self.accounts.lock().expect("memory accounts poisoned");
        if accounts.contains_key(&key) {
            return Err(CreateError::UsernameTaken);
        }
        let account = Account {
            id: Uuid::new_v4(),
            username: username.into(),
        };
        let summary = fresh_summary(username);
        let profile = AccountProfile {
            username: username.into(),
            member_since: Utc::now(),
            rating: summary.rating,
            matches_played: 0,
            matches_won: 0,
            matches_drawn: 0,
            provisional: summary.provisional,
        };
        accounts.insert(key, (account.clone(), hash, profile));
        Ok((account, summary))
    }

    async fn verify_login(
        &self,
        username: &str,
        password: &str,
    ) -> Result<(Account, AccountSummary), LoginError> {
        let accounts = self.accounts.lock().expect("memory accounts poisoned");
        let Some((account, hash, profile)) = accounts.get(&username.to_lowercase()) else {
            return Err(LoginError::WrongCredentials);
        };
        if !verify_password(password, hash) {
            return Err(LoginError::WrongCredentials);
        }
        Ok((account.clone(), profile.summary()))
    }

    async fn profile(&self, id: Uuid) -> Result<Option<AccountProfile>, ProfileUnavailable> {
        let accounts = self.accounts.lock().expect("memory accounts poisoned");
        Ok(accounts
            .values()
            .find(|(account, _, _)| account.id == id)
            .map(|(_, _, profile)| profile.clone()))
    }

    async fn change_password(
        &self,
        id: Uuid,
        current: &str,
        new: &str,
    ) -> Result<(), PasswordChangeError> {
        let mut accounts = self.accounts.lock().expect("memory accounts poisoned");
        let Some((_, hash, _)) = accounts.values_mut().find(|(a, _, _)| a.id == id) else {
            return Err(PasswordChangeError::NoAccount);
        };
        if !verify_password(current, hash) {
            return Err(PasswordChangeError::WrongPassword);
        }
        check_password(new).map_err(|_| PasswordChangeError::InvalidPassword)?;
        *hash = hash_password(new).map_err(|_| PasswordChangeError::Unavailable)?;
        Ok(())
    }

    async fn standings(&self) -> Result<Vec<Standing>, ProfileUnavailable> {
        let accounts = self.accounts.lock().expect("memory accounts poisoned");
        Ok(accounts
            .values()
            .map(|(account, _, p)| Standing {
                account_id: account.id,
                username: p.username.clone(),
                matches_played: p.matches_played,
                matches_won: p.matches_won,
                // Memory keeps only the provisional flag: a deviation either side of it (D9).
                stored: Stored {
                    rating: p.rating,
                    deviation: if p.provisional { 350.0 } else { 50.0 },
                    volatility: crate::services::rating::FRESH.volatility,
                    last_rated_at: None,
                },
            })
            .collect())
    }

    async fn delete(&self, id: Uuid, password: &str) -> Result<(), DeleteError> {
        let mut accounts = self.accounts.lock().expect("memory accounts poisoned");
        let Some((key, (_, hash, _))) = accounts.iter().find(|(_, (a, _, _))| a.id == id) else {
            return Err(DeleteError::NoAccount);
        };
        if !verify_password(password, hash) {
            return Err(DeleteError::WrongPassword);
        }
        let key = key.clone();
        accounts.remove(&key);
        Ok(())
    }
}

/// An `AccountStore` whose every call fails, as a broken PostgreSQL would.
#[cfg(test)]
pub struct FailingAccountStore;

#[cfg(test)]
#[async_trait]
impl AccountStore for FailingAccountStore {
    async fn create(&self, _: &str, _: &str) -> Result<(Account, AccountSummary), CreateError> {
        Err(CreateError::Unavailable)
    }

    async fn verify_login(
        &self,
        _: &str,
        _: &str,
    ) -> Result<(Account, AccountSummary), LoginError> {
        Err(LoginError::Unavailable)
    }

    async fn change_password(&self, _: Uuid, _: &str, _: &str) -> Result<(), PasswordChangeError> {
        Err(PasswordChangeError::Unavailable)
    }

    async fn standings(&self) -> Result<Vec<Standing>, ProfileUnavailable> {
        Err(ProfileUnavailable)
    }

    async fn delete(&self, _: Uuid, _: &str) -> Result<(), DeleteError> {
        Err(DeleteError::Unavailable)
    }

    async fn profile(&self, _: Uuid) -> Result<Option<AccountProfile>, ProfileUnavailable> {
        Err(ProfileUnavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Pg store against a real database (plan postgres-ci-tests A1–A4).
    mod pg {
        use super::*;
        use crate::{
            services::{leaderboard, progress::provisional_now},
            storage::test_db::TestDb,
        };

        const PW: &str = crate::storage::test_db::PASSWORD;
        const NEW: &str = "correct-horse-battery";

        /// Plan observability D4: a failed query in the account and history
        /// stores counts one PostgreSQL error each; a taken username does not.
        #[tokio::test]
        async fn pg_store_errors_are_counted() {
            let Some(db) = TestDb::fresh().await else {
                return;
            };
            let metrics = crate::metrics::Metrics::default();
            let accounts = PgAccountStore::new(db.pool.clone()).metered(metrics.clone());
            accounts.create("neo", "password1").await.unwrap();
            assert!(matches!(
                accounts.create("NEO", "password1").await,
                Err(CreateError::UsernameTaken)
            ));
            assert_eq!(metrics.postgres_errors(), 0);
            let history = crate::services::history::PgMatchHistoryStore::new(db.pool.clone())
                .metered(metrics.clone());
            db.pool.close().await;
            assert!(accounts.profile(Uuid::new_v4()).await.is_err());
            assert_eq!(metrics.postgres_errors(), 1);
            use crate::services::history::MatchHistoryStore;
            assert!(history.recent(Uuid::new_v4(), 5).await.is_err());
            assert_eq!(metrics.postgres_errors(), 2);
            db.close().await;
        }

        /// A1: signup, case-insensitive uniqueness, login.
        #[tokio::test]
        async fn pg_accounts_create_and_log_in() {
            let Some(db) = TestDb::fresh().await else {
                return;
            };
            let store = PgAccountStore::new(db.pool.clone());
            let (account, summary) = store.create("Neo", PW).await.unwrap();
            assert_eq!(account.username, "Neo");
            assert_eq!((summary.rating, summary.matches_played), (1200, 0));
            assert!(summary.provisional);
            assert_eq!(
                store.create("neo", PW).await.unwrap_err(),
                CreateError::UsernameTaken
            );
            let (logged_in, _) = store.verify_login("NEO", PW).await.unwrap();
            assert_eq!(logged_in, account);
            assert_eq!(
                store
                    .verify_login("Neo", "wrong-password")
                    .await
                    .unwrap_err(),
                LoginError::WrongCredentials
            );
            assert_eq!(
                store.verify_login("ghost", PW).await.unwrap_err(),
                LoginError::WrongCredentials
            );
            db.close().await;
        }

        /// A2: profile, password change and deletion.
        #[tokio::test]
        async fn pg_accounts_profile_change_password_and_delete() {
            let Some(db) = TestDb::fresh().await else {
                return;
            };
            let store = PgAccountStore::new(db.pool.clone());
            let id = store.create("Neo", PW).await.unwrap().0.id;
            let profile = store.profile(id).await.unwrap().unwrap();
            assert_eq!(profile.username, "Neo");
            assert_eq!(
                (
                    profile.rating,
                    profile.matches_played,
                    profile.matches_drawn
                ),
                (1200, 0, 0)
            );
            assert_eq!(
                store.change_password(id, "wrong-password", NEW).await,
                Err(PasswordChangeError::WrongPassword)
            );
            store.change_password(id, PW, NEW).await.unwrap();
            assert!(store.verify_login("Neo", PW).await.is_err());
            assert!(store.verify_login("Neo", NEW).await.is_ok());
            assert_eq!(store.delete(id, PW).await, Err(DeleteError::WrongPassword));
            store.delete(id, NEW).await.unwrap();
            assert_eq!(store.profile(id).await.unwrap(), None);
            let progress: i64 = sqlx::query_scalar("SELECT count(*) FROM progress")
                .fetch_one(&db.pool)
                .await
                .unwrap();
            assert_eq!(progress, 0);
            assert!(
                store.create("neo", PW).await.is_ok(),
                "the name is free again"
            );
            assert_eq!(
                store.delete(Uuid::new_v4(), PW).await,
                Err(DeleteError::NoAccount)
            );
            db.close().await;
        }

        /// A3 (account-settings): a deletion waits for a match being recorded.
        #[tokio::test]
        async fn pg_account_deletion_waits_for_a_recording_match() {
            let Some(db) = TestDb::fresh().await else {
                return;
            };
            let store = PgAccountStore::new(db.pool.clone());
            let id = store.create("neo", PW).await.unwrap().0.id;
            let mut recording = db.pool.begin().await.unwrap();
            sqlx::query("SELECT id FROM accounts WHERE id = $1 FOR KEY SHARE")
                .bind(id)
                .execute(&mut *recording)
                .await
                .unwrap();
            let deleter = PgAccountStore::new(db.pool.clone());
            let delete = tokio::spawn(async move { deleter.delete(id, PW).await });
            let waiting = async {
                loop {
                    let blocked: i64 = sqlx::query_scalar(
                        "SELECT count(*) FROM pg_stat_activity \
                         WHERE datname = current_database() AND wait_event_type = 'Lock'",
                    )
                    .fetch_one(&db.pool)
                    .await
                    .unwrap();
                    if blocked > 0 {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            };
            tokio::time::timeout(std::time::Duration::from_secs(30), waiting)
                .await
                .expect("the deletion waits on the lock");
            assert!(!delete.is_finished());
            recording.commit().await.unwrap();
            let deleted = tokio::time::timeout(std::time::Duration::from_secs(30), delete)
                .await
                .expect("the deletion goes ahead")
                .unwrap();
            assert_eq!(deleted, Ok(()));
            assert_eq!(store.profile(id).await.unwrap(), None);
            db.close().await;
        }

        /// A4 (leaderboard): only established accounts are ranked.
        #[tokio::test]
        async fn pg_standings_list_only_established_accounts() {
            let Some(db) = TestDb::fresh().await else {
                return;
            };
            let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
            let yesterday = now - chrono::Duration::days(1);
            let long_ago = now - chrono::Duration::days(730);
            let store = PgAccountStore::new(db.pool.clone());
            let mut ids = Vec::new();
            for (name, deviation, last) in [
                ("recent", 80.0, yesterday),
                ("absent", 80.0, long_ago),
                ("newcomer", 350.0, yesterday),
            ] {
                let id = store.create(name, PW).await.unwrap().0.id;
                sqlx::query(
                    "UPDATE progress SET rating = 1500, rating_deviation = $2, last_rated_at = $3, \
                     matches_played = 40, matches_won = 20 WHERE account_id = $1",
                )
                .bind(id)
                .bind(deviation)
                .bind(last)
                .execute(&db.pool)
                .await
                .unwrap();
                ids.push(id);
            }
            let mut standings = store.standings().await.unwrap();
            standings.sort_by(|a, b| a.username.cmp(&b.username));
            let names: Vec<&str> = standings.iter().map(|s| s.username.as_str()).collect();
            assert_eq!(names, ["absent", "recent"], "the SQL drops deviation 350");
            for s in &standings {
                assert_eq!((s.stored.rating, s.stored.deviation), (1500, 80.0));
                assert_eq!((s.matches_played, s.matches_won), (40, 20));
            }
            let absent = &standings[0].stored;
            let recent = &standings[1].stored;
            assert_eq!(absent.last_rated_at, Some(long_ago));
            assert!(provisional_now(absent, now), "two years away ages past 110");
            assert!(!provisional_now(recent, now));
            let ranked = leaderboard::rank(standings, now);
            assert_eq!(ranked.len(), 1);
            assert_eq!(
                (ranked[0].username.as_str(), ranked[0].account_id),
                ("recent", ids[0])
            );
            db.close().await;
        }
    }

    #[tokio::test]
    async fn a1_a_rating_is_provisional_while_its_deviation_is_high() {
        let store = MemoryAccountStore::new();
        let (account, summary) = store.create("neo", "correct horse").await.unwrap();
        assert!(summary.provisional, "a new account is provisional");
        for (deviation, provisional) in [(200.0, true), (80.0, false)] {
            store.set_deviation("neo", deviation);
            let (_, login) = store.verify_login("neo", "correct horse").await.unwrap();
            let profile = store.profile(account.id).await.unwrap().unwrap();
            assert_eq!(login.provisional, provisional, "{deviation}");
            assert_eq!(profile.provisional, provisional, "login and /api/me agree");
        }
    }

    /// V1: username rules — 3–20 chars `[A-Za-z0-9_-]`.
    #[test]
    fn username_validation() {
        assert_eq!(check_username("ab"), Err(CreateError::InvalidUsername));
        assert_eq!(
            check_username(&"a".repeat(21)),
            Err(CreateError::InvalidUsername)
        );
        assert_eq!(
            check_username("bad name"),
            Err(CreateError::InvalidUsername)
        );
        assert_eq!(check_username("josé"), Err(CreateError::InvalidUsername));
        assert_eq!(check_username("ok_Name-1"), Ok(()));
        assert_eq!(check_username("abc"), Ok(()));
        assert_eq!(check_username(&"x".repeat(20)), Ok(()));
    }

    /// V1: password rules — minimum 8 characters.
    #[test]
    fn password_validation() {
        assert_eq!(check_password("1234567"), Err(CreateError::InvalidPassword));
        assert_eq!(check_password("12345678"), Ok(()));
        // Capped so an unauthenticated request can't make argon2 hash megabytes (review S2).
        assert_eq!(check_password(&"x".repeat(128)), Ok(()));
        assert_eq!(
            check_password(&"x".repeat(129)),
            Err(CreateError::InvalidPassword)
        );
    }

    #[tokio::test]
    async fn the_memory_store_keeps_profile_and_login_summary_in_step() {
        let store = MemoryAccountStore::new();
        let (account, _) = store.create("Neo", "hunter2hunter2").await.unwrap();
        let fresh = store.profile(account.id).await.unwrap().unwrap();
        assert_eq!(
            (fresh.username.as_str(), fresh.matches_played, fresh.rating),
            ("Neo", 0, 1200)
        );
        store.set_progress("neo", 19, 12, 2, 1250);
        let (_, summary) = store.verify_login("neo", "hunter2hunter2").await.unwrap();
        assert_eq!(
            (summary.matches_played, summary.matches_won, summary.rating),
            (19, 12, 1250)
        );
        let profile = store.profile(account.id).await.unwrap().unwrap();
        assert_eq!(
            (
                profile.matches_played,
                profile.matches_won,
                profile.matches_drawn
            ),
            (19, 12, 2)
        );
        assert_eq!(store.profile(Uuid::from_u128(7)).await, Ok(None));
    }

    /// H1: argon2 hashes verify, reject wrong passwords, and salt randomly.
    #[test]
    fn argon2_hashes() {
        let hash = hash_password("correct horse").unwrap();
        assert!(verify_password("correct horse", &hash));
        assert!(!verify_password("wrong", &hash));
        assert_ne!(hash_password("correct horse").unwrap(), hash);
    }

    /// A memory store with neo (password `hunter2hunter2`) and its id.
    async fn with_neo() -> (MemoryAccountStore, Uuid) {
        let store = MemoryAccountStore::new();
        let (account, _) = store.create("Neo", "hunter2hunter2").await.unwrap();
        (store, account.id)
    }

    /// A1 (plan account-settings): the new password logs in, the old one no longer.
    #[tokio::test]
    async fn changing_the_password() {
        let (store, id) = with_neo().await;
        store
            .change_password(id, "hunter2hunter2", "newpass12")
            .await
            .unwrap();
        assert_eq!(
            store.verify_login("neo", "hunter2hunter2").await.err(),
            Some(LoginError::WrongCredentials)
        );
        assert!(store.verify_login("neo", "newpass12").await.is_ok());
        // The same password again is allowed (D3).
        store
            .change_password(id, "newpass12", "newpass12")
            .await
            .unwrap();
    }

    /// A2: wrong current first, then the new password's rule, unknown account.
    #[tokio::test]
    async fn a_password_change_is_refused() {
        let (store, id) = with_neo().await;
        let change =
            |current: &'static str, new: &'static str| store.change_password(id, current, new);
        assert_eq!(
            change("wrong-pass", "newpass12").await,
            Err(PasswordChangeError::WrongPassword)
        );
        assert_eq!(
            change("hunter2hunter2", "short").await,
            Err(PasswordChangeError::InvalidPassword)
        );
        assert_eq!(
            change("wrong-pass", "short").await,
            Err(PasswordChangeError::WrongPassword)
        );
        assert!(
            store.verify_login("neo", "hunter2hunter2").await.is_ok(),
            "unchanged"
        );
        assert_eq!(
            store
                .change_password(Uuid::from_u128(9), "hunter2hunter2", "newpass12")
                .await,
            Err(PasswordChangeError::NoAccount)
        );
    }

    /// A3: a deleted account is gone and its name is free; a wrong password keeps it.
    #[tokio::test]
    async fn deleting_an_account() {
        let (store, id) = with_neo().await;
        assert_eq!(
            store.delete(id, "wrong-pass").await,
            Err(DeleteError::WrongPassword)
        );
        assert!(store.profile(id).await.unwrap().is_some());
        assert_eq!(
            store.delete(Uuid::from_u128(9), "hunter2hunter2").await,
            Err(DeleteError::NoAccount)
        );
        store.delete(id, "hunter2hunter2").await.unwrap();
        assert_eq!(store.profile(id).await.unwrap(), None);
        assert!(store.verify_login("neo", "hunter2hunter2").await.is_err());
        assert!(store.create("NEO", "otherpass1").await.is_ok());
    }
}
