//! **Attempt limit**s on login and signup (plan auth-throttle, ADR-0013):
//! fixed-window counters in Redis. "Throttle" is the code name (D16).

use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use async_trait::async_trait;
use axum::http::HeaderMap;
use ipnet::IpNet;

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

/// Logins per client IP per 15 min, successes included (D2, D3).
pub const LOGIN_IP: Limit = Limit {
    max: 30,
    window: Duration::from_secs(15 * 60),
};

/// Signups per client IP per hour (D2, D4).
pub const SIGNUP_IP: Limit = Limit {
    max: 5,
    window: Duration::from_secs(60 * 60),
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
    /// Take back one attempt this request counted (D4); a missing key stays
    /// missing, and a count that reaches 0 deletes the key (D14).
    async fn refund(&self, key: &str) -> Result<(), StoreUnavailable>;
    /// Forget `key`'s count (a successful login, D5).
    async fn clear(&self, key: &str) -> Result<(), StoreUnavailable>;
}

/// Counts in Redis (D14): each call is one Lua script, so no key is ever left
/// without a TTL.
pub struct RedisAttemptStore {
    conn: redis::aio::MultiplexedConnection,
    /// Counts every Redis error (plan observability D4).
    metrics: crate::metrics::Metrics,
}

impl RedisAttemptStore {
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

    /// Every Redis failure is logged and counted once, here, with its cause (D8).
    fn fail(&self, key: &str, e: redis::RedisError) -> StoreUnavailable {
        self.metrics.redis_failed();
        redis_error(key, e)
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

/// `DECR` only an existing key; delete it at 0 (D14).
const REFUND: &str = r"
if redis.call('EXISTS', KEYS[1]) == 1 then
  if redis.call('DECR', KEYS[1]) <= 0 then
    redis.call('DEL', KEYS[1])
  end
end
return 0
";

/// Every Redis failure is logged once, here, with its cause (D8).
fn redis_error(key: &str, e: redis::RedisError) -> StoreUnavailable {
    tracing::warn!(key, error = %e, "attempt counter unavailable, not limited");
    StoreUnavailable
}

#[async_trait]
impl AttemptStore for RedisAttemptStore {
    async fn hit(&self, key: &str, window: Duration) -> Result<(u32, Duration), StoreUnavailable> {
        let mut conn = self.conn.clone();
        let (count, ttl_ms): (u32, i64) = redis::Script::new(HIT)
            .key(key)
            .arg(window.as_millis() as u64)
            .invoke_async(&mut conn)
            .await
            .map_err(|e| self.fail(key, e))?;
        // A TTL ≤ 0 should not happen; it counts as the full window (D14).
        let left = if ttl_ms > 0 {
            Duration::from_millis(ttl_ms as u64)
        } else {
            window
        };
        Ok((count, left))
    }

    async fn refund(&self, key: &str) -> Result<(), StoreUnavailable> {
        let mut conn = self.conn.clone();
        redis::Script::new(REFUND)
            .key(key)
            .invoke_async::<i64>(&mut conn)
            .await
            .map(drop)
            .map_err(|e| self.fail(key, e))
    }

    async fn clear(&self, key: &str) -> Result<(), StoreUnavailable> {
        let mut conn = self.conn.clone();
        redis::AsyncCommands::del::<_, ()>(&mut conn, key)
            .await
            .map_err(|e| self.fail(key, e))
    }
}

/// The counter of a login's username (D6, D10): lowercased, cut to 32 `char`s.
pub fn login_user_key(username: &str) -> String {
    let name: String = username.to_lowercase().chars().take(32).collect();
    format!("throttle:login_user:{name}")
}

/// `TRUSTED_PROXIES` (D9): comma-separated IPs or CIDRs; empty is none.
pub fn parse_trusted(text: &str) -> anyhow::Result<Vec<IpNet>> {
    text.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            entry
                .parse::<IpNet>()
                .or_else(|_| entry.parse::<IpAddr>().map(IpNet::from))
                .map_err(|_| anyhow::anyhow!("TRUSTED_PROXIES: not an IP or CIDR: {entry}"))
        })
        .collect()
}

/// The client of a request from `peer` (D9, D10): `X-Forwarded-For` is read
/// only when the peer is a trusted proxy, right to left, skipping trusted hops.
pub fn client_ip(peer: IpAddr, trusted: &[IpNet], headers: &HeaderMap) -> IpAddr {
    let is_trusted = |ip: &IpAddr| trusted.iter().any(|net| net.contains(ip));
    let peer = peer.to_canonical();
    if !is_trusted(&peer) {
        return peer;
    }
    let entries: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .collect();
    let mut leftmost_trusted = None;
    for entry in entries.into_iter().rev() {
        let Ok(hop) = entry.parse::<IpAddr>() else {
            return peer;
        };
        let hop = hop.to_canonical();
        if !is_trusted(&hop) {
            return hop;
        }
        leftmost_trusted = Some(hop);
    }
    leftmost_trusted.unwrap_or(peer)
}

/// The counter form of a client IP (D10): IPv4 whole, IPv6 by its /64.
pub fn ip_key(ip: IpAddr) -> String {
    match ip.to_canonical() {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => ipnet::Ipv6Net::new(v6, 64)
            .expect("64 is a valid prefix")
            .trunc()
            .to_string(),
    }
}

/// Counts attempts and refuses those over a limit.
pub struct Throttle {
    store: Arc<dyn AttemptStore>,
    /// `TRUSTED_PROXIES` (D9).
    trusted: Vec<IpNet>,
}

impl Throttle {
    pub fn new(store: Arc<dyn AttemptStore>, trusted: Vec<IpNet>) -> Self {
        Self { store, trusted }
    }

    /// The counter key part of the client a request came from
    /// (`ip_key(client_ip(..))`); `None` without a peer address (D11).
    pub fn client_key(&self, peer: Option<SocketAddr>, headers: &HeaderMap) -> Option<String> {
        peer.map(|peer| ip_key(client_ip(peer.ip(), &self.trusted, headers)))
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
                // Skipped (D8); the store logged why.
                Err(StoreUnavailable) => {}
            }
        }
        wait.map_or(Ok(()), Err)
    }

    /// Take back an attempt this request counted; a failure is skipped (D8).
    pub async fn refund(&self, key: &str) {
        let _ = self.store.refund(key).await;
    }

    /// Forget a counter; a failure is skipped (D8).
    pub async fn clear(&self, key: &str) {
        let _ = self.store.clear(key).await;
    }
}

/// [`Throttle::refund`] when the app throttles at all (no Redis, nothing to refund).
pub async fn refund(state: &crate::AppState, key: &str) {
    if let Some(throttle) = &state.throttle {
        throttle.refund(key).await;
    }
}

/// [`Throttle::clear`] when the app throttles at all.
pub async fn clear(state: &crate::AppState, key: &str) {
    if let Some(throttle) = &state.throttle {
        throttle.clear(key).await;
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

    async fn refund(&self, key: &str) -> Result<(), StoreUnavailable> {
        let mut inner = self.inner.lock().unwrap();
        let now = inner.now;
        if let Some((count, expires)) = inner.counters.get_mut(key) {
            *count = count.saturating_sub(1);
            if *count == 0 || *expires <= now {
                inner.counters.remove(key);
            }
        }
        Ok(())
    }

    async fn clear(&self, key: &str) -> Result<(), StoreUnavailable> {
        self.inner.lock().unwrap().counters.remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    fn forwarded(values: &[&str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for v in values {
            headers.append("x-forwarded-for", v.parse().unwrap());
        }
        headers
    }

    const PROXY: &str = "172.18.0.1";

    fn trusted() -> Vec<IpNet> {
        parse_trusted("172.16.0.0/12, 10.0.0.0/8").unwrap()
    }

    #[test]
    fn an_untrusted_peer_is_the_client() {
        // C1
        let headers = forwarded(&["1.2.3.4"]);
        assert_eq!(
            client_ip(ip("9.9.9.9"), &trusted(), &headers),
            ip("9.9.9.9")
        );
    }

    #[test]
    fn a_trusted_proxy_forwards_the_client() {
        // C2, C3 (spoofed leftmost entry), C4 (trusted hop skipped), C5, C7
        let t = trusted();
        let from = |h: &[&str]| client_ip(ip(PROXY), &t, &forwarded(h));
        assert_eq!(from(&["1.2.3.4"]), ip("1.2.3.4"));
        assert_eq!(from(&["6.6.6.6, 1.2.3.4"]), ip("1.2.3.4"));
        assert_eq!(from(&["1.2.3.4, 10.0.0.5"]), ip("1.2.3.4"));
        assert_eq!(from(&[]), ip(PROXY));
        assert_eq!(from(&["6.6.6.6", "1.2.3.4, 10.0.0.5"]), ip("1.2.3.4"));
        // Every hop trusted: the leftmost.
        assert_eq!(from(&["10.0.0.7, 10.0.0.5"]), ip("10.0.0.7"));
    }

    #[test]
    fn an_unparsable_entry_stops_at_the_peer() {
        // C6, C6b
        let t = trusted();
        let from = |h: &[&str]| client_ip(ip(PROXY), &t, &forwarded(h));
        assert_eq!(from(&["1.2.3.4, garbage"]), ip(PROXY));
        assert_eq!(from(&["garbage, 10.0.0.5"]), ip(PROXY));
        assert_eq!(from(&["1.2.3.4:5678"]), ip(PROXY));
    }

    #[test]
    fn mapped_addresses_are_canonical() {
        // C8b: a mapped peer is trusted by its IPv4 range; C8 keys
        let headers = forwarded(&["1.2.3.4"]);
        assert_eq!(
            client_ip(ip("::ffff:10.0.0.5"), &trusted(), &headers),
            ip("1.2.3.4")
        );
        assert_eq!(
            client_ip(ip("::ffff:9.9.9.9"), &trusted(), &HeaderMap::new()),
            ip("9.9.9.9")
        );
        assert_eq!(ip_key(ip("1.2.3.4")), "1.2.3.4");
        assert_eq!(ip_key(ip("::ffff:1.2.3.4")), "1.2.3.4");
        assert_eq!(ip_key(ip("2001:db8::1")), ip_key(ip("2001:db8::2")));
        assert_eq!(ip_key(ip("2001:db8::1")), "2001:db8::/64");
        assert_ne!(ip_key(ip("2001:db8::1")), ip_key(ip("2001:db8:0:1::1")));
    }

    #[test]
    fn trusted_proxies_parse_or_fail() {
        // C9
        assert!(parse_trusted("").unwrap().is_empty());
        assert!(parse_trusted("  ").unwrap().is_empty());
        let three = parse_trusted("10.0.0.1, 172.16.0.0/12,::1").unwrap();
        assert_eq!(three.len(), 3);
        assert!(three[0].contains(&ip("10.0.0.1")));
        assert!(three[1].contains(&ip("172.31.255.255")));
        assert!(three[2].contains(&ip("::1")));
        assert!(parse_trusted("10.0.0.300").is_err());
        assert!(parse_trusted("10.0.0.0/33").is_err());
    }

    use redis::AsyncCommands;

    /// A Redis attempt store and a fresh key (plan redis-ci-tests D2), or
    /// `None` to skip.
    async fn redis_store() -> Option<(RedisAttemptStore, redis::aio::MultiplexedConnection, String)>
    {
        let conn = crate::storage::test_db::redis(0).await?;
        let key = format!("throttle:test:{}", uuid::Uuid::new_v4());
        Some((RedisAttemptStore::new(conn.clone()), conn, key))
    }

    async fn exists(conn: &mut redis::aio::MultiplexedConnection, key: &str) -> bool {
        conn.exists(key).await.unwrap()
    }

    async fn del(conn: &mut redis::aio::MultiplexedConnection, key: &str) {
        let _: () = conn.del(key).await.unwrap();
    }

    // A1
    #[tokio::test]
    async fn redis_attempt_hit_opens_one_window() {
        let Some((store, mut conn, key)) = redis_store().await else {
            return;
        };
        let window = Duration::from_secs(60);
        let (n, left) = store.hit(&key, window).await.unwrap();
        assert_eq!(n, 1);
        assert!(left > Duration::from_secs(58) && left <= window, "{left:?}");
        let (n, again) = store.hit(&key, Duration::from_secs(600)).await.unwrap();
        assert_eq!(n, 2);
        assert!(again <= left, "a second hit does not refresh the window");
        let pttl: i64 = conn.pttl(&key).await.unwrap();
        assert!(pttl > 0, "the key always has a TTL: {pttl}");
        del(&mut conn, &key).await;
    }

    // A2
    #[tokio::test]
    async fn redis_attempt_refund_takes_one_back() {
        let Some((store, mut conn, key)) = redis_store().await else {
            return;
        };
        let window = Duration::from_secs(60);
        store.hit(&key, window).await.unwrap();
        store.hit(&key, window).await.unwrap();
        store.refund(&key).await.unwrap();
        assert_eq!(store.hit(&key, window).await.unwrap().0, 2, "refunded");
        store.refund(&key).await.unwrap();
        store.refund(&key).await.unwrap();
        assert!(
            !exists(&mut conn, &key).await,
            "a count of 0 deletes the key"
        );
    }

    // A3
    #[tokio::test]
    async fn redis_attempt_refund_of_a_missing_key_creates_nothing() {
        let Some((store, mut conn, key)) = redis_store().await else {
            return;
        };
        store.refund(&key).await.unwrap();
        assert!(
            !exists(&mut conn, &key).await,
            "no key, so no key without a TTL"
        );
    }

    // A4
    #[tokio::test]
    async fn redis_attempt_clear_forgets_the_count() {
        let Some((store, mut conn, key)) = redis_store().await else {
            return;
        };
        let window = Duration::from_secs(60);
        store.hit(&key, window).await.unwrap();
        store.hit(&key, window).await.unwrap();
        store.clear(&key).await.unwrap();
        assert!(!exists(&mut conn, &key).await);
        let (n, left) = store.hit(&key, window).await.unwrap();
        assert_eq!(n, 1);
        assert!(left > Duration::from_secs(58), "a fresh window: {left:?}");
        del(&mut conn, &key).await;
    }
}
