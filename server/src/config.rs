//! Runtime configuration from environment variables (see `.env.example`).

pub struct Config {
    /// `BIND_ADDR`, default `0.0.0.0:3000`.
    pub bind_addr: String,
    /// `DATABASE_URL`. Unset = run without PostgreSQL.
    pub database_url: Option<String>,
    /// `REDIS_URL`. Unset = run without Redis.
    pub redis_url: Option<String>,
    /// `STATIC_DIR`: the built client (`client/dist`) to serve. Unset = API only
    /// (in development Vite serves the client).
    pub static_dir: Option<std::path::PathBuf>,
    /// `TRUSTED_PROXIES`: the proxies whose `X-Forwarded-For` names the client
    /// (plan auth-throttle D9). Unset = none; a malformed entry fails startup.
    pub trusted_proxies: Vec<ipnet::IpNet>,
    /// `METRICS_ADDR`: the private metrics listener (plan observability D1,
    /// ADR-0016). Unset = no metrics; not an address = a startup error.
    pub metrics_addr: Option<std::net::SocketAddr>,
    /// `BUILD_ID`: the build this server runs (plan
    /// observability D7); unset or empty = `dev`.
    pub build_id: String,
    /// `DUEL_TIME_LIMIT_SECS`: each duel's **Time limit** (plan e2e-smoke D2);
    /// for tests only. Unset or empty = 60 s.
    pub duel_time_limit: std::time::Duration,
    /// `SHUTDOWN_GRACE_SECS`: the **Restart grace** (plan server-restart D1).
    pub shutdown_grace: std::time::Duration,
}

/// `METRICS_ADDR`'s value: absent or empty = none.
pub fn parse_metrics_addr(value: Option<&str>) -> anyhow::Result<Option<std::net::SocketAddr>> {
    match value.filter(|v| !v.is_empty()) {
        None => Ok(None),
        Some(v) => v
            .parse()
            .map(Some)
            .map_err(|e| anyhow::anyhow!("METRICS_ADDR {v:?} is not an address: {e}")),
    }
}

/// `DUEL_TIME_LIMIT_SECS`'s value: absent or empty = the game's 60 s, else
/// a whole number of seconds from 1 to 60.
pub fn parse_duel_time_limit(value: Option<&str>) -> anyhow::Result<std::time::Duration> {
    let Some(v) = value.filter(|v| !v.is_empty()) else {
        return Ok(crate::game::DUEL_TIME_LIMIT);
    };
    match v.parse::<u64>() {
        Ok(secs @ 1..=60) => Ok(std::time::Duration::from_secs(secs)),
        _ => anyhow::bail!(
            "DUEL_TIME_LIMIT_SECS {v:?} must be a whole number of seconds from 1 to 60"
        ),
    }
}

/// `SHUTDOWN_GRACE_SECS`'s value: the **Restart grace** (plan
/// server-restart D1). Absent or empty = 5 min, else 0 to 1800 whole seconds.
pub fn parse_shutdown_grace(value: Option<&str>) -> anyhow::Result<std::time::Duration> {
    let Some(v) = value.filter(|v| !v.is_empty()) else {
        return Ok(std::time::Duration::from_secs(300));
    };
    match v.parse::<u64>() {
        Ok(secs @ 0..=1800) => Ok(std::time::Duration::from_secs(secs)),
        _ => anyhow::bail!(
            "SHUTDOWN_GRACE_SECS {v:?} must be a whole number of seconds from 0 to 1800"
        ),
    }
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        Ok(Self {
            bind_addr: var("BIND_ADDR").unwrap_or_else(|| "0.0.0.0:3000".into()),
            database_url: var("DATABASE_URL"),
            redis_url: var("REDIS_URL"),
            static_dir: var("STATIC_DIR").map(Into::into),
            trusted_proxies: crate::services::throttle::parse_trusted(
                &var("TRUSTED_PROXIES").unwrap_or_default(),
            )?,
            metrics_addr: parse_metrics_addr(var("METRICS_ADDR").as_deref())?,
            build_id: var("BUILD_ID").unwrap_or_else(|| "dev".into()),
            duel_time_limit: parse_duel_time_limit(var("DUEL_TIME_LIMIT_SECS").as_deref())?,
            shutdown_grace: parse_shutdown_grace(var("SHUTDOWN_GRACE_SECS").as_deref())?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // C1 (plan server-restart D1)
    #[test]
    fn the_shutdown_grace_is_five_minutes_unless_set() {
        use std::time::Duration;
        assert_eq!(
            parse_shutdown_grace(None).unwrap(),
            Duration::from_secs(300)
        );
        assert_eq!(
            parse_shutdown_grace(Some("")).unwrap(),
            Duration::from_secs(300)
        );
        for (v, secs) in [("0", 0), ("1800", 1800), ("30", 30)] {
            assert_eq!(
                parse_shutdown_grace(Some(v)).unwrap(),
                Duration::from_secs(secs)
            );
        }
        for v in ["1801", "-1", "x", "1.5"] {
            assert!(parse_shutdown_grace(Some(v)).is_err(), "{v}");
        }
    }

    // L3 (plan observability D1)
    #[test]
    fn metrics_addr_is_optional_and_must_be_an_address() {
        assert_eq!(parse_metrics_addr(None).unwrap(), None);
        assert_eq!(parse_metrics_addr(Some("")).unwrap(), None);
        assert_eq!(
            parse_metrics_addr(Some("0.0.0.0:9100")).unwrap(),
            Some("0.0.0.0:9100".parse().unwrap())
        );
        assert!(parse_metrics_addr(Some("nope")).is_err());
    }

    // S1 (plan e2e-smoke D2)
    #[test]
    fn the_duel_time_limit_defaults_to_sixty_seconds() {
        use std::time::Duration;
        assert_eq!(
            parse_duel_time_limit(None).unwrap(),
            Duration::from_secs(60)
        );
        assert_eq!(
            parse_duel_time_limit(Some("")).unwrap(),
            Duration::from_secs(60)
        );
        for (v, secs) in [("3", 3), ("1", 1), ("60", 60)] {
            assert_eq!(
                parse_duel_time_limit(Some(v)).unwrap(),
                Duration::from_secs(secs)
            );
        }
    }

    // S2
    #[test]
    fn the_duel_time_limit_must_be_one_to_sixty_whole_seconds() {
        for v in ["0", "61", "abc", "-1", "2.5"] {
            let e = parse_duel_time_limit(Some(v)).unwrap_err().to_string();
            assert!(e.contains("DUEL_TIME_LIMIT_SECS"), "{v}: {e}");
        }
    }
}
