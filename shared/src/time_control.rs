//! **Time control**: a match's clock rule, `minutes+increment` (plan
//! time-controls D1–D4). Only the presets exist. Mirror:
//! `client/src/game/timeControl.ts` (D15).

use std::{fmt, str::FromStr, time::Duration};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TimeControl {
    minutes: u32,
    increment_secs: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Bullet,
    Blitz,
    Rapid,
}

/// A text that is not one of the presets' ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownTimeControl(pub String);

impl fmt::Display for UnknownTimeControl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown time control {:?}", self.0)
    }
}

impl std::error::Error for UnknownTimeControl {}

const fn tc(minutes: u32, increment_secs: u32) -> TimeControl {
    TimeControl {
        minutes,
        increment_secs,
    }
}

impl TimeControl {
    /// Every time control there is, in menu order (D1).
    pub const PRESETS: [TimeControl; 7] = [
        tc(1, 0),
        tc(2, 1),
        tc(3, 0),
        tc(3, 2),
        tc(5, 0),
        tc(10, 0),
        tc(15, 10),
    ];

    /// 10+0, the clock before time controls existed (D3).
    pub const DEFAULT: TimeControl = tc(10, 0);

    /// Each side's clock at the start.
    pub fn start(self) -> Duration {
        Duration::from_secs(u64::from(self.minutes) * 60)
    }

    /// Added to the mover's clock per accepted move (D5).
    pub fn increment(self) -> Duration {
        Duration::from_secs(u64::from(self.increment_secs))
    }

    /// Fixed per preset (D2).
    pub fn category(self) -> Category {
        match self.minutes {
            0..=2 => Category::Bullet,
            3..=9 => Category::Blitz,
            _ => Category::Rapid,
        }
    }
}

impl Default for TimeControl {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The id: `"3+2"` (D4).
impl fmt::Display for TimeControl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}+{}", self.minutes, self.increment_secs)
    }
}

impl FromStr for TimeControl {
    type Err = UnknownTimeControl;

    /// Only a preset's exact id (D4).
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::PRESETS
            .into_iter()
            .find(|tc| tc.to_string() == s)
            .ok_or_else(|| UnknownTimeControl(s.into()))
    }
}

impl TryFrom<String> for TimeControl {
    type Error = UnknownTimeControl;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
    }
}

impl From<TimeControl> for String {
    fn from(tc: TimeControl) -> String {
        tc.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preset_id_parses_and_prints_back() {
        let tc: TimeControl = "3+2".parse().unwrap();
        assert_eq!(tc.start(), Duration::from_secs(180));
        assert_eq!(tc.increment(), Duration::from_secs(2));
        let ids: Vec<String> = TimeControl::PRESETS.iter().map(|t| t.to_string()).collect();
        // Same literal list as client/src/game/timeControl.test.ts (D15).
        assert_eq!(ids, ["1+0", "2+1", "3+0", "3+2", "5+0", "10+0", "15+10"]);
        for preset in TimeControl::PRESETS {
            assert_eq!(preset.to_string().parse::<TimeControl>(), Ok(preset));
        }
    }

    #[test]
    fn anything_but_a_preset_id_is_refused() {
        for bad in ["4+0", "3+ 2", "3", "", "-1+0", "03+2", "3+2 ", "+"] {
            assert_eq!(
                bad.parse::<TimeControl>(),
                Err(UnknownTimeControl(bad.into())),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn categories_and_the_default() {
        use Category::*;
        let cats: Vec<Category> = TimeControl::PRESETS.iter().map(|t| t.category()).collect();
        assert_eq!(cats, [Bullet, Bullet, Blitz, Blitz, Blitz, Rapid, Rapid]);
        assert_eq!(TimeControl::default().to_string(), "10+0");
        assert_eq!(TimeControl::DEFAULT.start(), Duration::from_secs(600));
        assert_eq!(TimeControl::DEFAULT.increment(), Duration::ZERO);
    }

    #[test]
    fn serde_uses_the_id_string() {
        let tc: TimeControl = "15+10".parse().unwrap();
        assert_eq!(serde_json::to_string(&tc).unwrap(), r#""15+10""#);
        assert_eq!(
            serde_json::from_str::<TimeControl>(r#""15+10""#).unwrap(),
            tc
        );
        assert!(serde_json::from_str::<TimeControl>(r#""4+0""#).is_err());
    }
}
