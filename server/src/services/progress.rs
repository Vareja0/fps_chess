//! Progress after a match (plan accounts D4, D13): matches played, won and
//! drawn, and the Glicko-2 **Rating** with its **Rating deviation** and
//! volatility (plan glicko-ratings, ADR-0012). Guests count as rated 1200 with
//! an unknown strength, and are never written.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use shared::{
    chess::{Color, GameResult},
    time_control::TimeControl,
};
use uuid::Uuid;

use crate::services::{
    auth::AccountIdentity,
    history::{result_columns, DuelRecord, DuelRow, SideRecord},
    rating::{self, Glicko},
};

/// An account's stored rating state (its `progress` row, plan glicko-ratings D2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stored {
    pub rating: i32,
    pub deviation: f64,
    pub volatility: f64,
    /// When it last played a rated match; `None` never (or before 0007).
    pub last_rated_at: Option<DateTime<Utc>>,
}

impl Stored {
    /// A new account (the column defaults).
    pub fn fresh() -> Self {
        Self {
            rating: rating::FRESH.rating as i32,
            deviation: rating::FRESH.deviation,
            volatility: rating::FRESH.volatility,
            last_rated_at: None,
        }
    }

    fn glicko(&self) -> Glicko {
        Glicko {
            rating: f64::from(self.rating),
            deviation: self.deviation,
            volatility: self.volatility,
        }
    }

    /// Aged by the days from its last rated match to `at` (D5).
    pub fn aged(&self, at: DateTime<Utc>) -> Glicko {
        let days = self.last_rated_at.map_or(0.0, |last| {
            (at - last).num_milliseconds() as f64 / 86_400_000.0
        });
        rating::age(self.glicko(), days)
    }
}

/// Is this stored rating a **Provisional rating** at `now`: its deviation,
/// widened by the days since its last rated match, above the threshold (D6).
pub fn provisional_now(stored: &Stored, now: DateTime<Utc>) -> bool {
    rating::provisional(stored.aged(now).deviation)
}

/// An account's rating state after a match, to write back (D8).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rated {
    pub rating: i32,
    pub deviation: f64,
    pub volatility: f64,
    pub last_rated_at: DateTime<Utc>,
}

/// White's and black's new rating states for a match finished `at`: `Some`
/// for each account side (a missing row counts as a fresh account), `None`
/// for a guest. Both sides are aged first and rated from those pre-match
/// values; a guest is `rating::GUEST`, never aged (D1, D3, D5).
pub fn rate(
    sides: [Side; 2],
    before: [Option<Stored>; 2],
    at: DateTime<Utc>,
) -> [Option<Rated>; 2] {
    rate_with(sides, before, at, rating::update)
}

/// `rate` with the update step injected (tests break it to check the guard, D8).
pub fn rate_with(
    sides: [Side; 2],
    before: [Option<Stored>; 2],
    at: DateTime<Utc>,
    update: impl Fn(Glicko, &[(Glicko, f64)]) -> Glicko,
) -> [Option<Rated>; 2] {
    // A missing progress row is rated as a fresh account (the same numbers as a
    // guest); its write finds no row and is logged, and its history ratings stay
    // `None` (match-history D3).
    let stored = |i: usize| before[i].unwrap_or_else(Stored::fresh);
    let pre = [0, 1].map(|i| match sides[i].account {
        Some(_) => stored(i).aged(at),
        None => rating::GUEST,
    });
    [0, 1].map(|i| {
        sides[i].account?;
        let previous = stored(i);
        let last_rated_at = previous.last_rated_at.map_or(at, |last| last.max(at));
        let new = update(pre[i], &[(pre[1 - i], sides[i].score)]);
        if !new.is_finite() {
            tracing::error!(account = ?sides[i].account, ?new, "non-finite rating update; keeping the old rating");
            return Some(Rated {
                rating: previous.rating,
                deviation: previous.deviation,
                volatility: previous.volatility,
                last_rated_at,
            });
        }
        Some(Rated {
            // Rounded half away from zero, never below 0 (D2).
            rating: new.rating.round().max(0.0) as i32,
            deviation: new.deviation,
            volatility: new.volatility,
            last_rated_at,
        })
    })
}

/// One side of a finished match: its account (`None` = guest) and score.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Side {
    pub account: Option<Uuid>,
    pub score: f64,
}

/// White's and black's sides for `result`, accounts from the match's
/// construction-time snapshot (D13): a win is 1 / 0, a draw 0.5 / 0.5.
pub fn scores(result: GameResult, accounts: &HashMap<Color, AccountIdentity>) -> [Side; 2] {
    let score = |side: Color| match result.winner {
        Some(w) if w == side => 1.0,
        Some(_) => 0.0,
        None => 0.5,
    };
    [Color::White, Color::Black].map(|side| Side {
        account: accounts.get(&side).map(|a| a.id),
        score: score(side),
    })
}

/// A row to write: an account's new rating state, and whether it won or
/// drew (plan player-hub D3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Update {
    pub account: Uuid,
    pub won: bool,
    pub drawn: bool,
    pub rating: i32,
    pub deviation: f64,
    pub volatility: f64,
    pub last_rated_at: DateTime<Utc>,
}

/// The writes for a finished match from `rate`'s results. Guests produce no
/// row (D3).
pub fn updates(sides: [Side; 2], rated: [Option<Rated>; 2]) -> Vec<Update> {
    sides
        .iter()
        .zip(rated)
        .filter_map(|(side, rated)| {
            let (account, r) = (side.account?, rated?);
            Some(Update {
                account,
                won: side.score == 1.0,
                drawn: side.score == 0.5,
                rating: r.rating,
                deviation: r.deviation,
                volatility: r.volatility,
                last_rated_at: r.last_rated_at,
            })
        })
        .collect()
}

/// A finished match as the match task hands it over (plan match-history
/// D2, D9, D10): white's and black's sides and display names, in that order,
/// and its duel records.
#[derive(Debug, Clone, PartialEq)]
pub struct FinishedMatch {
    pub result: GameResult,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
    pub sides: [Side; 2],
    pub names: [String; 2],
    /// Its decided duels, in the order they ended (plan duel-detail D9).
    pub duels: Vec<DuelRecord>,
    /// Its **Time control** (plan time-controls D13).
    pub time_control: TimeControl,
}

/// White's and black's history sides (plan match-history H1). `before[i]`
/// is `None` for a guest or an account whose progress row was missing, and
/// its history ratings stay `None` (D3); `after` is `rate`'s written rating
/// (so history and progress agree, plan glicko-ratings D8).
pub fn history_sides(
    sides: [Side; 2],
    names: [String; 2],
    before: [Option<i32>; 2],
    after: [Option<i32>; 2],
) -> [SideRecord; 2] {
    let [white_name, black_name] = names;
    let side = |i: usize, name: String| SideRecord {
        account: sides[i].account,
        name,
        rating_before: before[i],
        rating_after: before[i].and(after[i]),
    };
    [side(0, white_name), side(1, black_name)]
}

/// `sides` with every account not in `existing` turned into a guest (plan
/// account-settings D7): a player who deleted their account mid-match is
/// rated and recorded as a guest; scores are kept.
pub fn drop_deleted(sides: [Side; 2], existing: &std::collections::HashSet<Uuid>) -> [Side; 2] {
    sides.map(|s| Side {
        account: s.account.filter(|id| existing.contains(id)),
        ..s
    })
}

/// Record a finished match in PostgreSQL, in one transaction: both rows are
/// read `FOR UPDATE` (so concurrent matches of one account serialise), then
/// written back, then the match history row is inserted, then its duel rows
/// (plan match-history D3, duel-detail D5: history and progress are written
/// together or not at all). Errors are the caller's to log (D9).
pub async fn record_result(db: &sqlx::PgPool, done: FinishedMatch) -> sqlx::Result<()> {
    let sides = done.sides;
    if sides.iter().all(|s| s.account.is_none()) {
        return Ok(());
    }
    let mut tx = db.begin().await?;
    // Accounts deleted since the match began play on as guests; the rest are
    // locked so a concurrent deletion waits for this write (account-settings D7).
    let ids: Vec<Uuid> = sides.iter().filter_map(|s| s.account).collect();
    let existing: std::collections::HashSet<Uuid> =
        sqlx::query_scalar("SELECT id FROM accounts WHERE id = ANY($1) FOR KEY SHARE")
            .bind(&ids)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .collect();
    let sides = drop_deleted(sides, &existing);
    if sides.iter().all(|s| s.account.is_none()) {
        return tx.rollback().await;
    }
    // `None` for a guest or a missing progress row (match-history D3).
    let mut before: [Option<Stored>; 2] = [None; 2];
    // Lock rows in account-id order, not colour order: two matches between
    // the same accounts on swapped colours would otherwise deadlock.
    let mut order = [0, 1];
    order.sort_by_key(|&i| sides[i].account);
    for i in order {
        if let Some(id) = sides[i].account {
            let row: Option<(i32, f64, f64, Option<DateTime<Utc>>)> = sqlx::query_as(
                "SELECT rating, rating_deviation, volatility, last_rated_at \
                 FROM progress WHERE account_id = $1 FOR UPDATE",
            )
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
            before[i] = row.map(|(rating, deviation, volatility, last_rated_at)| Stored {
                rating,
                deviation,
                volatility,
                last_rated_at,
            });
        }
    }
    let rated = rate(sides, before, done.finished_at);
    for u in updates(sides, rated) {
        let written = sqlx::query(
            "UPDATE progress SET matches_played = matches_played + 1, \
             matches_won = matches_won + $2, matches_drawn = matches_drawn + $4, \
             rating = $3, rating_deviation = $5, volatility = $6, \
             last_rated_at = GREATEST(last_rated_at, $7) WHERE account_id = $1",
        )
        .bind(u.account)
        .bind(i32::from(u.won))
        .bind(u.rating)
        .bind(i32::from(u.drawn))
        .bind(u.deviation)
        .bind(u.volatility)
        .bind(u.last_rated_at)
        .execute(&mut *tx)
        .await?;
        if written.rows_affected() == 0 {
            tracing::error!(account = %u.account, "no progress row to update");
        }
    }
    let [white, black] = history_sides(
        sides,
        done.names,
        before.map(|s| s.map(|s| s.rating)),
        rated.map(|r| r.map(|r| r.rating)),
    );
    let (winner, reason) = result_columns(done.result);
    let match_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO matches (id, white_account, black_account, white_name, black_name, \
         white_rating_before, white_rating_after, black_rating_before, black_rating_after, \
         winner, reason, started_at, finished_at, time_control) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind(match_id)
    .bind(white.account)
    .bind(black.account)
    .bind(white.name)
    .bind(black.name)
    .bind(white.rating_before)
    .bind(white.rating_after)
    .bind(black.rating_before)
    .bind(black.rating_after)
    .bind(winner)
    .bind(reason)
    .bind(done.started_at)
    .bind(done.finished_at)
    .bind(done.time_control.to_string())
    .execute(&mut *tx)
    .await?;
    for (duel, seq) in done.duels.iter().zip(1_i16..) {
        let r = DuelRow::new(duel);
        sqlx::query(
            "INSERT INTO duels (match_id, seq, from_file, from_rank, to_file, to_rank, promotion, \
             arena, attacker_color, attacker_piece, defender_piece, winner, reason, duration_ms, \
             attacker_health, defender_health, attacker_shots, defender_shots, attacker_hits, \
             defender_hits) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, \
             $18, $19, $20)",
        )
        .bind(match_id)
        .bind(seq)
        .bind(r.from_file)
        .bind(r.from_rank)
        .bind(r.to_file)
        .bind(r.to_rank)
        .bind(r.promotion)
        .bind(r.arena)
        .bind(r.attacker_color)
        .bind(r.attacker_piece)
        .bind(r.defender_piece)
        .bind(r.winner)
        .bind(r.reason)
        .bind(r.duration_ms)
        .bind(r.attacker_health)
        .bind(r.defender_health)
        .bind(r.attacker_shots)
        .bind(r.defender_shots)
        .bind(r.attacker_hits)
        .bind(r.defender_hits)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::chess::ResultReason;

    fn neo() -> HashMap<Color, AccountIdentity> {
        HashMap::from([(
            Color::White,
            AccountIdentity {
                id: Uuid::from_u128(1),
                username: "neo".into(),
            },
        )])
    }

    fn at(day: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + day * 86_400, 0).unwrap()
    }

    fn stored(rating: i32, deviation: f64, last: Option<i64>) -> Stored {
        Stored {
            rating,
            deviation,
            volatility: 0.06,
            last_rated_at: last.map(at),
        }
    }

    fn account(id: u128, score: f64) -> Side {
        Side {
            account: Some(Uuid::from_u128(id)),
            score,
        }
    }

    const GUEST_SIDE: Side = Side {
        account: None,
        score: 0.0,
    };

    fn names() -> [String; 2] {
        ["neo".into(), "bob".into()]
    }

    #[test]
    fn a_win_scores_one_and_zero_and_a_draw_half_each() {
        let win = GameResult {
            winner: Some(Color::White),
            reason: ResultReason::Resignation,
        };
        let [w, b] = scores(win, &neo());
        assert_eq!((w.account, w.score), (Some(Uuid::from_u128(1)), 1.0));
        assert_eq!((b.account, b.score), (None, 0.0));
        let draw = GameResult {
            winner: None,
            reason: ResultReason::Stalemate,
        };
        let [w, b] = scores(draw, &neo());
        assert_eq!((w.score, b.score), (0.5, 0.5));
    }

    #[test]
    fn r1_only_accounts_are_rated_and_stamped() {
        let fresh = Stored::fresh();
        let [w, b] = rate([account(1, 1.0), GUEST_SIDE], [Some(fresh), None], at(0));
        let w = w.expect("the account is rated");
        assert!(b.is_none(), "a guest is never written");
        assert_eq!(w.last_rated_at, at(0));
        let want = rating::update(rating::FRESH, &[(rating::GUEST, 1.0)]);
        assert_eq!(w.rating, want.rating.round() as i32);
        assert!((w.deviation - want.deviation).abs() < 1e-9);
    }

    #[test]
    fn r2_an_inactive_account_moves_more() {
        let rested = rate(
            [account(1, 1.0), account(2, 0.0)],
            [
                Some(stored(1500, 60.0, Some(0))),
                Some(stored(1500, 60.0, Some(60))),
            ],
            at(60),
        );
        let today = rate(
            [account(1, 1.0), account(2, 0.0)],
            [
                Some(stored(1500, 60.0, Some(60))),
                Some(stored(1500, 60.0, Some(60))),
            ],
            at(60),
        );
        assert!(rested[0].unwrap().rating > today[0].unwrap().rating);
    }

    #[test]
    fn r3_history_after_ratings_are_the_written_ratings() {
        for (ws, bs) in [(1.0, 0.0), (0.0, 1.0), (0.5, 0.5)] {
            let sides = [account(1, ws), account(2, bs)];
            let before = [
                Some(stored(1250, 120.0, Some(0))),
                Some(stored(1180, 90.0, None)),
            ];
            let rated = rate(sides, before, at(3));
            let [w, b] = history_sides(
                sides,
                names(),
                before.map(|s| s.map(|s| s.rating)),
                rated.map(|r| r.map(|r| r.rating)),
            );
            assert_eq!(w.rating_after, Some(rated[0].unwrap().rating));
            assert_eq!(b.rating_after, Some(rated[1].unwrap().rating));
            assert_eq!((w.rating_before, b.rating_before), (Some(1250), Some(1180)));
        }
    }

    #[test]
    fn r4_a_rating_never_goes_below_zero() {
        // An unsure rating losing to an equal one drops ~170 points.
        let [w, _] = rate(
            [account(1, 0.0), account(2, 1.0)],
            [Some(stored(3, 350.0, None)), Some(stored(3, 30.0, None))],
            at(0),
        );
        assert_eq!(w.unwrap().rating, 0);
    }

    #[test]
    fn r5_an_inactive_opponent_counts_for_less() {
        // The opponent's widened deviation (years away: capped at 350) makes the
        // result tell less. (After 60 days the difference is under the integer
        // rounding: volatility 0.06 widens a deviation slowly.)
        let me = Some(stored(1500, 60.0, Some(2000)));
        let vs_rested = rate(
            [account(1, 1.0), account(2, 0.0)],
            [me, Some(stored(1500, 60.0, Some(0)))],
            at(2000),
        );
        let vs_active = rate(
            [account(1, 1.0), account(2, 0.0)],
            [me, Some(stored(1500, 60.0, Some(2000)))],
            at(2000),
        );
        assert!(vs_rested[0].unwrap().rating < vs_active[0].unwrap().rating);
    }

    #[test]
    fn r6_a_non_finite_update_keeps_that_side_as_it_was() {
        let before = [
            Some(stored(1300, 80.0, Some(2))),
            Some(stored(1200, 90.0, Some(2))),
        ];
        // White's update breaks (picked by its deviation, 80, never aged: rated today); black's is real.
        let broken = |p: rating::Glicko, r: &[(rating::Glicko, f64)]| {
            if p.deviation == 80.0 {
                rating::Glicko {
                    rating: f64::NAN,
                    ..p
                }
            } else {
                rating::update(p, r)
            }
        };
        let [w, b] = rate_with([account(1, 1.0), account(2, 0.0)], before, at(2), broken);
        let w = w.unwrap();
        assert_eq!((w.rating, w.deviation, w.volatility), (1300, 80.0, 0.06));
        assert_eq!(w.last_rated_at, at(2));
        assert!(b.unwrap().rating < 1200);
    }

    #[test]
    fn a2_provisional_is_judged_on_the_deviation_aged_to_now() {
        let settled = stored(1500, 80.0, Some(0));
        assert!(!provisional_now(&settled, at(0)));
        assert!(provisional_now(&settled, at(2 * 365)), "two years away");
        assert!(provisional_now(&Stored::fresh(), at(0)));
    }

    #[test]
    fn last_rated_at_never_moves_backwards() {
        let [w, _] = rate(
            [account(1, 1.0), GUEST_SIDE],
            [Some(stored(1200, 100.0, Some(5))), None],
            at(3),
        );
        assert_eq!(w.unwrap().last_rated_at, at(5));
    }

    #[test]
    fn guests_and_missing_rows_get_no_history_ratings() {
        let sides = [account(1, 1.0), GUEST_SIDE];
        let rated = rate(sides, [None, None], at(0));
        assert!(
            rated[0].is_some(),
            "a missing row is still rated (as a fresh account) and its write logged"
        );
        let [w, b] = history_sides(
            sides,
            names(),
            [None, None],
            rated.map(|r| r.map(|r| r.rating)),
        );
        assert_eq!((w.rating_before, w.rating_after), (None, None));
        assert_eq!(
            b,
            SideRecord {
                account: None,
                name: "bob".into(),
                rating_before: None,
                rating_after: None,
            }
        );
    }

    #[test]
    fn updates_carry_the_counters_and_the_new_values() {
        let sides = [account(1, 0.5), account(2, 0.5)];
        let rated = rate(sides, [Some(Stored::fresh()), Some(Stored::fresh())], at(0));
        let rows = updates(sides, rated);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|u| u.drawn && !u.won && u.rating == 1200));
        let sides = [account(1, 1.0), GUEST_SIDE];
        let rows = updates(sides, rate(sides, [Some(Stored::fresh()), None], at(0)));
        assert_eq!(rows.len(), 1);
        assert!(rows[0].won && rows[0].rating > 1200);
    }

    /// P1 (plan account-settings D7): a side whose account is gone becomes a guest.
    #[test]
    fn deleted_accounts_play_on_as_guests() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let sides = [
            Side {
                account: Some(a),
                score: 1.0,
            },
            Side {
                account: Some(b),
                score: 0.0,
            },
        ];
        let guest = |score| Side {
            account: None,
            score,
        };
        let exists = |ids: &[Uuid]| {
            ids.iter()
                .copied()
                .collect::<std::collections::HashSet<_>>()
        };
        assert_eq!(drop_deleted(sides, &exists(&[b])), [guest(1.0), sides[1]]);
        assert_eq!(drop_deleted(sides, &exists(&[a, b])), sides);
        assert_eq!(drop_deleted(sides, &exists(&[])), [guest(1.0), guest(0.0)]);
        let with_guest = [guest(0.5), sides[1]];
        assert_eq!(drop_deleted(with_guest, &exists(&[b])), with_guest);
    }
}
