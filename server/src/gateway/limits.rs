//! **Socket limits** (plan socket-limits): what one WebSocket may send.

use std::time::{Duration, Instant};

/// The numbers, production defaults in `Default`; tests use small ones.
#[derive(Debug, Clone)]
pub struct SocketLimits {
    /// Largest incoming message and frame, in bytes (D1).
    pub max_message: usize,
    /// Input frames, binary messages (D2).
    pub input: Rate,
    /// JSON (text) messages and protocol Pings (D2, D6b).
    pub json: Rate,
    /// Drops within `abuse_window` that close the socket (D3).
    pub abuse_drops: u32,
    pub abuse_window: Duration,
    /// How often the server sends a protocol Ping (D4).
    pub ping_every: Duration,
    /// The **Idle timeout**: silence that closes the socket (D4).
    pub idle_after: Duration,
}

impl Default for SocketLimits {
    fn default() -> Self {
        Self {
            max_message: 4096,
            input: Rate {
                per_sec: 120,
                burst: 120,
            },
            json: Rate {
                per_sec: 10,
                burst: 20,
            },
            abuse_drops: 200,
            abuse_window: Duration::from_secs(10),
            ping_every: Duration::from_secs(20),
            idle_after: Duration::from_secs(60),
        }
    }
}

/// A token bucket's refill per second and size, in messages (both ≥ 1).
#[derive(Debug, Clone, Copy)]
pub struct Rate {
    pub per_sec: u32,
    pub burst: u32,
}

/// Which bucket a message takes its token from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Input,
    Json,
}

/// What becomes of a message (D6): `Close` is a drop that ends the socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admit {
    Accept,
    Drop,
    Close,
}

/// The longest one write to a socket may take before the socket counts as
/// gone (D6c): a peer that stops reading cannot hold its session.
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// One token, in micro-tokens: the arithmetic is exact (D2).
const TOKEN: u64 = 1_000_000;

#[derive(Debug)]
struct Bucket {
    per_sec: u64,
    cap: u64,
    tokens: u64,
    at: Instant,
}

impl Bucket {
    fn new(rate: Rate, now: Instant) -> Self {
        assert!(rate.per_sec >= 1 && rate.burst >= 1, "{rate:?}");
        let cap = u64::from(rate.burst) * TOKEN;
        Self {
            per_sec: rate.per_sec.into(),
            cap,
            tokens: cap,
            at: now,
        }
    }

    fn take(&mut self, now: Instant) -> bool {
        let us =
            u64::try_from(now.saturating_duration_since(self.at).as_micros()).unwrap_or(u64::MAX);
        self.tokens = self
            .tokens
            .saturating_add(us.saturating_mul(self.per_sec))
            .min(self.cap);
        self.at = now;
        if self.tokens < TOKEN {
            return false;
        }
        self.tokens -= TOKEN;
        true
    }
}

/// One socket's rate rule (D2, D3), pure: times are passed in.
#[derive(Debug)]
pub struct SocketGate {
    input: Bucket,
    json: Bucket,
    abuse_drops: u32,
    abuse_window: Duration,
    /// The current drop window: its start and its drops so far.
    window: Option<(Instant, u32)>,
}

impl SocketGate {
    pub fn new(limits: &SocketLimits, now: Instant) -> Self {
        Self {
            input: Bucket::new(limits.input, now),
            json: Bucket::new(limits.json, now),
            abuse_drops: limits.abuse_drops,
            abuse_window: limits.abuse_window,
            window: None,
        }
    }

    /// Take a token of `kind` for one message arriving at `now`.
    pub fn admit(&mut self, kind: Kind, now: Instant) -> Admit {
        let bucket = match kind {
            Kind::Input => &mut self.input,
            Kind::Json => &mut self.json,
        };
        if bucket.take(now) {
            return Admit::Accept;
        }
        let drops = match &mut self.window {
            Some((start, drops)) if now.saturating_duration_since(*start) < self.abuse_window => {
                *drops += 1;
                *drops
            }
            _ => {
                self.window = Some((now, 1));
                1
            }
        };
        if drops >= self.abuse_drops {
            Admit::Close
        } else {
            Admit::Drop
        }
    }
}

/// Whether a socket's stream error is an incoming message over
/// `max_message` (plan socket-limits D1): tungstenite's capacity error.
pub fn is_oversize(err: &axum::Error) -> bool {
    use std::error::Error as _;
    err.source()
        .and_then(|e| e.downcast_ref::<tungstenite::Error>())
        .is_some_and(|e| matches!(e, tungstenite::Error::Capacity(_)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn gate(t0: Instant) -> SocketGate {
        SocketGate::new(&SocketLimits::default(), t0)
    }

    fn at(t0: Instant, us: u64) -> Instant {
        t0 + Duration::from_micros(us)
    }

    /// Admit `n` messages of `kind` at `now`; how many were accepted.
    fn burst(g: &mut SocketGate, kind: Kind, n: usize, now: Instant) -> usize {
        (0..n)
            .filter(|_| g.admit(kind, now) == Admit::Accept)
            .count()
    }

    // G1
    #[test]
    fn json_refills_ten_a_second_after_a_burst_of_twenty() {
        let t0 = Instant::now();
        let mut g = gate(t0);
        assert_eq!(burst(&mut g, Kind::Json, 20, t0), 20);
        assert_eq!(g.admit(Kind::Json, t0), Admit::Drop);
        assert_eq!(g.admit(Kind::Json, at(t0, 99_000)), Admit::Drop);
        assert_eq!(g.admit(Kind::Json, at(t0, 100_000)), Admit::Accept);
        assert_eq!(g.admit(Kind::Json, at(t0, 100_000)), Admit::Drop);
    }

    // G2
    #[test]
    fn inputs_and_json_have_separate_buckets() {
        let t0 = Instant::now();
        let mut g = gate(t0);
        burst(&mut g, Kind::Json, 21, t0);
        assert_eq!(burst(&mut g, Kind::Input, 120, t0), 120);
        assert_eq!(g.admit(Kind::Input, t0), Admit::Drop);
    }

    // G3
    #[test]
    fn a_steady_rate_under_the_refill_is_never_dropped() {
        let t0 = Instant::now();
        let mut g = gate(t0);
        assert_eq!(burst(&mut g, Kind::Input, 120, t0), 120);
        let steady = (1..=600)
            .filter(|&k| g.admit(Kind::Input, at(t0, k * 8_334)) == Admit::Accept)
            .count();
        assert_eq!(steady, 600);

        let mut g = gate(t0);
        let json = (0..60)
            .filter(|&k| g.admit(Kind::Json, at(t0, k * 16_667)) == Admit::Accept)
            .count();
        assert_eq!(json, 29);
    }

    // G4
    #[test]
    fn refill_stops_at_the_burst() {
        let t0 = Instant::now();
        let mut g = gate(t0);
        burst(&mut g, Kind::Json, 20, t0);
        let later = t0 + Duration::from_secs(10);
        assert_eq!(burst(&mut g, Kind::Json, 20, later), 20);
        assert_eq!(g.admit(Kind::Json, later), Admit::Drop);
    }

    // G5
    #[test]
    fn the_200th_drop_in_ten_seconds_closes() {
        let t0 = Instant::now();
        let mut g = gate(t0);
        burst(&mut g, Kind::Json, 20, t0);
        for _ in 0..199 {
            assert_eq!(g.admit(Kind::Json, t0), Admit::Drop);
        }
        assert_eq!(g.admit(Kind::Json, t0), Admit::Close);

        let mut g = gate(t0);
        burst(&mut g, Kind::Json, 20, t0);
        for _ in 0..199 {
            assert_eq!(g.admit(Kind::Json, t0), Admit::Drop);
        }
        // A new window: the bucket refilled meanwhile; empty it (accepts do
        // not touch the window), then drop.
        let later = t0 + Duration::from_secs(10);
        assert_eq!(burst(&mut g, Kind::Json, 20, later), 20);
        assert_eq!(g.admit(Kind::Json, later), Admit::Drop);
    }

    // K1
    #[test]
    fn only_a_capacity_error_is_an_oversized_message() {
        use tungstenite::error::{CapacityError, Error};
        let big = axum::Error::new(Error::Capacity(CapacityError::MessageTooLong {
            size: 5000,
            max_size: 4096,
        }));
        assert!(is_oversize(&big));
        assert!(!is_oversize(&axum::Error::new(Error::ConnectionClosed)));
        assert!(!is_oversize(&axum::Error::new(std::io::Error::other(
            "reset"
        ))));
    }
}
