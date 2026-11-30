//! The **Report limit** (plan observability D6): how many **Client error
//! report**s are accepted per minute, per client IP and in total. In memory:
//! reports are logged by this process, and the limit must hold without Redis.

use std::{
    collections::HashMap,
    net::IpAddr,
    sync::Mutex,
    time::{Duration, Instant},
};

/// Reports one IP may send per window.
pub const PER_IP: u32 = 10;
/// Reports accepted per window from everyone.
pub const TOTAL: u32 = 120;
/// A window's length; it starts at the first check after the last one ended.
pub const WINDOW: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct ReportLimit {
    window: Mutex<Window>,
}

#[derive(Default)]
struct Window {
    started: Option<Instant>,
    total: u32,
    /// Only IPs that got a report in this window: at most `TOTAL` of them.
    per_ip: HashMap<IpAddr, u32>,
}

impl ReportLimit {
    /// Spend one report for `ip` at `now`; refused with the time left in
    /// the window.
    pub fn check(&self, ip: IpAddr, now: Instant) -> Result<(), Duration> {
        let mut w = self.window.lock().expect("report limit poisoned");
        let ended = w.started.is_none_or(|s| now >= s + WINDOW);
        if ended {
            *w = Window {
                started: Some(now),
                ..Window::default()
            };
        }
        let started = w.started.expect("set above");
        let left = (started + WINDOW).saturating_duration_since(now);
        if w.total >= TOTAL || w.per_ip.get(&ip).is_some_and(|n| *n >= PER_IP) {
            return Err(left);
        }
        w.total += 1;
        *w.per_ip.entry(ip).or_default() += 1;
        Ok(())
    }

    /// IPs tracked in the current window (tests).
    #[cfg(test)]
    pub fn tracked(&self) -> usize {
        self.window.lock().unwrap().per_ip.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(n: u32) -> IpAddr {
        IpAddr::from(n.to_be_bytes())
    }

    // E4
    #[test]
    fn ten_a_minute_per_ip_then_a_new_window() {
        let limit = ReportLimit::default();
        let t0 = Instant::now();
        for _ in 0..PER_IP {
            assert_eq!(limit.check(ip(1), t0), Ok(()));
        }
        assert_eq!(
            limit.check(ip(1), t0 + Duration::from_secs(20)),
            Err(Duration::from_secs(40))
        );
        assert_eq!(limit.check(ip(2), t0 + Duration::from_secs(20)), Ok(()));
        assert_eq!(limit.check(ip(1), t0 + WINDOW), Ok(()));
    }

    // E5
    #[test]
    fn a_hundred_and_twenty_a_minute_in_all() {
        let limit = ReportLimit::default();
        let t0 = Instant::now();
        for n in 0..TOTAL {
            assert_eq!(limit.check(ip(n), t0), Ok(()));
        }
        assert!(limit.check(ip(9999), t0).is_err());
    }

    // E8
    #[test]
    fn it_never_tracks_more_than_the_total() {
        let limit = ReportLimit::default();
        let t0 = Instant::now();
        let allowed = (0..200).filter(|n| limit.check(ip(*n), t0).is_ok()).count();
        assert_eq!((allowed, limit.tracked()), (120, 120));
    }
}
