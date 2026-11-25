//! The **Leaderboard** (plan leaderboard D2, D3, D9): accounts ranked by
//! rating, provisional ones left out. Pure: the store reads, this ranks.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::services::progress::{provisional_now, Stored};

/// One account as read for the ranking.
#[derive(Debug, Clone, PartialEq)]
pub struct Standing {
    pub account_id: Uuid,
    pub username: String,
    pub matches_played: u32,
    pub matches_won: u32,
    pub stored: Stored,
}

/// One ranked account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ranked {
    pub rank: u32,
    pub account_id: Uuid,
    pub username: String,
    pub rating: i32,
    pub matches_played: u32,
    pub matches_won: u32,
}

/// The established accounts at `now`, in order (D3): rating down, then
/// matches played down, then username (case-insensitive, unique); equal
/// ratings share a rank and the next one skips (1, 2, 2, 4).
pub fn rank(standings: Vec<Standing>, now: DateTime<Utc>) -> Vec<Ranked> {
    let mut listed: Vec<Standing> = standings
        .into_iter()
        .filter(|s| !provisional_now(&s.stored, now))
        .collect();
    listed.sort_by(|a, b| {
        b.stored
            .rating
            .cmp(&a.stored.rating)
            .then(b.matches_played.cmp(&a.matches_played))
            .then_with(|| a.username.to_lowercase().cmp(&b.username.to_lowercase()))
    });
    let mut ranked: Vec<Ranked> = Vec::with_capacity(listed.len());
    for (i, s) in listed.into_iter().enumerate() {
        let rank = match ranked.last() {
            Some(prev) if prev.rating == s.stored.rating => prev.rank,
            _ => i as u32 + 1,
        };
        ranked.push(Ranked {
            rank,
            account_id: s.account_id,
            username: s.username,
            rating: s.stored.rating,
            matches_played: s.matches_played,
            matches_won: s.matches_won,
        });
    }
    ranked
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, TimeZone};

    use super::*;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 25, 12, 0, 0).unwrap()
    }

    /// An established account (deviation 50, rated an hour ago).
    fn standing(n: u128, name: &str, rating: i32, played: u32) -> Standing {
        Standing {
            account_id: Uuid::from_u128(n),
            username: name.into(),
            matches_played: played,
            matches_won: played / 2,
            stored: Stored {
                rating,
                deviation: 50.0,
                volatility: 0.06,
                last_rated_at: Some(now() - Duration::hours(1)),
            },
        }
    }

    fn order(ranked: &[Ranked]) -> Vec<(u32, &str)> {
        ranked
            .iter()
            .map(|r| (r.rank, r.username.as_str()))
            .collect()
    }

    /// R1: rating, then played; equal ratings share a rank, the next skips.
    #[test]
    fn r1_ratings_rank_with_shared_places() {
        let ranked = rank(
            vec![
                standing(1, "d", 1300, 3),
                standing(2, "b", 1400, 5),
                standing(3, "a", 1500, 10),
                standing(4, "c", 1400, 9),
            ],
            now(),
        );
        assert_eq!(order(&ranked), [(1, "a"), (2, "c"), (2, "b"), (4, "d")]);
        assert_eq!(
            ranked[0],
            Ranked {
                rank: 1,
                account_id: Uuid::from_u128(3),
                username: "a".into(),
                rating: 1500,
                matches_played: 10,
                matches_won: 5,
            }
        );
    }

    /// R2: equal rating and played: username, case-insensitive.
    #[test]
    fn r2_ties_by_name() {
        let ranked = rank(
            vec![standing(1, "Bob", 1400, 5), standing(2, "alice", 1400, 5)],
            now(),
        );
        assert_eq!(order(&ranked), [(1, "alice"), (1, "Bob")]);
    }

    /// R3: provisional now (deviation, or aged past 110) is left out.
    #[test]
    fn r3_provisional_ratings_are_left_out() {
        let mut wide = standing(1, "wide", 1600, 20);
        wide.stored.deviation = 120.0;
        let mut away = standing(2, "away", 1600, 20);
        away.stored.deviation = 100.0;
        away.stored.last_rated_at = Some(now() - Duration::days(730));
        let mut recent = standing(3, "recent", 1500, 20);
        recent.stored.deviation = 100.0;
        recent.stored.last_rated_at = Some(now() - Duration::days(1));
        assert_eq!(
            order(&rank(vec![wide, away, recent], now())),
            [(1, "recent")]
        );
    }

    /// R4: nobody, nobody ranked.
    #[test]
    fn r4_empty() {
        assert_eq!(rank(Vec::new(), now()), Vec::new());
    }
}
