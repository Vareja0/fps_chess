//! **Attempt limit**s on login and signup (plan auth-throttle, ADR-0013):
//! fixed-window counters in Redis. "Throttle" is the code name (D16).

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;

/// At most `max` attempts per `window` (D1, D2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    pub max: u32,
    pub window: Duration,
}

/// Logins per lowercased username per 15 min (D2).
pub const LOGIN_USER: Limit = Limit {
    max: 10,
    window: Duration::from_secs(15 * 60),
};

/// The attempt store could not be reached (D8: the counter is skipped).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreUnavailable;

/// Counter persistence behind a seam (D13).
#[async_trait]
pub trait AttemptStore: Send + Sync {
    /// Count one attempt on `key`, opening a `window`-long window if none is
    /// open; the count after it and the window's remaining time (D14).
    async fn hit(&self, key: &str, window: Duration) -> Result<(u32, Duration), StoreUnavailable>;
    /// Forget `key`'s count (a successful login, D5).
    async fn clear(&self, key: &str) -> Result<(), StoreUnavailable>;
}

/// Counts in Redis (D14): each call is one Lua script, so no key is ever left
/// without a TTL.
pub struct RedisAttemptStore {
    conn: redis::aio::MultiplexedConnection,
}

impl RedisAttemptStore {
    pub fn new(conn: redis::aio::MultiplexedConnection) -> Self {
        Self { conn }
    }
}

/// `INCR`; a key without a TTL gets the window; the count and the TTL left.
const HIT: &str = r"
local n = redis.call('INCR', KEYS[1])
if redis.call('PTTL', KEYS[1]) < 0 then
  redis.call('PEXPIRE', KEYS[1], ARGV[1])
end
return {n, redis.call('PTTL', KEYS[1])}
";

#[async_trait]
impl AttemptStore for RedisAttemptStore {
    async fn hit(&self, key: &str, window: Duration) -> Result<(u32, Duration), StoreUnavailable> {
        let mut conn = self.conn.clone();
        let (count, ttl_ms): (u32, i64) = redis::Script::new(HIT)
            .key(key)
            .arg(window.as_millis() as u64)
            .invoke_async(&mut conn)
            .await
            .map_err(|e| {
                tracing::warn!(error = %e, "attempt counter failed");
                StoreUnavailable
            })?;
        // A TTL ≤ 0 should not happen; it counts as the full window (D14).
        let left = if ttl_ms > 0 {
            Duration::from_millis(ttl_ms as u64)
        } else {
            window
        };
        Ok((count, left))
    }

    async fn clear(&self, key: &str) -> Result<(), StoreUnavailable> {
        let mut conn = self.conn.clone();
        redis::AsyncCommands::del::<_, ()>(&mut conn, key)
            .await
            .map_err(|_| StoreUnavailable)
    }
}

/// The counter of a login's username (D6, D10): lowercased, cut to 32 `char`s.
pub fn login_user_key(username: &str) -> String {
    let name: String = username.to_lowercase().chars().take(32).collect();
    format!("throttle:login_user:{name}")
}

/// Counts attempts and refuses those over a limit.
pub struct Throttle {
    store: Arc<dyn AttemptStore>,
}

impl Throttle {
    pub fn new(store: Arc<dyn AttemptStore>) -> Self {
        Self { store }
    }

    /// Count the attempt on every counter (D7); `Err(retry_after)` if any is
    /// now over its limit. A counter whose store fails is skipped (D8).
    pub async fn attempt(&self, counters: &[(String, Limit)]) -> Result<(), Duration> {
        let mut wait: Option<Duration> = None;
        for (key, limit) in counters {
            match self.store.hit(key, limit.window).await {
                Ok((count, left)) if count > limit.max => {
                    wait = Some(wait.map_or(left, |w| w.max(left)));
                }
                Ok(_) => {}
                Err(StoreUnavailable) => {
                    tracing::warn!(key, "attempt counter unavailable, not limited");
                }
            }
        }
        wait.map_or(Ok(()), Err)
    }

    /// Forget a counter; a store failure is only logged (D8).
    pub async fn clear(&self, key: &str) {
        if self.store.clear(key).await.is_err() {
            tracing::warn!(key, "attempt counter not cleared");
        }
    }
}

/// `Retry-After` in whole seconds, rounded up, at least 1 (D7).
pub fn retry_after_secs(wait: Duration) -> u64 {
    wait.as_secs_f64().ceil().max(1.0) as u64
}

/// In-memory `AttemptStore` for tests (D13): a manual clock that only
/// [`MemoryAttemptStore::advance`] moves.
#[cfg(test)]
pub struct MemoryAttemptStore {
    inner: std::sync::Mutex<MemoryInner>,
}

#[cfg(test)]
#[derive(Default)]
struct MemoryInner {
    now: Duration,
    counters: std::collections::HashMap<String, (u32, Duration)>,
}

#[cfg(test)]
impl MemoryAttemptStore {
    pub fn new() -> Self {
        Self {
            inner: std::sync::Mutex::new(MemoryInner::default()),
        }
    }

    /// Move the store's clock forward.
    pub fn advance(&self, by: Duration) {
        self.inner.lock().unwrap().now += by;
    }

    /// The keys of the windows still open (T16).
    pub fn keys(&self) -> Vec<String> {
        let inner = self.inner.lock().unwrap();
        inner
            .counters
            .iter()
            .filter(|(_, (_, expires))| *expires > inner.now)
            .map(|(k, _)| k.clone())
            .collect()
    }
}

#[cfg(test)]
#[async_trait]
impl AttemptStore for MemoryAttemptStore {
    async fn hit(&self, key: &str, window: Duration) -> Result<(u32, Duration), StoreUnavailable> {
        let mut inner = self.inner.lock().unwrap();
        let now = inner.now;
        let entry = inner
            .counters
            .entry(key.to_string())
            .or_insert((0, now + window));
        if entry.1 <= now {
            *entry = (0, now + window);
        }
        entry.0 += 1;
        Ok((entry.0, entry.1 - now))
    }

    async fn clear(&self, key: &str) -> Result<(), StoreUnavailable> {
        self.inner.lock().unwrap().counters.remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R1 against a real Redis (`docker compose up -d`, then
    /// `REDIS_URL=redis://127.0.0.1:6379 cargo test -p server -- --ignored redis_attempt`).
    #[tokio::test]
    #[ignore = "needs a Redis at REDIS_URL"]
    async fn redis_attempt_store_opens_one_window_and_clears() {
        let url = std::env::var("REDIS_URL").expect("REDIS_URL");
        let conn = redis::Client::open(url)
            .unwrap()
            .get_multiplexed_async_connection()
            .await
            .unwrap();
        let store = RedisAttemptStore::new(conn);
        let key = format!("throttle:test:{}", uuid::Uuid::new_v4());
        let window = Duration::from_secs(60);
        let (n, left) = store.hit(&key, window).await.unwrap();
        assert_eq!(n, 1);
        assert!(left > Duration::from_secs(58) && left <= window, "{left:?}");
        let (n, again) = store.hit(&key, Duration::from_secs(600)).await.unwrap();
        assert_eq!(n, 2);
        assert!(again <= left, "a second hit does not refresh the window");
        store.clear(&key).await.unwrap();
        assert_eq!(store.hit(&key, window).await.unwrap().0, 1);
        store.clear(&key).await.unwrap();
    }
}
