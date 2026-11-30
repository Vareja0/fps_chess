//! Match history (plan match-history): one row per finished match with at
//! least one account in it, and the account's-eye view the REST endpoint
//! returns. The row is written by `progress::record_result`, in the same
//! transaction as progress (D3).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Serialize;
use shared::{
    chess::{ChessMove, Color, GameResult, Piece, PieceKind, ResultReason, Square},
    protocol::{DuelEndReason, DuelRole},
    DUEL_HEALTH,
};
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
    /// Its **Time control** id as stored (`"3+2"`); plain text, so a dropped
    /// preset never hides a match (plan time-controls D13).
    pub time_control: String,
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
    pub time_control: String,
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
        time_control: record.time_control.clone(),
    })
}

/// The `winner` and `reason` column text for `result` (D2): `winner` is
/// `white`, `black` or NULL for a draw; `reason` is the wire name.
pub fn result_columns(result: GameResult) -> (Option<&'static str>, &'static str) {
    (result.winner.map(color_text), reason_text(result.reason))
}

fn color_text(color: Color) -> &'static str {
    match color {
        Color::White => "white",
        Color::Black => "black",
    }
}

fn color_from_text(text: &str) -> Option<Color> {
    match text {
        "white" => Some(Color::White),
        "black" => Some(Color::Black),
        _ => None,
    }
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
        Some(text) => Some(color_from_text(text)?),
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

/// One duelist's part in a recorded duel: its final health, shots and hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DuelistRecord {
    pub health: u32,
    pub shots: u32,
    pub hits: u32,
}

/// A **Duel record** as stored (plan duel-detail D1, D10): `duelists` is
/// attacker then defender.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuelRecord {
    pub mv: ChessMove,
    pub arena: String,
    pub attacker: Piece,
    pub defender: PieceKind,
    pub winner: DuelRole,
    pub reason: DuelEndReason,
    pub duration_ms: u32,
    pub duelists: [DuelistRecord; 2],
}

/// One duelist of a duel as the caller reads it (D4): `damage` is the
/// health the other duelist lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DuelistView {
    pub piece: PieceKind,
    pub health: u32,
    pub shots: u32,
    pub hits: u32,
    pub damage: u32,
}

/// One duel from the caller's side (D4); `order` 1 is the first decided duel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DuelView {
    pub order: u32,
    #[serde(rename = "move")]
    pub mv: ChessMove,
    pub arena: String,
    pub role: DuelRole,
    pub won: bool,
    pub reason: DuelEndReason,
    pub duration_ms: u32,
    pub you: DuelistView,
    pub opponent: DuelistView,
}

/// One match with its duels, from the caller's side (D3): the history entry
/// fields, flat, plus `duels`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MatchDetail {
    #[serde(flatten)]
    pub entry: HistoryEntry,
    pub duels: Vec<DuelView>,
}

/// `record` and its `duels` as `account` sees them; `None` if the account
/// played neither side.
pub fn detail_for(
    account: Uuid,
    record: &MatchRecord,
    duels: &[DuelRecord],
) -> Option<MatchDetail> {
    let entry = entry_for(account, record)?;
    let duels = duels
        .iter()
        .zip(1..)
        .map(|(duel, order)| duel_view(entry.color, order, duel))
        .collect();
    Some(MatchDetail { entry, duels })
}

fn duel_view(color: Color, order: u32, duel: &DuelRecord) -> DuelView {
    let role = if duel.attacker.color == color {
        DuelRole::Attacker
    } else {
        DuelRole::Defender
    };
    let pieces = [duel.attacker.kind, duel.defender];
    let side = |i: usize| {
        let d = duel.duelists[i];
        DuelistView {
            piece: pieces[i],
            health: d.health,
            shots: d.shots,
            hits: d.hits,
            damage: DUEL_HEALTH.saturating_sub(duel.duelists[1 - i].health),
        }
    };
    let me = role.index();
    DuelView {
        order,
        mv: duel.mv,
        arena: duel.arena.clone(),
        role,
        won: duel.winner == role,
        reason: duel.reason,
        duration_ms: duel.duration_ms,
        you: side(me),
        opponent: side(1 - me),
    }
}

/// One `duels` row (D5, D12), without its match id: built from a record to
/// write it, read back into one with checked conversions.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct DuelRow {
    pub from_file: i16,
    pub from_rank: i16,
    pub to_file: i16,
    pub to_rank: i16,
    pub promotion: Option<String>,
    pub arena: String,
    pub attacker_color: String,
    pub attacker_piece: String,
    pub defender_piece: String,
    pub winner: String,
    pub reason: String,
    pub duration_ms: i32,
    pub attacker_health: i32,
    pub defender_health: i32,
    pub attacker_shots: i32,
    pub defender_shots: i32,
    pub attacker_hits: i32,
    pub defender_hits: i32,
}

/// A count as an `INTEGER`. Saturating, unlike the checked reads in
/// `record`: no health, count or duration comes near `i32::MAX` (a duel lasts
/// at most 60 s), so it never triggers, and a write must not fail on it.
fn int(n: u32) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

impl DuelRow {
    pub fn new(duel: &DuelRecord) -> Self {
        let [a, d] = duel.duelists;
        DuelRow {
            from_file: duel.mv.from.file.into(),
            from_rank: duel.mv.from.rank.into(),
            to_file: duel.mv.to.file.into(),
            to_rank: duel.mv.to.rank.into(),
            promotion: duel.mv.promotion.map(|k| piece_text(k).to_string()),
            arena: duel.arena.clone(),
            attacker_color: color_text(duel.attacker.color).into(),
            attacker_piece: piece_text(duel.attacker.kind).into(),
            defender_piece: piece_text(duel.defender).into(),
            winner: role_text(duel.winner).into(),
            reason: end_reason_text(duel.reason).into(),
            duration_ms: int(duel.duration_ms),
            attacker_health: int(a.health),
            defender_health: int(d.health),
            attacker_shots: int(a.shots),
            defender_shots: int(d.shots),
            attacker_hits: int(a.hits),
            defender_hits: int(d.hits),
        }
    }

    /// `None` for text or numbers `new` never writes.
    pub fn record(self) -> Option<DuelRecord> {
        let square =
            |file: i16, rank: i16| Square::new(u8::try_from(file).ok()?, u8::try_from(rank).ok()?);
        let count = |n: i32| u32::try_from(n).ok();
        let promotion = match self.promotion {
            None => None,
            Some(text) => Some(piece_from_text(&text)?),
        };
        Some(DuelRecord {
            mv: ChessMove {
                from: square(self.from_file, self.from_rank)?,
                to: square(self.to_file, self.to_rank)?,
                promotion,
            },
            arena: self.arena,
            attacker: Piece {
                color: color_from_text(&self.attacker_color)?,
                kind: piece_from_text(&self.attacker_piece)?,
            },
            defender: piece_from_text(&self.defender_piece)?,
            winner: role_from_text(&self.winner)?,
            reason: end_reason_from_text(&self.reason)?,
            duration_ms: count(self.duration_ms)?,
            duelists: [
                DuelistRecord {
                    health: count(self.attacker_health)?,
                    shots: count(self.attacker_shots)?,
                    hits: count(self.attacker_hits)?,
                },
                DuelistRecord {
                    health: count(self.defender_health)?,
                    shots: count(self.defender_shots)?,
                    hits: count(self.defender_hits)?,
                },
            ],
        })
    }
}

// Column text tables: hand-written and exhaustive, so a new variant fails to
// compile here; the round-trip test keeps them equal to the wire names.

fn piece_text(kind: PieceKind) -> &'static str {
    match kind {
        PieceKind::Pawn => "pawn",
        PieceKind::Knight => "knight",
        PieceKind::Bishop => "bishop",
        PieceKind::Rook => "rook",
        PieceKind::Queen => "queen",
        PieceKind::King => "king",
    }
}

fn piece_from_text(text: &str) -> Option<PieceKind> {
    Some(match text {
        "pawn" => PieceKind::Pawn,
        "knight" => PieceKind::Knight,
        "bishop" => PieceKind::Bishop,
        "rook" => PieceKind::Rook,
        "queen" => PieceKind::Queen,
        "king" => PieceKind::King,
        _ => return None,
    })
}

fn role_text(role: DuelRole) -> &'static str {
    match role {
        DuelRole::Attacker => "attacker",
        DuelRole::Defender => "defender",
    }
}

fn role_from_text(text: &str) -> Option<DuelRole> {
    match text {
        "attacker" => Some(DuelRole::Attacker),
        "defender" => Some(DuelRole::Defender),
        _ => None,
    }
}

fn end_reason_text(reason: DuelEndReason) -> &'static str {
    match reason {
        DuelEndReason::Eliminated => "eliminated",
        DuelEndReason::Timeout => "timeout",
        DuelEndReason::Abandoned => "abandoned",
    }
}

fn end_reason_from_text(text: &str) -> Option<DuelEndReason> {
    match text {
        "eliminated" => Some(DuelEndReason::Eliminated),
        "timeout" => Some(DuelEndReason::Timeout),
        "abandoned" => Some(DuelEndReason::Abandoned),
        _ => None,
    }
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

    /// Match `id` and its duel records in order, if `account` played one
    /// side of it; `None` otherwise (plan duel-detail D11).
    async fn detail(
        &self,
        account: Uuid,
        id: Uuid,
    ) -> Result<Option<(MatchRecord, Vec<DuelRecord>)>, HistoryUnavailable>;
}

pub struct PgMatchHistoryStore {
    pool: sqlx::PgPool,
    /// Counts every PostgreSQL error (plan observability D4).
    metrics: crate::metrics::Metrics,
}

impl PgMatchHistoryStore {
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self {
            pool,
            metrics: Default::default(),
        }
    }

    /// Count PostgreSQL errors in `metrics`.
    pub fn metered(mut self, metrics: crate::metrics::Metrics) -> Self {
        self.metrics = metrics;
        self
    }

    /// A failed read: logged and counted.
    fn unavailable(&self, e: sqlx::Error) -> HistoryUnavailable {
        self.metrics.postgres_failed();
        unavailable(e)
    }
}

const MATCH_COLUMNS: &str = "id, white_account, black_account, white_name, black_name, \
     white_rating_before, white_rating_after, black_rating_before, black_rating_after, \
     winner, reason, started_at, finished_at, time_control";

fn unavailable(e: sqlx::Error) -> HistoryUnavailable {
    tracing::error!(error = %e, "reading match history failed");
    HistoryUnavailable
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
    time_control: String,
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
            time_control: self.time_control,
        })
    }
}

#[async_trait]
impl MatchHistoryStore for PgMatchHistoryStore {
    async fn detail(
        &self,
        account: Uuid,
        id: Uuid,
    ) -> Result<Option<(MatchRecord, Vec<DuelRecord>)>, HistoryUnavailable> {
        let row: Option<Row> = sqlx::query_as(&format!(
            "SELECT {MATCH_COLUMNS} FROM matches \
             WHERE id = $1 AND (white_account = $2 OR black_account = $2)"
        ))
        .bind(id)
        .bind(account)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| self.unavailable(e))?;
        let Some(record) = row.and_then(|row| {
            let record = row.record();
            if record.is_none() {
                tracing::warn!(%id, "match row with an unknown result, skipped");
            }
            record
        }) else {
            return Ok(None);
        };
        let rows: Vec<DuelRow> = sqlx::query_as(
            "SELECT from_file, from_rank, to_file, to_rank, promotion, arena, attacker_color, \
             attacker_piece, defender_piece, winner, reason, duration_ms, attacker_health, \
             defender_health, attacker_shots, defender_shots, attacker_hits, defender_hits \
             FROM duels WHERE match_id = $1 ORDER BY seq",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| self.unavailable(e))?;
        let duels = rows
            .into_iter()
            .filter_map(|row| {
                let duel = row.record();
                if duel.is_none() {
                    tracing::warn!(%id, "duel row with unknown text or numbers, skipped");
                }
                duel
            })
            .collect();
        Ok(Some((record, duels)))
    }

    async fn recent(
        &self,
        account: Uuid,
        limit: i64,
    ) -> Result<Vec<MatchRecord>, HistoryUnavailable> {
        let rows: Vec<Row> = sqlx::query_as(&format!(
            "SELECT {MATCH_COLUMNS} FROM matches \
             WHERE white_account = $1 OR black_account = $1 \
             ORDER BY finished_at DESC, id DESC LIMIT $2"
        ))
        .bind(account)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| self.unavailable(e))?;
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
    /// Duel records by match id; a match missing here has none.
    pub duels: std::collections::HashMap<Uuid, Vec<DuelRecord>>,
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

    async fn detail(
        &self,
        account: Uuid,
        id: Uuid,
    ) -> Result<Option<(MatchRecord, Vec<DuelRecord>)>, HistoryUnavailable> {
        if self.failing {
            return Err(HistoryUnavailable);
        }
        let record = self.records.iter().find(|r| {
            r.id == id && (r.white.account == Some(account) || r.black.account == Some(account))
        });
        Ok(record.map(|r| (r.clone(), self.duels.get(&id).cloned().unwrap_or_default())))
    }
}

/// Duel records shared by the tests here and in `progress` (plan postgres-ci-tests).
#[cfg(test)]
pub mod fixtures {
    use super::*;

    fn sq(file: u8, rank: u8) -> Square {
        Square::new(file, rank).unwrap()
    }

    /// Neo's white rook takes on a7 and wins: 12 shots, 7 hits, ends on 64.
    pub fn rook_takes_pawn() -> DuelRecord {
        DuelRecord {
            mv: ChessMove {
                from: sq(0, 0),
                to: sq(0, 6),
                promotion: None,
            },
            arena: "crypt".into(),
            attacker: Piece {
                color: Color::White,
                kind: PieceKind::Rook,
            },
            defender: PieceKind::Pawn,
            winner: DuelRole::Attacker,
            reason: DuelEndReason::Eliminated,
            duration_ms: 23_450,
            duelists: [
                DuelistRecord {
                    health: 64,
                    shots: 12,
                    hits: 7,
                },
                DuelistRecord {
                    health: 0,
                    shots: 9,
                    hits: 3,
                },
            ],
        }
    }

    /// Trinity's black queen takes Neo's knight on b6; time runs out at
    /// 40 vs 70: the defender (Neo) wins.
    pub fn queen_fails_on_knight() -> DuelRecord {
        DuelRecord {
            mv: ChessMove {
                from: sq(3, 7),
                to: sq(1, 5),
                promotion: None,
            },
            arena: "courtyard".into(),
            attacker: Piece {
                color: Color::Black,
                kind: PieceKind::Queen,
            },
            defender: PieceKind::Knight,
            winner: DuelRole::Defender,
            reason: DuelEndReason::Timeout,
            duration_ms: 60_000,
            duelists: [
                DuelistRecord {
                    health: 40,
                    shots: 30,
                    hits: 10,
                },
                DuelistRecord {
                    health: 70,
                    shots: 16,
                    hits: 12,
                },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{queen_fails_on_knight, rook_takes_pawn};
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
            time_control: "3+2".into(),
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
                "time_control": "3+2",
            })
        );
    }

    /// A stored control that is no preset (any more) is kept as is, never
    /// skipped (plan time-controls D13).
    #[test]
    fn a_row_keeps_whatever_time_control_it_stored() {
        let record = neo_beats_trinity();
        let row = Row {
            id: record.id,
            white_account: Some(NEO),
            black_account: Some(TRINITY),
            white_name: "neo".into(),
            black_name: "trinity".into(),
            white_rating_before: Some(1200),
            white_rating_after: Some(1216),
            black_rating_before: Some(1200),
            black_rating_after: Some(1184),
            winner: Some("white".into()),
            reason: "checkmate".into(),
            started_at: record.started_at,
            finished_at: record.finished_at,
            time_control: "4+0".into(),
        };
        assert_eq!(row.record().unwrap().time_control, "4+0");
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

    fn duels() -> Vec<DuelRecord> {
        vec![rook_takes_pawn(), queen_fails_on_knight()]
    }

    #[test]
    fn the_attacker_sees_its_own_side_of_a_duel_it_won() {
        let detail = detail_for(NEO, &neo_beats_trinity(), &duels()).unwrap();
        let first = &detail.duels[0];
        assert_eq!(
            (first.order, first.role, first.won),
            (1, DuelRole::Attacker, true)
        );
        assert_eq!(
            first.you,
            DuelistView {
                piece: PieceKind::Rook,
                health: 64,
                shots: 12,
                hits: 7,
                damage: 100,
            }
        );
        assert_eq!(
            first.opponent,
            DuelistView {
                piece: PieceKind::Pawn,
                health: 0,
                shots: 9,
                hits: 3,
                damage: 36,
            }
        );
        let second = &detail.duels[1];
        assert_eq!(
            (second.order, second.role, second.won),
            (2, DuelRole::Defender, true)
        );
        assert_eq!(
            (second.you.piece, second.you.damage),
            (PieceKind::Knight, 60)
        );
        assert_eq!(
            (second.opponent.piece, second.opponent.damage),
            (PieceKind::Queen, 30)
        );
    }

    #[test]
    fn the_other_duelist_sees_the_same_duels_mirrored() {
        let detail = detail_for(TRINITY, &neo_beats_trinity(), &duels()).unwrap();
        let first = &detail.duels[0];
        assert_eq!((first.role, first.won), (DuelRole::Defender, false));
        assert_eq!(
            (first.you.piece, first.you.shots, first.you.hits),
            (PieceKind::Pawn, 9, 3)
        );
        assert_eq!(first.opponent.piece, PieceKind::Rook);
        let second = &detail.duels[1];
        assert_eq!((second.role, second.won), (DuelRole::Attacker, false));
        assert_eq!((second.you.health, second.opponent.health), (40, 70));
        assert_eq!(
            detail.entry,
            entry_for(TRINITY, &neo_beats_trinity()).unwrap()
        );
    }

    #[test]
    fn no_detail_for_an_account_on_neither_side() {
        assert_eq!(
            detail_for(Uuid::from_u128(77), &neo_beats_trinity(), &duels()),
            None
        );
    }

    #[test]
    fn a_detail_serialises_to_the_documented_shape() {
        let mut duel = rook_takes_pawn();
        duel.mv.promotion = Some(PieceKind::Queen);
        let json =
            serde_json::to_value(detail_for(NEO, &neo_beats_trinity(), &[duel]).unwrap()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "id": "00000000-0000-0000-0000-000000000009",
                "color": "white",
                "opponent": {"name": "trinity", "account": true},
                "result": "win",
                "reason": "checkmate",
                "rating_before": 1200,
                "rating_after": 1216,
                "started_at": "2026-11-21T10:00:00Z",
                "finished_at": "2026-11-21T10:12:30Z",
                "time_control": "3+2",
                "duels": [{
                    "order": 1,
                    "move": {
                        "from": {"file": 0, "rank": 0},
                        "to": {"file": 0, "rank": 6},
                        "promotion": "queen",
                    },
                    "arena": "crypt",
                    "role": "attacker",
                    "won": true,
                    "reason": "eliminated",
                    "duration_ms": 23450,
                    "you": {"piece": "rook", "health": 64, "shots": 12, "hits": 7, "damage": 100},
                    "opponent": {"piece": "pawn", "health": 0, "shots": 9, "hits": 3, "damage": 36},
                }],
            })
        );
    }

    const KINDS: [PieceKind; 6] = [
        PieceKind::Pawn,
        PieceKind::Knight,
        PieceKind::Bishop,
        PieceKind::Rook,
        PieceKind::Queen,
        PieceKind::King,
    ];

    #[test]
    fn every_duel_round_trips_through_its_row() {
        let mut all = Vec::new();
        for kind in KINDS {
            for color in [Color::White, Color::Black] {
                for winner in [DuelRole::Attacker, DuelRole::Defender] {
                    for reason in [
                        DuelEndReason::Eliminated,
                        DuelEndReason::Timeout,
                        DuelEndReason::Abandoned,
                    ] {
                        let mut d = rook_takes_pawn();
                        d.attacker = Piece { color, kind };
                        d.defender = kind;
                        d.mv.promotion = Some(kind);
                        d.winner = winner;
                        d.reason = reason;
                        all.push(d);
                    }
                }
            }
        }
        all.push(rook_takes_pawn());
        all.push(queen_fails_on_knight());
        for (i, duel) in all.into_iter().enumerate() {
            let row = DuelRow::new(&duel);
            assert_eq!(row.clone().record(), Some(duel.clone()), "{row:?}");
            // Column text is the wire name.
            let wire = |v: serde_json::Value| v.as_str().unwrap().to_string();
            assert_eq!(
                row.attacker_piece,
                wire(serde_json::json!(duel.attacker.kind)),
                "{i}"
            );
            assert_eq!(
                row.attacker_color,
                wire(serde_json::json!(duel.attacker.color))
            );
            assert_eq!(row.winner, wire(serde_json::json!(duel.winner)));
            assert_eq!(row.reason, wire(serde_json::json!(duel.reason)));
        }
    }

    #[test]
    fn a_duel_row_with_text_or_numbers_it_never_writes_reads_as_nothing() {
        let good = DuelRow::new(&rook_takes_pawn());
        let bad: [fn(&mut DuelRow); 9] = [
            |r| r.attacker_piece = "dragon".into(),
            |r| r.defender_piece = "Pawn".into(),
            |r| r.promotion = Some("".into()),
            |r| r.attacker_color = "red".into(),
            |r| r.winner = "both".into(),
            |r| r.reason = "nope".into(),
            |r| r.to_rank = 8,
            |r| r.from_file = -1,
            |r| r.defender_hits = -3,
        ];
        for (i, spoil) in bad.iter().enumerate() {
            let mut row = good.clone();
            spoil(&mut row);
            assert_eq!(row.record(), None, "case {i}");
        }
    }

    /// The Pg store reads back what `record_result` wrote (plan
    /// postgres-ci-tests R1, R2).
    mod pg {
        use super::*;
        use crate::{
            services::progress::{record_result, FinishedMatch, Side},
            storage::test_db::{when, TestDb},
        };
        use shared::time_control::TimeControl;

        async fn account(db: &TestDb, name: &str) -> Uuid {
            db.account(name).await
        }

        async fn rating(db: &TestDb, id: Uuid) -> i32 {
            sqlx::query_scalar("SELECT rating FROM progress WHERE account_id = $1")
                .bind(id)
                .fetch_one(&db.pool)
                .await
                .unwrap()
        }

        /// White (`neo`) beats black (`trinity`), finishing at `minute`;
        /// the expected record, its id read back by `finished_at`.
        async fn neo_wins(
            db: &TestDb,
            neo: Uuid,
            trinity: Uuid,
            minute: i64,
            duels: Vec<DuelRecord>,
        ) -> MatchRecord {
            let before = (rating(db, neo).await, rating(db, trinity).await);
            let result = GameResult {
                winner: Some(Color::White),
                reason: ResultReason::Checkmate,
            };
            record_result(
                &db.pool,
                FinishedMatch {
                    result,
                    started_at: when(minute - 5),
                    finished_at: when(minute),
                    sides: [
                        Side {
                            account: Some(neo),
                            score: 1.0,
                        },
                        Side {
                            account: Some(trinity),
                            score: 0.0,
                        },
                    ],
                    names: ["neo".into(), "trinity".into()],
                    duels,
                    time_control: TimeControl::PRESETS[1],
                },
            )
            .await
            .unwrap();
            let id = sqlx::query_scalar("SELECT id FROM matches WHERE finished_at = $1")
                .bind(when(minute))
                .fetch_one(&db.pool)
                .await
                .unwrap();
            let side = |account, name: &str, before, after| SideRecord {
                account: Some(account),
                name: name.into(),
                rating_before: Some(before),
                rating_after: Some(after),
            };
            MatchRecord {
                id,
                white: side(neo, "neo", before.0, rating(db, neo).await),
                black: side(trinity, "trinity", before.1, rating(db, trinity).await),
                result,
                started_at: when(minute - 5),
                finished_at: when(minute),
                time_control: TimeControl::PRESETS[1].to_string(),
            }
        }

        /// R1 (match-history M2): newest first, limited, only the account's own.
        #[tokio::test]
        async fn pg_history_reads_back_what_was_written() {
            let Some(db) = TestDb::fresh().await else {
                return;
            };
            let (neo, trinity) = (account(&db, "neo").await, account(&db, "trinity").await);
            let morpheus = account(&db, "morpheus").await;
            let first = neo_wins(&db, neo, trinity, 10, vec![]).await;
            let second = neo_wins(&db, neo, trinity, 20, vec![]).await;
            let third = neo_wins(&db, neo, trinity, 30, vec![]).await;
            assert_eq!(second.white.rating_before, first.white.rating_after);
            let store = PgMatchHistoryStore::new(db.pool.clone());
            assert_eq!(store.recent(neo, 2).await.unwrap(), vec![third, second]);
            assert_eq!(store.recent(trinity, 20).await.unwrap().len(), 3);
            assert!(store.recent(morpheus, 20).await.unwrap().is_empty());
            db.close().await;
        }

        /// R2 (duel-detail M1–M3): a match's duels in order, none, or not yours.
        #[tokio::test]
        async fn pg_history_detail_returns_the_duels_in_order() {
            let Some(db) = TestDb::fresh().await else {
                return;
            };
            let (neo, trinity) = (account(&db, "neo").await, account(&db, "trinity").await);
            let morpheus = account(&db, "morpheus").await;
            let duels = vec![rook_takes_pawn(), queen_fails_on_knight()];
            let with = neo_wins(&db, neo, trinity, 10, duels.clone()).await;
            let without = neo_wins(&db, neo, trinity, 20, vec![]).await;
            let store = PgMatchHistoryStore::new(db.pool.clone());
            assert_eq!(
                store.detail(trinity, with.id).await.unwrap(),
                Some((with.clone(), duels))
            );
            assert_eq!(
                store.detail(neo, without.id).await.unwrap(),
                Some((without, vec![]))
            );
            assert_eq!(store.detail(morpheus, with.id).await.unwrap(), None);
            assert_eq!(store.detail(neo, Uuid::new_v4()).await.unwrap(), None);
            db.close().await;
        }
    }
}
