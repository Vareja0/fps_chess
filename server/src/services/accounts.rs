//! Accounts: signup and login (plan accounts, ADR-0009). Usernames are
//! unique case-insensitively; passwords are argon2id PHC strings.

use argon2::password_hash::phc::{PasswordHash, SaltString};
use argon2::{Argon2, PasswordHasher, PasswordVerifier};
use async_trait::async_trait;
use shared::protocol::AccountSummary;
use uuid::Uuid;

/// A registered player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: Uuid,
    pub username: String,
}

/// Why `AccountStore::create` refused: maps to 400 (invalid) and 409
/// (taken); `Unavailable` is any store failure (500) (D1/D14).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateError {
    InvalidUsername,
    InvalidPassword,
    UsernameTaken,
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
}

/// Default stats for a fresh account (`progress` defaults, 0001).
fn fresh_summary(username: &str) -> AccountSummary {
    AccountSummary {
        username: username.into(),
        matches_played: 0,
        matches_won: 0,
        rating: 1200,
    }
}

pub struct PgAccountStore {
    pool: sqlx::PgPool,
}

impl PgAccountStore {
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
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
        let row = sqlx::query_as::<_, (Uuid, String, String, i32, i32, i32)>(
            "SELECT a.id, a.username, a.password_hash, p.matches_played, p.matches_won, p.rating \
             FROM accounts a JOIN progress p ON p.account_id = a.id \
             WHERE lower(a.username) = lower($1)",
        )
        .bind(username)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "login lookup failed");
            LoginError::Unavailable
        })?;
        let Some((id, name, hash, played, won, rating)) = row else {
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
            },
        ))
    }
}

/// In-memory `AccountStore` for tests (D14): case-insensitive uniqueness
/// via a lowercased key, real argon2 hashes.
#[cfg(test)]
pub struct MemoryAccountStore {
    accounts:
        std::sync::Mutex<std::collections::HashMap<String, (Account, String, AccountSummary)>>,
}

#[cfg(test)]
impl MemoryAccountStore {
    pub fn new() -> Self {
        Self {
            accounts: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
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
        accounts.insert(key, (account.clone(), hash, summary.clone()));
        Ok((account, summary))
    }

    async fn verify_login(
        &self,
        username: &str,
        password: &str,
    ) -> Result<(Account, AccountSummary), LoginError> {
        let accounts = self.accounts.lock().expect("memory accounts poisoned");
        let Some((account, hash, summary)) = accounts.get(&username.to_lowercase()) else {
            return Err(LoginError::WrongCredentials);
        };
        if !verify_password(password, hash) {
            return Err(LoginError::WrongCredentials);
        }
        Ok((account.clone(), summary.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// H1: argon2 hashes verify, reject wrong passwords, and salt randomly.
    #[test]
    fn argon2_hashes() {
        let hash = hash_password("correct horse").unwrap();
        assert!(verify_password("correct horse", &hash));
        assert!(!verify_password("wrong", &hash));
        assert_ne!(hash_password("correct horse").unwrap(), hash);
    }
}
