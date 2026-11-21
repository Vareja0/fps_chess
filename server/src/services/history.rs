//! Match history (plan match-history): one row per finished match with at
//! least one account in it, and the account's-eye view the REST endpoint
//! returns. The row is written by `progress::record_result`, in the same
//! transaction as progress (D3).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Serialize;
use shared::chess::{Color, GameResult, ResultReason};
use uuid::Uuid;

/// One side of a recorded match (D2): its account (`None` = guest), the
/// display name it played under, and its rating before and after (`None`
/// for a guest, or an account whose progress row was missing, D3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideRecord {
    pub account: Option<Uuid>,
    pub name: String,
    pub rating_before: Option<i32>,
    pub rating_after: Option<i32>,
}

/// A recorded match, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchRecord {
    pub id: Uuid,
    pub white: SideRecord,
    pub black: SideRecord,
    pub result: GameResult,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
}

/// The match **Result** seen from one side (D7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayerResult {
    Win,
    Loss,
    Draw,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OpponentView {
    pub name: String,
    /// Whether the opponent played as an account (false for a guest, or an
    /// account deleted since, D11).
    pub account: bool,
}

/// One match from the caller's point of view (D7). Mirrored by hand in
/// `client/src/net/history.ts` (`HistoryEntry`, `parseHistory`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryEntry {
    pub id: Uuid,
    pub color: Color,
    pub opponent: OpponentView,
    pub result: PlayerResult,
    pub reason: ResultReason,
    pub rating_before: Option<i32>,
    pub rating_after: Option<i32>,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
}

/// `record` as `account` sees it; `None` if the account played neither
/// side (D13).
pub fn entry_for(account: Uuid, record: &MatchRecord) -> Option<HistoryEntry> {
    let (color, me, them) = if record.white.account == Some(account) {
        (Color::White, &record.white, &record.black)
    } else if record.black.account == Some(account) {
        (Color::Black, &record.black, &record.white)
    } else {
        return None;
    };
    let result = match record.result.winner {
        None => PlayerResult::Draw,
        Some(w) if w == color => PlayerResult::Win,
        Some(_) => PlayerResult::Loss,
    };
    Some(HistoryEntry {
        id: record.id,
        color,
        opponent: OpponentView {
            name: them.name.clone(),
            account: them.account.is_some(),
        },
        result,
        reason: record.result.reason,
        rating_before: me.rating_before,
        rating_after: me.rating_after,
        started_at: record.started_at,
        finished_at: record.finished_at,
    })
}

/// The `winner` and `reason` column text for `result` (D2): `winner` is
/// `white`, `black` or NULL for a draw; `reason` is the wire name.
pub fn result_columns(result: GameResult) -> (Option<&'static str>, &'static str) {
    let winner = result.winner.map(|w| match w {
        Color::White => "white",
        Color::Black => "black",
    });
    (winner, reason_text(result.reason))
}

/// Hand-written and exhaustive, so a new reason fails to compile here; a
/// test keeps it equal to the serde (wire) name.
fn reason_text(reason: ResultReason) -> &'static str {
    match reason {
        ResultReason::Checkmate => "checkmate",
        ResultReason::KingCapture => "king_capture",
        ResultReason::KingLostDuel => "king_lost_duel",
        ResultReason::Stalemate => "stalemate",
        ResultReason::ThreefoldRepetition => "threefold_repetition",
        ResultReason::FiftyMoveRule => "fifty_move_rule",
        ResultReason::BareKings => "bare_kings",
        ResultReason::OpponentLeft => "opponent_left",
        ResultReason::Resignation => "resignation",
        ResultReason::Timeout => "timeout",
        ResultReason::DrawAgreement => "draw_agreement",
    }
}

/// `result_columns` read back; `None` for text it never writes.
pub fn result_from_columns(winner: Option<&str>, reason: &str) -> Option<GameResult> {
    let winner = match winner {
        None => None,
        Some("white") => Some(Color::White),
        Some("black") => Some(Color::Black),
        Some(_) => return None,
    };
    // The inverse of `reason_text`; the round-trip test keeps them in step.
    let reason = match reason {
        "checkmate" => ResultReason::Checkmate,
        "king_capture" => ResultReason::KingCapture,
        "king_lost_duel" => ResultReason::KingLostDuel,
        "stalemate" => ResultReason::Stalemate,
        "threefold_repetition" => ResultReason::ThreefoldRepetition,
        "fifty_move_rule" => ResultReason::FiftyMoveRule,
        "bare_kings" => ResultReason::BareKings,
        "opponent_left" => ResultReason::OpponentLeft,
        "resignation" => ResultReason::Resignation,
        "timeout" => ResultReason::Timeout,
        "draw_agreement" => ResultReason::DrawAgreement,
        _ => return None,
    };
    Some(GameResult { winner, reason })
}

/// Most matches `GET /api/me/matches` returns by default, and at most (D5).
pub const DEFAULT_LIMIT: i64 = 20;
pub const MAX_LIMIT: i64 = 50;

/// The history store could not be read (PostgreSQL error, D6: a 503).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryUnavailable;

/// Reading match history behind a seam (D12): the PostgreSQL impl for the
/// server, the in-memory impl for endpoint tests. Writing is not here: it
/// happens in the progress transaction (D3).
#[async_trait]
pub trait MatchHistoryStore: Send + Sync {
    /// `account`'s newest `limit` matches, newest first by `finished_at`,
    /// then `id` descending (D5).
    async fn recent(
        &self,
        account: Uuid,
        limit: i64,
    ) -> Result<Vec<MatchRecord>, HistoryUnavailable>;
}

pub struct PgMatchHistoryStore {
    pool: sqlx::PgPool,
}

impl PgMatchHistoryStore {
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
}

/// One `matches` row as selected.
#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    white_account: Option<Uuid>,
    black_account: Option<Uuid>,
    white_name: String,
    black_name: String,
    white_rating_before: Option<i32>,
    white_rating_after: Option<i32>,
    black_rating_before: Option<i32>,
    black_rating_after: Option<i32>,
    winner: Option<String>,
    reason: String,
    started_at: DateTime<Utc>,
    finished_at: DateTime<Utc>,
}

impl Row {
    /// `None` for result text `result_columns` never writes.
    fn record(self) -> Option<MatchRecord> {
        let result = result_from_columns(self.winner.as_deref(), &self.reason)?;
        Some(MatchRecord {
            id: self.id,
            white: SideRecord {
                account: self.white_account,
                name: self.white_name,
                rating_before: self.white_rating_before,
                rating_after: self.white_rating_after,
            },
            black: SideRecord {
                account: self.black_account,
                name: self.black_name,
                rating_before: self.black_rating_before,
                rating_after: self.black_rating_after,
            },
            result,
            started_at: self.started_at,
            finished_at: self.finished_at,
        })
    }
}

#[async_trait]
impl MatchHistoryStore for PgMatchHistoryStore {
    async fn recent(
        &self,
        account: Uuid,
        limit: i64,
    ) -> Result<Vec<MatchRecord>, HistoryUnavailable> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT id, white_account, black_account, white_name, black_name, \
             white_rating_before, white_rating_after, black_rating_before, black_rating_after, \
             winner, reason, started_at, finished_at FROM matches \
             WHERE white_account = $1 OR black_account = $1 \
             ORDER BY finished_at DESC, id DESC LIMIT $2",
        )
        .bind(account)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "reading match history failed");
            HistoryUnavailable
        })?;
        // Skipped after the LIMIT, so a page may come back short; only rows
        // this code never writes are skipped.
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let id = row.id;
                let record = row.record();
                if record.is_none() {
                    tracing::warn!(%id, "match row with an unknown result, skipped");
                }
                record
            })
            .collect())
    }
}

/// In-memory `MatchHistoryStore` for tests: applies the same order and
/// limit as the SQL, or fails every read when `failing`.
#[cfg(test)]
pub struct MemoryMatchHistoryStore {
    pub records: Vec<MatchRecord>,
    pub failing: bool,
}

#[cfg(test)]
#[async_trait]
impl MatchHistoryStore for MemoryMatchHistoryStore {
    async fn recent(
        &self,
        account: Uuid,
        limit: i64,
    ) -> Result<Vec<MatchRecord>, HistoryUnavailable> {
        if self.failing {
            return Err(HistoryUnavailable);
        }
        let mut mine: Vec<MatchRecord> = self
            .records
            .iter()
            .filter(|r| r.white.account == Some(account) || r.black.account == Some(account))
            .cloned()
            .collect();
        mine.sort_by_key(|r| std::cmp::Reverse((r.finished_at, r.id)));
        mine.truncate(usize::try_from(limit).unwrap_or(0));
        Ok(mine)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    const NEO: Uuid = Uuid::from_u128(1);
    const TRINITY: Uuid = Uuid::from_u128(2);

    fn side(account: Option<Uuid>, name: &str, before: i32, after: i32) -> SideRecord {
        SideRecord {
            account,
            name: name.into(),
            rating_before: account.map(|_| before),
            rating_after: account.map(|_| after),
        }
    }

    /// Neo (white, 1200 → 1216) beats Trinity (black, 1200 → 1184) by checkmate.
    fn neo_beats_trinity() -> MatchRecord {
        MatchRecord {
            id: Uuid::from_u128(9),
            white: side(Some(NEO), "neo", 1200, 1216),
            black: side(Some(TRINITY), "trinity", 1200, 1184),
            result: GameResult {
                winner: Some(Color::White),
                reason: ResultReason::Checkmate,
            },
            started_at: Utc.with_ymd_and_hms(2026, 11, 21, 10, 0, 0).unwrap(),
            finished_at: Utc.with_ymd_and_hms(2026, 11, 21, 10, 12, 30).unwrap(),
        }
    }

    #[test]
    fn the_winner_sees_a_win_with_its_own_ratings() {
        let entry = entry_for(NEO, &neo_beats_trinity()).unwrap();
        assert_eq!(entry.color, Color::White);
        assert_eq!(entry.result, PlayerResult::Win);
        assert_eq!(
            entry.opponent,
            OpponentView {
                name: "trinity".into(),
                account: true,
            }
        );
        assert_eq!(
            (entry.rating_before, entry.rating_after),
            (Some(1200), Some(1216))
        );
        assert_eq!(entry.reason, ResultReason::Checkmate);
    }

    #[test]
    fn the_loser_on_black_sees_a_loss_with_its_own_ratings() {
        let entry = entry_for(TRINITY, &neo_beats_trinity()).unwrap();
        assert_eq!(entry.color, Color::Black);
        assert_eq!(entry.result, PlayerResult::Loss);
        assert_eq!(entry.opponent.name, "neo");
        assert_eq!(
            (entry.rating_before, entry.rating_after),
            (Some(1200), Some(1184))
        );
    }

    #[test]
    fn a_draw_is_a_draw_for_both_and_a_guest_opponent_is_not_an_account() {
        let mut record = neo_beats_trinity();
        record.result = GameResult {
            winner: None,
            reason: ResultReason::DrawAgreement,
        };
        record.black = side(None, "bob", 0, 0);
        let entry = entry_for(NEO, &record).unwrap();
        assert_eq!(entry.result, PlayerResult::Draw);
        assert_eq!(
            entry.opponent,
            OpponentView {
                name: "bob".into(),
                account: false,
            }
        );
    }

    #[test]
    fn missing_ratings_stay_null() {
        let mut record = neo_beats_trinity();
        record.white.rating_before = None;
        record.white.rating_after = None;
        let entry = entry_for(NEO, &record).unwrap();
        assert_eq!((entry.rating_before, entry.rating_after), (None, None));
    }

    #[test]
    fn an_account_on_neither_side_gets_nothing() {
        assert_eq!(entry_for(Uuid::from_u128(77), &neo_beats_trinity()), None);
    }

    #[test]
    fn an_entry_serialises_to_the_documented_shape() {
        let mut record = neo_beats_trinity();
        record.result.reason = ResultReason::KingLostDuel;
        let json = serde_json::to_value(entry_for(NEO, &record).unwrap()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "id": "00000000-0000-0000-0000-000000000009",
                "color": "white",
                "opponent": {"name": "trinity", "account": true},
                "result": "win",
                "reason": "king_lost_duel",
                "rating_before": 1200,
                "rating_after": 1216,
                "started_at": "2026-11-21T10:00:00Z",
                "finished_at": "2026-11-21T10:12:30Z",
            })
        );
    }

    const ALL_REASONS: [ResultReason; 11] = [
        ResultReason::Checkmate,
        ResultReason::KingCapture,
        ResultReason::KingLostDuel,
        ResultReason::Stalemate,
        ResultReason::ThreefoldRepetition,
        ResultReason::FiftyMoveRule,
        ResultReason::BareKings,
        ResultReason::OpponentLeft,
        ResultReason::Resignation,
        ResultReason::Timeout,
        ResultReason::DrawAgreement,
    ];

    #[test]
    fn reason_text_is_the_wire_name() {
        for reason in ALL_REASONS {
            let result = GameResult {
                winner: None,
                reason,
            };
            let wire = serde_json::to_value(reason).unwrap();
            assert_eq!(result_columns(result).1, wire.as_str().unwrap());
        }
    }

    #[test]
    fn every_result_round_trips_through_its_columns() {
        for reason in ALL_REASONS {
            for winner in [Some(Color::White), Some(Color::Black), None] {
                let result = GameResult { winner, reason };
                let (w, r) = result_columns(result);
                assert_eq!(result_from_columns(w, r), Some(result));
            }
        }
        assert_eq!(
            result_columns(GameResult {
                winner: Some(Color::Black),
                reason: ResultReason::Timeout,
            }),
            (Some("black"), "timeout")
        );
    }

    #[test]
    fn unknown_column_text_reads_as_nothing() {
        assert_eq!(result_from_columns(Some("red"), "checkmate"), None);
        assert_eq!(result_from_columns(None, "nope"), None);
    }
}
