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

/// The set of an account's tokens (plan account-settings D4).
fn set_key(account: Uuid) -> String {
    format!("account_sessions:{account}")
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
    /// **Log out everywhere** (plan account-settings D5): every token of the account.
    async fn delete_all(&self, account: Uuid) -> Result<(), SessionUnavailable>;
    /// Every token of the account but `keep` (a password change, D3).
    async fn delete_others(&self, account: Uuid, keep: &str) -> Result<(), SessionUnavailable>;
}

pub struct RedisSessionStore {
    conn: redis::aio::MultiplexedConnection,
    /// Counts every Redis error (plan observability D4).
    metrics: crate::metrics::Metrics,
}

impl RedisSessionStore {
    pub fn new(conn: redis::aio::MultiplexedConnection) -> Self {
        Self {
            conn,
            metrics: Default::default(),
        }
    }

    /// Count Redis errors in `metrics`.
    pub fn metered(mut self, metrics: crate::metrics::Metrics) -> Self {
        self.metrics = metrics;
        self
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
        let set = set_key(payload.account_id);
        // The token and its index entry together or not at all (D4): a token
        // missing from its set would survive log-out-everywhere.
        let result: redis::RedisResult<()> = self.metrics.redis(
            redis::pipe()
                .atomic()
                .set_ex(key(&token), json, SESSION_TTL.as_secs())
                .ignore()
                .sadd(&set, &token)
                .ignore()
                .expire(&set, SESSION_TTL.as_secs() as i64)
                .ignore()
                .query_async(&mut conn)
                .await,
        );
        result.map_err(|e| {
            tracing::error!(error = %e, "failed to store session token");
            SessionUnavailable
        })?;
        // Keep the set to live tokens; a failure only leaves stale members.
        let _ = self.live_members(payload.account_id).await;
        Ok(token)
    }

    async fn account_for_token(&self, token: &str) -> Option<SessionPayload> {
        let mut conn = self.conn.clone();
        let value: Option<String> = self.metrics.redis(conn.get(key(token)).await).ok()?;
        let payload: SessionPayload = serde_json::from_str(&value?).ok()?;
        // Sliding TTL: using the token renews it (D8). A failed refresh is
        // not fatal — the session just may expire sooner.
        // The set lives as long as its newest use, so a used token never outlives it (D4).
        let ttl = SESSION_TTL.as_secs() as i64;
        let _: redis::RedisResult<()> = self.metrics.redis(
            redis::pipe()
                .expire(key(token), ttl)
                .ignore()
                .expire(set_key(payload.account_id), ttl)
                .ignore()
                .query_async(&mut conn)
                .await,
        );
        Some(payload)
    }

    async fn delete(&self, token: &str) {
        let mut conn = self.conn.clone();
        // GET → SREM → DEL (D4); a missing payload means nothing to unindex.
        let value: Option<String> = self
            .metrics
            .redis(conn.get(key(token)).await)
            .ok()
            .flatten();
        if let Some(payload) = value.and_then(|v| serde_json::from_str::<SessionPayload>(&v).ok()) {
            let _: redis::RedisResult<()> = self
                .metrics
                .redis(conn.srem(set_key(payload.account_id), token).await);
        }
        let _: redis::RedisResult<()> = self.metrics.redis(conn.del(key(token)).await);
    }

    async fn delete_all(&self, account: Uuid) -> Result<(), SessionUnavailable> {
        let members = self.live_members(account).await?;
        let mut conn = self.conn.clone();
        let mut pipe = redis::pipe();
        for token in &members {
            pipe.del(key(token)).ignore();
        }
        // The set key last (D4).
        pipe.del(set_key(account)).ignore();
        let result: redis::RedisResult<()> = self.metrics.redis(pipe.query_async(&mut conn).await);
        result.map_err(|e| {
            tracing::error!(error = %e, "failed to revoke session tokens");
            SessionUnavailable
        })
    }

    async fn delete_others(&self, account: Uuid, keep: &str) -> Result<(), SessionUnavailable> {
        let members = self.live_members(account).await?;
        let others: Vec<&String> = members.iter().filter(|t| *t != keep).collect();
        if others.is_empty() {
            return Ok(());
        }
        let mut conn = self.conn.clone();
        let mut pipe = redis::pipe();
        for token in &others {
            pipe.del(key(token)).ignore();
            pipe.srem(set_key(account), *token).ignore();
        }
        let result: redis::RedisResult<()> = self.metrics.redis(pipe.query_async(&mut conn).await);
        result.map_err(|e| {
            tracing::error!(error = %e, "failed to revoke session tokens");
            SessionUnavailable
        })
    }
}

impl RedisSessionStore {
    /// Index every existing `session:*` token under its account (plan
    /// account-settings D4): tokens from before the index existed. Idempotent;
    /// returns how many were indexed. Run once at startup, before serving.
    pub async fn index_existing(&self) -> Result<usize, SessionUnavailable> {
        let mut conn = self.conn.clone();
        let fail = |e: redis::RedisError| {
            tracing::error!(error = %e, "failed to index existing session tokens");
            SessionUnavailable
        };
        let mut cursor: u64 = 0;
        let mut indexed = 0;
        loop {
            let scanned: redis::RedisResult<(u64, Vec<String>)> = redis::cmd("SCAN")
                .arg(cursor)
                .arg("MATCH")
                .arg("session:*")
                .arg("COUNT")
                .arg(100)
                .query_async(&mut conn)
                .await;
            let (next, keys) = self.metrics.redis(scanned).map_err(fail)?;
            for k in keys {
                let Some(token) = k.strip_prefix("session:") else {
                    continue;
                };
                let value: Option<String> = self.metrics.redis(conn.get(&k).await).map_err(fail)?;
                let Some(payload) =
                    value.and_then(|v| serde_json::from_str::<SessionPayload>(&v).ok())
                else {
                    continue;
                };
                let set = set_key(payload.account_id);
                let result: redis::RedisResult<()> = redis::pipe()
                    .sadd(&set, token)
                    .ignore()
                    .expire(&set, SESSION_TTL.as_secs() as i64)
                    .ignore()
                    .query_async(&mut conn)
                    .await;
                self.metrics.redis(result).map_err(fail)?;
                indexed += 1;
            }
            if next == 0 {
                return Ok(indexed);
            }
            cursor = next;
        }
    }

    /// The account's tokens whose `session:` key still exists; the gone ones
    /// are removed from the set (D4).
    async fn live_members(&self, account: Uuid) -> Result<Vec<String>, SessionUnavailable> {
        let mut conn = self.conn.clone();
        let fail = |e: redis::RedisError| {
            tracing::error!(error = %e, "failed to read an account's session tokens");
            SessionUnavailable
        };
        let members: Vec<String> = self
            .metrics
            .redis(conn.smembers(set_key(account)).await)
            .map_err(fail)?;
        if members.is_empty() {
            return Ok(members);
        }
        let mut pipe = redis::pipe();
        for token in &members {
            pipe.exists(key(token));
        }
        let alive: Vec<bool> = self
            .metrics
            .redis(pipe.query_async(&mut conn).await)
            .map_err(fail)?;
        let (live, gone): (Vec<_>, Vec<_>) = members.into_iter().zip(alive).partition(|(_, a)| *a);
        if !gone.is_empty() {
            let gone: Vec<String> = gone.into_iter().map(|(t, _)| t).collect();
            let _: redis::RedisResult<()> =
                self.metrics.redis(conn.srem(set_key(account), gone).await);
        }
        Ok(live.into_iter().map(|(t, _)| t).collect())
    }
}

/// In-memory `SessionStore` for tests (D14).
#[cfg(test)]
pub struct MemorySessionStore {
    sessions: std::sync::Mutex<std::collections::HashMap<String, SessionPayload>>,
    /// Makes `delete_all` / `delete_others` fail (plan account-settings E5).
    pub fail_revocation: std::sync::atomic::AtomicBool,
}

#[cfg(test)]
impl MemorySessionStore {
    pub fn new() -> Self {
        Self {
            sessions: std::sync::Mutex::new(std::collections::HashMap::new()),
            fail_revocation: std::sync::atomic::AtomicBool::new(false),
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

    async fn delete_all(&self, account: Uuid) -> Result<(), SessionUnavailable> {
        self.revoke(account, None)
    }

    async fn delete_others(&self, account: Uuid, keep: &str) -> Result<(), SessionUnavailable> {
        self.revoke(account, Some(keep))
    }
}

#[cfg(test)]
impl MemorySessionStore {
    /// The account's tokens but `keep` removed (the payload's account is the index).
    fn revoke(&self, account: Uuid, keep: Option<&str>) -> Result<(), SessionUnavailable> {
        if self
            .fail_revocation
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(SessionUnavailable);
        }
        self.sessions
            .lock()
            .expect("memory sessions poisoned")
            .retain(|token, p| p.account_id != account || Some(token.as_str()) == keep);
        Ok(())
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

    fn payload_for(account: uuid::Uuid) -> SessionPayload {
        SessionPayload {
            account_id: account,
            username: "neo".into(),
            summary: shared::protocol::AccountSummary {
                username: "neo".into(),
                matches_played: 0,
                matches_won: 0,
                rating: 1200,
                provisional: true,
            },
        }
    }

    /// Two tokens for A, one for B (plan account-settings S1–S4).
    async fn three_tokens() -> (MemorySessionStore, uuid::Uuid, [String; 3]) {
        let store = MemorySessionStore::new();
        let (a, b) = (uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2));
        let a1 = store.create(&payload_for(a)).await.unwrap();
        let a2 = store.create(&payload_for(a)).await.unwrap();
        let b1 = store.create(&payload_for(b)).await.unwrap();
        (store, a, [a1, a2, b1])
    }

    /// S1: logging out everywhere revokes only that account's tokens.
    #[tokio::test]
    async fn delete_all_revokes_one_accounts_tokens() {
        let (store, a, [a1, a2, b1]) = three_tokens().await;
        store.delete_all(a).await.unwrap();
        assert_eq!(store.account_for_token(&a1).await, None);
        assert_eq!(store.account_for_token(&a2).await, None);
        assert!(store.account_for_token(&b1).await.is_some());
    }

    /// S2: every other token goes; the kept one stays valid and is still revocable.
    #[tokio::test]
    async fn delete_others_keeps_the_callers_token() {
        let (store, a, [a1, a2, b1]) = three_tokens().await;
        store.delete_others(a, &a1).await.unwrap();
        assert!(store.account_for_token(&a1).await.is_some());
        assert_eq!(store.account_for_token(&a2).await, None);
        assert!(store.account_for_token(&b1).await.is_some());
        store.delete_all(a).await.unwrap();
        assert_eq!(store.account_for_token(&a1).await, None);
    }

    /// S3, S4: a logged-out token is already gone; an account with none is fine.
    #[tokio::test]
    async fn delete_all_after_a_logout_and_with_no_tokens() {
        let (store, a, [a1, a2, _]) = three_tokens().await;
        store.delete(&a1).await;
        store.delete_all(a).await.unwrap();
        assert_eq!(store.account_for_token(&a2).await, None);
        store.delete_all(uuid::Uuid::from_u128(9)).await.unwrap();
    }

    /// `RedisSessionStore` against a real Redis (plan redis-ci-tests S1–S6).
    mod redis_store {
        use super::*;
        use redis::aio::MultiplexedConnection;

        const DAY: i64 = 24 * 60 * 60;

        async fn ttl(conn: &mut MultiplexedConnection, key: &str) -> i64 {
            conn.ttl(key).await.unwrap()
        }

        async fn in_set(conn: &mut MultiplexedConnection, account: Uuid, token: &str) -> bool {
            conn.sismember(set_key(account), token).await.unwrap()
        }

        fn near_thirty_days(seconds: i64) -> bool {
            (30 * DAY - 5..=30 * DAY).contains(&seconds)
        }

        /// `n` tokens for `account`.
        async fn create_n(store: &RedisSessionStore, account: Uuid, n: usize) -> Vec<String> {
            let mut tokens = Vec::new();
            for _ in 0..n {
                tokens.push(store.create(&payload_for(account)).await.unwrap());
            }
            tokens
        }

        async fn store(db: i64) -> Option<(RedisSessionStore, MultiplexedConnection)> {
            let conn = crate::storage::test_db::redis(db).await?;
            Some((RedisSessionStore::new(conn.clone()), conn))
        }

        // S1
        #[tokio::test]
        async fn redis_session_create_stores_the_payload_and_its_index() {
            let Some((store, mut conn)) = store(0).await else {
                return;
            };
            let account = Uuid::new_v4();
            let token = store.create(&payload_for(account)).await.unwrap();
            assert_eq!(
                store.account_for_token(&token).await,
                Some(payload_for(account))
            );
            assert!(near_thirty_days(ttl(&mut conn, &key(&token)).await));
            assert!(in_set(&mut conn, account, &token).await);
            assert!(near_thirty_days(ttl(&mut conn, &set_key(account)).await));
            store.delete_all(account).await.unwrap();
        }

        // S2
        #[tokio::test]
        async fn redis_session_use_slides_both_ttls() {
            let Some((store, mut conn)) = store(0).await else {
                return;
            };
            let account = Uuid::new_v4();
            let token = store.create(&payload_for(account)).await.unwrap();
            let _: () = conn.expire(key(&token), 60).await.unwrap();
            let _: () = conn.expire(set_key(account), 60).await.unwrap();
            assert!(store.account_for_token(&token).await.is_some());
            assert!(near_thirty_days(ttl(&mut conn, &key(&token)).await));
            assert!(near_thirty_days(ttl(&mut conn, &set_key(account)).await));
            assert_eq!(store.account_for_token(&new_token()).await, None);
            store.delete_all(account).await.unwrap();
        }

        // S3
        #[tokio::test]
        async fn redis_session_delete_removes_token_and_index_entry() {
            let Some((store, mut conn)) = store(0).await else {
                return;
            };
            let account = Uuid::new_v4();
            let token = store.create(&payload_for(account)).await.unwrap();
            store.delete(&token).await;
            assert_eq!(store.account_for_token(&token).await, None);
            assert!(!in_set(&mut conn, account, &token).await);
            store.delete(&new_token()).await;
            store.delete_all(account).await.unwrap();
        }

        // S4
        #[tokio::test]
        async fn redis_session_delete_all_revokes_every_token() {
            let Some((store, mut conn)) = store(0).await else {
                return;
            };
            let (account, other) = (Uuid::new_v4(), Uuid::new_v4());
            let tokens = create_n(&store, account, 3).await;
            let kept = store.create(&payload_for(other)).await.unwrap();
            store.delete_all(account).await.unwrap();
            for t in &tokens {
                assert_eq!(store.account_for_token(t).await, None);
            }
            let left: Vec<String> = conn.smembers(set_key(account)).await.unwrap();
            assert!(left.is_empty(), "{left:?}");
            assert!(store.account_for_token(&kept).await.is_some());
            store.delete_all(other).await.unwrap();
        }

        // S5
        #[tokio::test]
        async fn redis_session_delete_others_keeps_one() {
            let Some((store, mut conn)) = store(0).await else {
                return;
            };
            let account = Uuid::new_v4();
            let tokens = create_n(&store, account, 3).await;
            let keep = tokens[1].clone();
            store.delete_others(account, &keep).await.unwrap();
            for t in &tokens {
                assert_eq!(
                    store.account_for_token(t).await.is_some(),
                    *t == keep,
                    "{t}"
                );
            }
            let left: Vec<String> = conn.smembers(set_key(account)).await.unwrap();
            assert_eq!(left, vec![keep]);
            store.delete_all(account).await.unwrap();
        }

        // G9 (plan observability): a Redis error inside the store is counted.
        #[tokio::test]
        async fn redis_session_errors_are_counted() {
            let Some(conn) = crate::storage::test_db::redis(0).await else {
                return;
            };
            let metrics = crate::metrics::Metrics::default();
            let store = RedisSessionStore::new(conn.clone()).metered(metrics.clone());
            let account = Uuid::new_v4();
            let mut c = conn;
            // A plain string where the account's token set belongs: SMEMBERS
            // answers WRONGTYPE.
            let _: () = c.set(set_key(account), "not a set").await.unwrap();
            assert!(store.delete_all(account).await.is_err());
            assert_eq!(metrics.redis_errors(), 1);
            let _: () = c.del(set_key(account)).await.unwrap();
        }

        // S6
        #[tokio::test]
        async fn redis_session_index_existing_indexes_old_tokens() {
            // Alone on database 15: it scans every `session:` key there.
            let Some((store, mut conn)) = store(15).await else {
                return;
            };
            let _: () = redis::cmd("FLUSHDB").query_async(&mut conn).await.unwrap();
            let (x, y) = (Uuid::new_v4(), Uuid::new_v4());
            let old = [new_token(), new_token()];
            let json = serde_json::to_string(&payload_for(x)).unwrap();
            for t in &old {
                let _: () = conn.set_ex(key(t), &json, 3600).await.unwrap();
            }
            let created = store.create(&payload_for(y)).await.unwrap();
            let _: () = conn.set(key("junk"), "nope").await.unwrap();
            assert_eq!(store.index_existing().await, Ok(3));
            for t in &old {
                assert!(in_set(&mut conn, x, t).await, "{t}");
            }
            assert!(in_set(&mut conn, y, &created).await);
            store.delete_all(x).await.unwrap();
            for t in &old {
                assert_eq!(store.account_for_token(t).await, None);
            }
            let _: () = redis::cmd("FLUSHDB").query_async(&mut conn).await.unwrap();
        }
    }
}
