//! Session tokens (plan accounts D8, ADR-0009): opaque 256-bit tokens
//! stored in Redis, 30-day sliding TTL. Deliberately `session_tokens`, not
//! `sessions`: a **Session** is one WebSocket connection (GLOSSARY).

use std::time::Duration;

use async_trait::async_trait;
use redis::AsyncCommands;
use serde::{Deserialize, Serialize};
use shared::protocol::AccountSummary;
use uuid::Uuid;

/// How long a session token lives without being used (D8): 30 days,
/// refreshed on every successful check.
pub const SESSION_TTL: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// What a session token names (D8): the account plus the summary cached at
/// login, so the WS join never reads PostgreSQL (D10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPayload {
    pub account_id: Uuid,
    pub username: String,
    pub summary: AccountSummary,
}

/// 256-bit random token, hex-encoded to 64 characters (D9).
pub fn new_token() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let mut out = String::with_capacity(64);
    for byte in bytes {
        out.push(char::from_digit((byte >> 4) as u32, 16).unwrap());
        out.push(char::from_digit((byte & 0xf) as u32, 16).unwrap());
    }
    out
}

fn key(token: &str) -> String {
    format!("session:{token}")
}

/// The session store could not save a token (Redis error, D1: a 500).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionUnavailable;

/// Token persistence behind a seam (D14): the Redis impl talks to Redis,
/// the in-memory impl keeps endpoint/WS behaviour testable without it.
#[async_trait]
pub trait SessionStore: Send + Sync {
    /// Store the payload under a fresh token and return it; never hands out
    /// a token it failed to store.
    async fn create(&self, payload: &SessionPayload) -> Result<String, SessionUnavailable>;
    /// The session the token names, if it exists; refreshes the TTL (sliding).
    async fn account_for_token(&self, token: &str) -> Option<SessionPayload>;
    /// Invalidate a token (logout); a missing token is a no-op.
    async fn delete(&self, token: &str);
}

pub struct RedisSessionStore {
    conn: redis::aio::MultiplexedConnection,
}

impl RedisSessionStore {
    pub fn new(conn: redis::aio::MultiplexedConnection) -> Self {
        Self { conn }
    }
}

#[async_trait]
impl SessionStore for RedisSessionStore {
    async fn create(&self, payload: &SessionPayload) -> Result<String, SessionUnavailable> {
        let token = new_token();
        let json = serde_json::to_string(payload).map_err(|e| {
            tracing::error!(error = %e, "failed to encode session payload");
            SessionUnavailable
        })?;
        let mut conn = self.conn.clone();
        let result: redis::RedisResult<()> =
            conn.set_ex(key(&token), json, SESSION_TTL.as_secs()).await;
        result.map_err(|e| {
            tracing::error!(error = %e, "failed to store session token");
            SessionUnavailable
        })?;
        Ok(token)
    }

    async fn account_for_token(&self, token: &str) -> Option<SessionPayload> {
        let mut conn = self.conn.clone();
        let value: Option<String> = conn.get(key(token)).await.ok()?;
        let payload = serde_json::from_str(&value?).ok()?;
        // Sliding TTL: using the token renews it (D8). A failed refresh is
        // not fatal — the session just may expire sooner.
        let _: redis::RedisResult<()> = conn.expire(key(token), SESSION_TTL.as_secs() as i64).await;
        Some(payload)
    }

    async fn delete(&self, token: &str) {
        let mut conn = self.conn.clone();
        let _: redis::RedisResult<()> = conn.del(key(token)).await;
    }
}

/// In-memory `SessionStore` for tests (D14).
#[cfg(test)]
pub struct MemorySessionStore {
    sessions: std::sync::Mutex<std::collections::HashMap<String, SessionPayload>>,
}

#[cfg(test)]
impl MemorySessionStore {
    pub fn new() -> Self {
        Self {
            sessions: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }
}

#[cfg(test)]
#[async_trait]
impl SessionStore for MemorySessionStore {
    async fn create(&self, payload: &SessionPayload) -> Result<String, SessionUnavailable> {
        let token = new_token();
        self.sessions
            .lock()
            .expect("memory sessions poisoned")
            .insert(token.clone(), payload.clone());
        Ok(token)
    }

    async fn account_for_token(&self, token: &str) -> Option<SessionPayload> {
        self.sessions
            .lock()
            .expect("memory sessions poisoned")
            .get(token)
            .cloned()
    }

    async fn delete(&self, token: &str) {
        self.sessions
            .lock()
            .expect("memory sessions poisoned")
            .remove(token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// S1: tokens are 256-bit (64 lowercase hex chars) and unique.
    #[test]
    fn token_format() {
        let a = new_token();
        let b = new_token();
        assert_eq!(a.len(), 64);
        assert!(a
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
        assert_ne!(a, b);
    }

    /// S2: the store contract via the in-memory impl.
    #[tokio::test]
    async fn memory_store_contract() {
        let store = MemorySessionStore::new();
        let payload = SessionPayload {
            account_id: uuid::Uuid::new_v4(),
            username: "neo".into(),
            summary: shared::protocol::AccountSummary {
                username: "neo".into(),
                matches_played: 2,
                matches_won: 1,
                rating: 1208,
                provisional: false,
            },
        };
        assert_eq!(store.account_for_token("unknown").await, None);
        let token = store.create(&payload).await.unwrap();
        assert_eq!(store.account_for_token(&token).await, Some(payload.clone()));
        store.delete(&token).await;
        assert_eq!(store.account_for_token(&token).await, None);
    }
}
