//! Progress after a match (plan accounts D4, D13): matches played, wins and
//! a placeholder Elo rating (K = 32; a better algorithm is #30). Guests
//! count as 1200 and are never written.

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
};

/// Elo K-factor (D4).
const K: f64 = 32.0;
/// The rating a guest counts as, and a fresh account's (`progress` default).
pub const GUEST_RATING: i32 = 1200;

/// New ratings after a game where side A scored `score_a` (1 win, 0.5 draw,
/// 0 loss). Rounded half away from zero, clamped at 0 (D4).
pub fn elo(rating_a: i32, rating_b: i32, score_a: f64) -> (i32, i32) {
    let expected_a = 1.0 / (1.0 + 10f64.powf(f64::from(rating_b - rating_a) / 400.0));
    let delta = K * (score_a - expected_a);
    let a = (f64::from(rating_a) + delta).round().max(0.0) as i32;
    let b = (f64::from(rating_b) - delta).round().max(0.0) as i32;
    (a, b)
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

/// A row to write: an account's new rating, and whether it won or drew
/// (plan player-hub D3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Update {
    pub account: Uuid,
    pub won: bool,
    pub drawn: bool,
    pub rating: i32,
}

/// The writes for a finished match given both sides' current ratings
/// (`GUEST_RATING` for a guest). Guests produce no row (D3).
pub fn updates(sides: [Side; 2], ratings: [i32; 2]) -> Vec<Update> {
    let (white, black) = elo(ratings[0], ratings[1], sides[0].score);
    sides
        .iter()
        .zip([white, black])
        .filter_map(|(side, rating)| {
            side.account.map(|account| Update {
                account,
                won: side.score == 1.0,
                drawn: side.score == 0.5,
                rating,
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
/// is `None` for a guest or an account whose progress row was missing; Elo
/// counts it as `GUEST_RATING`, and its history ratings stay `None` (D3).
pub fn history_sides(
    sides: [Side; 2],
    names: [String; 2],
    before: [Option<i32>; 2],
) -> [SideRecord; 2] {
    let counted = before.map(|r| r.unwrap_or(GUEST_RATING));
    let (white, black) = elo(counted[0], counted[1], sides[0].score);
    let [white_name, black_name] = names;
    let side = |i: usize, name: String, after: i32| SideRecord {
        account: sides[i].account,
        name,
        rating_before: before[i],
        rating_after: before[i].map(|_| after),
    };
    [side(0, white_name, white), side(1, black_name, black)]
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
    // `None` for a guest or a missing progress row (match-history D3).
    let mut before = [None; 2];
    // Lock rows in account-id order, not colour order: two matches between
    // the same accounts on swapped colours would otherwise deadlock.
    let mut order = [0, 1];
    order.sort_by_key(|&i| sides[i].account);
    for i in order {
        if let Some(id) = sides[i].account {
            let row: Option<(i32,)> =
                sqlx::query_as("SELECT rating FROM progress WHERE account_id = $1 FOR UPDATE")
                    .bind(id)
                    .fetch_optional(&mut *tx)
                    .await?;
            before[i] = row.map(|(r,)| r);
        }
    }
    for u in updates(sides, before.map(|r| r.unwrap_or(GUEST_RATING))) {
        let written = sqlx::query(
            "UPDATE progress SET matches_played = matches_played + 1, \
             matches_won = matches_won + $2, matches_drawn = matches_drawn + $4, \
             rating = $3 WHERE account_id = $1",
        )
        .bind(u.account)
        .bind(i32::from(u.won))
        .bind(u.rating)
        .bind(i32::from(u.drawn))
        .execute(&mut *tx)
        .await?;
        if written.rows_affected() == 0 {
            tracing::error!(account = %u.account, "no progress row to update");
        }
    }
    let [white, black] = history_sides(sides, done.names, before);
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

    #[test]
    fn elo_moves_ratings_by_the_k_factor() {
        assert_eq!(elo(1200, 1200, 1.0), (1216, 1184));
        assert_eq!(elo(1200, 1200, 0.5), (1200, 1200));
        // Expected 0.523 for the stronger side: 1216 - 16.74 -> 1199.26 -> 1199.
        assert_eq!(elo(1216, 1200, 0.0), (1199, 1217));
    }

    #[test]
    fn elo_never_goes_below_zero() {
        assert_eq!(elo(0, 1200, 0.0).0, 0);
        assert_eq!(elo(5, 5, 0.0), (0, 21));
    }

    fn neo() -> HashMap<Color, AccountIdentity> {
        HashMap::from([(
            Color::White,
            AccountIdentity {
                id: Uuid::from_u128(1),
                username: "neo".into(),
            },
        )])
    }

    #[test]
    fn a_win_scores_one_and_zero_and_a_draw_half_each() {
        let win = GameResult {
            winner: Some(Color::Black),
            reason: ResultReason::Checkmate,
        };
        let [w, b] = scores(win, &neo());
        assert_eq!((w.score, b.score), (0.0, 1.0));
        assert_eq!((w.account, b.account), (Some(Uuid::from_u128(1)), None));

        let draw = GameResult {
            winner: None,
            reason: ResultReason::Stalemate,
        };
        let [w, b] = scores(draw, &neo());
        assert_eq!((w.score, b.score), (0.5, 0.5));
    }

    #[test]
    fn guests_get_no_row_and_count_as_1200() {
        let win = GameResult {
            winner: Some(Color::White),
            reason: ResultReason::Resignation,
        };
        let rows = updates(scores(win, &neo()), [GUEST_RATING; 2]);
        assert_eq!(
            rows,
            vec![Update {
                account: Uuid::from_u128(1),
                won: true,
                drawn: false,
                rating: 1216,
            }]
        );
        let guests = scores(win, &HashMap::new());
        assert!(updates(guests, [GUEST_RATING; 2]).is_empty());
    }

    #[test]
    fn both_accounts_get_a_row() {
        let both = [
            Side {
                account: Some(Uuid::from_u128(1)),
                score: 0.5,
            },
            Side {
                account: Some(Uuid::from_u128(2)),
                score: 0.5,
            },
        ];
        let rows = updates(both, [1300, 1100]);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|u| !u.won));
        // The stronger side loses rating on a draw.
        assert_eq!((rows[0].rating, rows[1].rating), (1292, 1108));
    }

    #[test]
    fn a_draw_counts_as_drawn_for_both_and_a_win_for_neither() {
        let rows = updates([account(1, 0.5), account(2, 0.5)], [1200, 1200]);
        assert!(rows.iter().all(|u| u.drawn && !u.won));
        let rows = updates([account(1, 1.0), account(2, 0.0)], [1200, 1200]);
        assert_eq!(
            rows.iter().map(|u| (u.won, u.drawn)).collect::<Vec<_>>(),
            vec![(true, false), (false, false)]
        );
    }

    fn account(id: u128, score: f64) -> Side {
        Side {
            account: Some(Uuid::from_u128(id)),
            score,
        }
    }

    fn names() -> [String; 2] {
        ["neo".into(), "bob".into()]
    }

    #[test]
    fn a_guest_side_has_a_name_and_no_ratings() {
        let guest = Side {
            account: None,
            score: 0.0,
        };
        let [white, black] = history_sides([account(1, 1.0), guest], names(), [Some(1200), None]);
        assert_eq!(
            white,
            SideRecord {
                account: Some(Uuid::from_u128(1)),
                name: "neo".into(),
                rating_before: Some(1200),
                rating_after: Some(1216),
            }
        );
        assert_eq!(
            black,
            SideRecord {
                account: None,
                name: "bob".into(),
                rating_before: None,
                rating_after: None,
            }
        );
    }

    #[test]
    fn two_accounts_record_both_ratings() {
        let [w, b] = history_sides(
            [account(1, 0.5), account(2, 0.5)],
            names(),
            [Some(1300), Some(1100)],
        );
        assert_eq!((w.rating_before, w.rating_after), (Some(1300), Some(1292)));
        assert_eq!((b.rating_before, b.rating_after), (Some(1100), Some(1108)));
        let [w, b] = history_sides(
            [account(1, 0.5), account(2, 0.5)],
            names(),
            [Some(1200), Some(1200)],
        );
        assert_eq!((w.rating_after, b.rating_after), (Some(1200), Some(1200)));
    }

    #[test]
    fn a_missing_progress_row_records_no_ratings_but_counts_as_1200() {
        let [w, b] = history_sides(
            [account(1, 1.0), account(2, 0.0)],
            names(),
            [None, Some(1200)],
        );
        assert_eq!((w.rating_before, w.rating_after), (None, None));
        assert_eq!((b.rating_before, b.rating_after), (Some(1200), Some(1184)));
        let guest = Side {
            account: None,
            score: 0.0,
        };
        let [w, b] = history_sides([account(1, 1.0), guest], names(), [None, None]);
        assert_eq!((w.rating_before, w.rating_after), (None, None));
        assert_eq!((b.rating_before, b.rating_after), (None, None));
    }

    #[test]
    fn history_ratings_match_the_progress_writes() {
        let sides = [account(1, 1.0), account(2, 0.0)];
        let before = [Some(1250), Some(1180)];
        let records = history_sides(sides, names(), before);
        for update in updates(sides, before.map(|r| r.unwrap_or(GUEST_RATING))) {
            let record = records
                .iter()
                .find(|r| r.account == Some(update.account))
                .unwrap();
            assert_eq!(record.rating_after, Some(update.rating));
        }
    }
}
