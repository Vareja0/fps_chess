//! The server's **Metrics** (plan observability D3, D4, ADR-0016): one set
//! of Prometheus counters and gauges, passed explicitly to what counts, and
//! encoded for the private metrics listener.

use std::sync::Arc;

use prometheus_client::{
    encoding::{text::encode, EncodeLabelSet},
    metrics::{counter::Counter, family::Family, gauge::Gauge, info::Info},
    registry::Registry,
};
use shared::{protocol::DuelEndReason, time_control::TimeControl};

/// Who a match was against (plan observability D4).
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub enum Opponent {
    Human,
    Bot,
}

/// How a duel was decided.
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub enum Reason {
    Eliminated,
    Timeout,
    Abandoned,
}

impl Opponent {
    fn as_str(self) -> &'static str {
        match self {
            Opponent::Human => "human",
            Opponent::Bot => "bot",
        }
    }
}

impl Reason {
    fn as_str(self) -> &'static str {
        match self {
            Reason::Eliminated => "eliminated",
            Reason::Timeout => "timeout",
            Reason::Abandoned => "abandoned",
        }
    }
}

impl ReportOutcome {
    fn as_str(self) -> &'static str {
        match self {
            ReportOutcome::Logged => "logged",
            ReportOutcome::Limited => "limited",
            ReportOutcome::Invalid => "invalid",
        }
    }
}

impl From<DuelEndReason> for Reason {
    fn from(r: DuelEndReason) -> Self {
        match r {
            DuelEndReason::Eliminated => Reason::Eliminated,
            DuelEndReason::Timeout => Reason::Timeout,
            DuelEndReason::Abandoned => Reason::Abandoned,
        }
    }
}

/// Why a socket met its **Socket limits** (plan socket-limits D7).
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub enum LimitReason {
    Dropped,
    Oversize,
    Abuse,
    Idle,
}

impl LimitReason {
    const ALL: [LimitReason; 4] = [
        LimitReason::Dropped,
        LimitReason::Oversize,
        LimitReason::Abuse,
        LimitReason::Idle,
    ];

    fn as_str(self) -> &'static str {
        match self {
            LimitReason::Dropped => "dropped",
            LimitReason::Oversize => "oversize",
            LimitReason::Abuse => "abuse",
            LimitReason::Idle => "idle",
        }
    }
}

/// What became of a **Client error report** (plan observability D6).
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub enum ReportOutcome {
    Logged,
    Limited,
    Invalid,
}

#[derive(Debug, Clone, Hash, PartialEq, Eq, EncodeLabelSet)]
struct OpponentLabel {
    opponent: &'static str,
}

#[derive(Debug, Clone, Hash, PartialEq, Eq, EncodeLabelSet)]
struct ReasonLabel {
    reason: &'static str,
}

#[derive(Debug, Clone, Hash, PartialEq, Eq, EncodeLabelSet)]
struct OutcomeLabel {
    outcome: &'static str,
}

#[derive(Debug, Clone, Hash, PartialEq, Eq, EncodeLabelSet)]
struct TimeControlLabel {
    time_control: String,
}

#[derive(Debug, Clone, Hash, PartialEq, Eq, EncodeLabelSet)]
struct BuildLabel {
    build: String,
}

/// The metric set. Cloning shares it; `Default` is a fresh set nobody
/// exposes (unmetered builders, tests).
#[derive(Clone)]
pub struct Metrics {
    registry: Arc<Registry>,
    matches_live: Family<OpponentLabel, Gauge>,
    matches_finished: Family<OpponentLabel, Counter>,
    duels_live: Gauge,
    duels_decided: Family<ReasonLabel, Counter>,
    practice_live: Gauge,
    sockets: Gauge,
    queue_length: Family<TimeControlLabel, Gauge>,
    record_failures: Counter,
    redis_errors: Counter,
    postgres_errors: Counter,
    client_errors: Family<OutcomeLabel, Counter>,
    socket_limited: Family<ReasonLabel, Counter>,
    matches_aborted: Counter,
}

impl Default for Metrics {
    fn default() -> Self {
        Self::new("dev")
    }
}

/// Holds one unit of a gauge: up on creation, down on drop (D4).
#[must_use = "the gauge falls as soon as the guard is dropped"]
pub struct Live(Gauge);

impl Live {
    fn new(g: &Gauge) -> Self {
        g.inc();
        Live(g.clone())
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.0.dec();
    }
}

impl Metrics {
    /// A fresh set reporting `build` as the server's build id.
    pub fn new(build: &str) -> Self {
        let mut r = Registry::with_prefix("fps_chess");
        let m = Self {
            registry: Arc::new(Registry::default()),
            matches_live: Family::default(),
            matches_finished: Family::default(),
            duels_live: Gauge::default(),
            duels_decided: Family::default(),
            practice_live: Gauge::default(),
            sockets: Gauge::default(),
            queue_length: Family::default(),
            record_failures: Counter::default(),
            redis_errors: Counter::default(),
            postgres_errors: Counter::default(),
            client_errors: Family::default(),
            socket_limited: Family::default(),
            matches_aborted: Counter::default(),
        };
        // Every labelled series exists from the start, at 0.
        for opponent in [Opponent::Human, Opponent::Bot] {
            let _ = m.matches_live.get_or_create(&OpponentLabel {
                opponent: opponent.as_str(),
            });
            let _ = m.matches_finished.get_or_create(&OpponentLabel {
                opponent: opponent.as_str(),
            });
        }
        for reason in [Reason::Eliminated, Reason::Timeout, Reason::Abandoned] {
            let _ = m.duels_decided.get_or_create(&ReasonLabel {
                reason: reason.as_str(),
            });
        }
        for outcome in [
            ReportOutcome::Logged,
            ReportOutcome::Limited,
            ReportOutcome::Invalid,
        ] {
            let _ = m.client_errors.get_or_create(&OutcomeLabel {
                outcome: outcome.as_str(),
            });
        }
        for reason in LimitReason::ALL {
            let _ = m.socket_limited.get_or_create(&ReasonLabel {
                reason: reason.as_str(),
            });
        }
        for tc in TimeControl::PRESETS {
            let _ = m.queue_length.get_or_create(&TimeControlLabel {
                time_control: tc.to_string(),
            });
        }
        r.register(
            "matches_live",
            "Matches being played",
            m.matches_live.clone(),
        );
        r.register(
            "matches_finished",
            "Matches that reached a result",
            m.matches_finished.clone(),
        );
        r.register("duels_live", "Duels being fought", m.duels_live.clone());
        r.register("duels_decided", "Duels decided", m.duels_decided.clone());
        r.register(
            "practice_live",
            "Practice range sessions",
            m.practice_live.clone(),
        );
        r.register("sockets", "Open WebSocket sessions", m.sockets.clone());
        r.register(
            "queue_length",
            "Seats waiting in the queue",
            m.queue_length.clone(),
        );
        r.register(
            "record_failures",
            "Finished matches whose result could not be written",
            m.record_failures.clone(),
        );
        r.register(
            "redis_errors",
            "Errors returned by Redis",
            m.redis_errors.clone(),
        );
        r.register(
            "postgres_errors",
            "Errors returned by PostgreSQL",
            m.postgres_errors.clone(),
        );
        r.register(
            "client_errors",
            "Client error reports received",
            m.client_errors.clone(),
        );
        r.register(
            "matches_aborted",
            "Human matches ended with no result by a server restart",
            m.matches_aborted.clone(),
        );
        r.register(
            "socket_limited",
            "Sockets that met their socket limits, by reason",
            m.socket_limited.clone(),
        );
        r.register(
            "build",
            "The server's build",
            Info::new(BuildLabel {
                build: build.to_string(),
            }),
        );
        Self {
            registry: Arc::new(r),
            ..m
        }
    }

    /// The OpenMetrics text exposition.
    pub fn encode(&self) -> String {
        let mut out = String::new();
        encode(&mut out, &self.registry).expect("writing to a String cannot fail");
        out
    }

    pub fn match_live(&self, opponent: Opponent) -> Live {
        Live::new(&self.matches_live.get_or_create(&OpponentLabel {
            opponent: opponent.as_str(),
        }))
    }

    pub fn match_finished(&self, opponent: Opponent) {
        self.matches_finished
            .get_or_create(&OpponentLabel {
                opponent: opponent.as_str(),
            })
            .inc();
    }

    pub fn duel_live(&self) -> Live {
        Live::new(&self.duels_live)
    }

    pub fn duel_decided(&self, reason: impl Into<Reason>) {
        self.duels_decided
            .get_or_create(&ReasonLabel {
                reason: reason.into().as_str(),
            })
            .inc();
    }

    pub fn practice_live(&self) -> Live {
        Live::new(&self.practice_live)
    }

    pub fn socket(&self) -> Live {
        Live::new(&self.sockets)
    }

    /// The queue's current length for `tc` (set at scrape time).
    pub fn set_queue_length(&self, tc: TimeControl, seats: usize) {
        self.queue_length
            .get_or_create(&TimeControlLabel {
                time_control: tc.to_string(),
            })
            .set(seats as i64);
    }

    pub fn record_failed(&self) {
        self.record_failures.inc();
    }

    /// Count a Redis command's error (D4); the result passes through.
    pub fn redis<T, E>(&self, result: Result<T, E>) -> Result<T, E> {
        if result.is_err() {
            self.redis_failed();
        }
        result
    }

    /// One PostgreSQL error, already turned into something else.
    pub fn postgres_failed(&self) {
        self.postgres_errors.inc();
    }

    /// One Redis error, already turned into something else.
    pub fn redis_failed(&self) {
        self.redis_errors.inc();
    }

    /// Count a PostgreSQL query's error (D4); the result passes through.
    pub fn postgres<T, E>(&self, result: Result<T, E>) -> Result<T, E> {
        if result.is_err() {
            self.postgres_failed();
        }
        result
    }

    pub fn client_error(&self, outcome: ReportOutcome) {
        self.client_errors
            .get_or_create(&OutcomeLabel {
                outcome: outcome.as_str(),
            })
            .inc();
    }

    /// A human match ended with **No result** by a **Server restart** (plan
    /// server-restart D13).
    pub fn match_aborted(&self) {
        self.matches_aborted.inc();
    }

    /// A socket met its **Socket limits** (plan socket-limits D7).
    pub fn socket_limited(&self, reason: LimitReason) {
        self.socket_limited
            .get_or_create(&ReasonLabel {
                reason: reason.as_str(),
            })
            .inc();
    }
}

/// Typed reads, for tests.
#[cfg(test)]
impl Metrics {
    pub fn matches_live(&self, opponent: Opponent) -> i64 {
        self.matches_live
            .get_or_create(&OpponentLabel {
                opponent: opponent.as_str(),
            })
            .get()
    }
    pub fn matches_finished(&self, opponent: Opponent) -> u64 {
        self.matches_finished
            .get_or_create(&OpponentLabel {
                opponent: opponent.as_str(),
            })
            .get()
    }
    pub fn duels_live(&self) -> i64 {
        self.duels_live.get()
    }
    pub fn duels_decided(&self, reason: Reason) -> u64 {
        self.duels_decided
            .get_or_create(&ReasonLabel {
                reason: reason.as_str(),
            })
            .get()
    }
    pub fn practices_live(&self) -> i64 {
        self.practice_live.get()
    }
    pub fn sockets(&self) -> i64 {
        self.sockets.get()
    }
    pub fn record_failures(&self) -> u64 {
        self.record_failures.get()
    }
    pub fn redis_errors(&self) -> u64 {
        self.redis_errors.get()
    }
    pub fn postgres_errors(&self) -> u64 {
        self.postgres_errors.get()
    }
    pub fn client_errors(&self, outcome: ReportOutcome) -> u64 {
        self.client_errors
            .get_or_create(&OutcomeLabel {
                outcome: outcome.as_str(),
            })
            .get()
    }

    pub fn matches_aborted(&self) -> u64 {
        self.matches_aborted.get()
    }

    pub fn socket_limits(&self, reason: LimitReason) -> u64 {
        self.socket_limited
            .get_or_create(&ReasonLabel {
                reason: reason.as_str(),
            })
            .get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // M1
    #[test]
    fn a_fresh_set_shows_every_family_at_zero() {
        let text = Metrics::new("abc123").encode();
        for family in [
            "matches_live gauge",
            "matches_finished counter",
            "duels_live gauge",
            "duels_decided counter",
            "practice_live gauge",
            "sockets gauge",
            "queue_length gauge",
            "record_failures counter",
            "redis_errors counter",
            "postgres_errors counter",
            "client_errors counter",
            "matches_aborted counter",
            "build info",
        ] {
            assert!(
                text.contains(&format!("# TYPE fps_chess_{family}\n")),
                "{family} missing:\n{text}"
            );
        }
        for line in [
            r#"fps_chess_matches_live{opponent="human"} 0"#,
            r#"fps_chess_matches_live{opponent="bot"} 0"#,
            r#"fps_chess_duels_decided_total{reason="timeout"} 0"#,
            r#"fps_chess_client_errors_total{outcome="limited"} 0"#,
            r#"fps_chess_queue_length{time_control="1+0"} 0"#,
            r#"fps_chess_build_info{build="abc123"} 1"#,
        ] {
            assert!(text.contains(line), "{line} missing:\n{text}");
        }
    }

    // M1 (plan socket-limits)
    #[test]
    fn socket_limits_are_counted_by_reason() {
        let m = Metrics::default();
        assert!(m
            .encode()
            .contains(r#"fps_chess_socket_limited_total{reason="oversize"} 0"#));
        m.socket_limited(LimitReason::Oversize);
        assert_eq!(m.socket_limits(LimitReason::Oversize), 1);
        assert!(m
            .encode()
            .contains(r#"fps_chess_socket_limited_total{reason="oversize"} 1"#));
    }

    // M2
    #[test]
    fn a_live_guard_holds_its_gauge_up() {
        let m = Metrics::default();
        let a = m.duel_live();
        let b = m.duel_live();
        assert_eq!(m.duels_live(), 2);
        drop(a);
        assert_eq!(m.duels_live(), 1);
        drop(b);
        assert_eq!(m.duels_live(), 0);
    }

    // M4
    #[test]
    fn store_errors_are_counted_as_they_pass() {
        let m = Metrics::default();
        assert_eq!(m.redis(Ok::<_, ()>(1)), Ok(1));
        assert_eq!(m.redis(Err::<(), _>("down")), Err("down"));
        assert_eq!(m.postgres(Err::<(), _>("down")), Err("down"));
        assert_eq!((m.redis_errors(), m.postgres_errors()), (1, 1));
    }
}
