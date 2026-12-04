//! Match: one tokio task per match, owning the seats, the chess game, the
//! chess clocks and (during a capture) its `Duel`, which owns everything
//! about the fight. Server is authoritative; clients only
//! propose moves and send inputs. Plans: docs/plans/match-phases.md,
//! docs/plans/capture-duel.md.
//!
//! On start each seat gets `Assigned`, `MatchStarted`, then a `MatchState`.
//! After game over the same task stays on, for at most 30 s, as the finished
//! pairing's **Rematch** coordinator (docs/plans/rematch.md D10).

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use rand::{rngs::StdRng, Rng, SeedableRng};
use shared::{
    arena::{self, Arena},
    chess::{ChessMove, Color, GameResult, Piece, ResultReason, Square},
    protocol::{
        self, Difficulty, DuelRole, InputFrame, PhaseView, RejectReason, ServerMessage, WeaponView,
    },
    time_control::TimeControl,
    TICK_RATE_HZ,
};
use tokio::{
    sync::mpsc,
    time::{interval, Duration, Instant, Interval, MissedTickBehavior},
};

use crate::shutdown::{Hold, Shutdown};
use crate::{
    metrics::{Live, Metrics, Opponent},
    rules::{ChessGame, DuelWinner, MoveError, MoveKind},
    services::{
        auth::AccountIdentity,
        history::DuelRecord,
        progress::{self, FinishedMatch},
    },
};

pub mod bot;
mod duel;
pub mod practice;

#[cfg(test)]
pub use duel::DUEL_COUNTDOWN;
pub use duel::DUEL_TIME_LIMIT;
use duel::{Due, Duel, Entrant, Outcome, Tick};

/// Free event slots kept for state messages; snapshots are skipped when a
/// seat's queue has this few or fewer (D17).
const STATE_RESERVE: usize = 8;

/// Messages from sessions into a match task.
pub enum MatchCommand {
    Input {
        session_id: String,
        frame: InputFrame,
    },
    Leave {
        session_id: String,
    },
    ProposeMove {
        session_id: String,
        mv: ChessMove,
    },
    Resign {
        session_id: String,
    },
    OfferDraw {
        session_id: String,
    },
    AcceptDraw {
        session_id: String,
    },
    DeclineDraw {
        session_id: String,
    },
    /// Rematch commands (plan rematch D7–D10): only a finished pairing's
    /// coordinator acts on them; a live match ignores them.
    OfferRematch {
        session_id: String,
    },
    AcceptRematch {
        session_id: String,
    },
    DeclineRematch {
        session_id: String,
    },
    /// The player left the **Game over screen** (Main menu or Play again).
    LeaveRematch {
        session_id: String,
    },
    /// A new session takes back the seat `token` belongs to (D19).
    Rejoin {
        token: String,
        session_id: String,
        tx: mpsc::Sender<SessionEvent>,
    },
}

/// What a match (or the matchmaker) sends to a session.
// Nearly every event is `ToClient`, so boxing it would not save memory.
#[allow(clippy::large_enum_variant)]
pub enum SessionEvent {
    /// Forward this message to the client.
    ToClient(ServerMessage),
    /// You are in this match, playing this side; send commands to it.
    Assigned(MatchHandle, Color),
    /// Another session rejoined your seat; you are no longer in the match.
    Replaced,
}

/// A player taking one side of a match.
pub struct Seat {
    pub session_id: String,
    pub name: String,
    pub tx: mpsc::Sender<SessionEvent>,
    /// Secret that lets a new session take this seat back (ADR-0006).
    pub rejoin_token: String,
    /// The account this seat plays as; `None` for a guest (plan accounts D12).
    pub account: Option<AccountIdentity>,
    /// This seat is a **Bot** of this level (plan bot D1): only told to the
    /// opponent in `MatchStarted`; the match never plays differently.
    pub bot: Option<Difficulty>,
}

/// Cheap, cloneable handle to a running match.
#[derive(Clone)]
pub struct MatchHandle {
    tx: mpsc::Sender<MatchCommand>,
}

impl MatchHandle {
    pub async fn send(
        &self,
        cmd: MatchCommand,
    ) -> Result<(), mpsc::error::SendError<MatchCommand>> {
        self.tx.send(cmd).await
    }

    /// The match task has stopped.
    pub fn is_closed(&self) -> bool {
        self.tx.is_closed()
    }

    /// A handle that does not keep the match's command channel open (D21).
    pub fn downgrade(&self) -> WeakMatchHandle {
        WeakMatchHandle {
            tx: self.tx.downgrade(),
        }
    }
}

/// Weak reference to a running match (D21).
#[derive(Clone)]
pub struct WeakMatchHandle {
    tx: mpsc::WeakSender<MatchCommand>,
}

impl WeakMatchHandle {
    /// The match, if its task still runs.
    pub fn upgrade(&self) -> Option<MatchHandle> {
        let tx = self.tx.upgrade()?;
        (!tx.is_closed()).then_some(MatchHandle { tx })
    }
}

/// The **Away budget**: how long a player may be away in total per match
/// before forfeiting (plan reconnect D1).
pub const AWAY_BUDGET: Duration = Duration::from_secs(60);

/// How long an ending match waits to deliver `MatchEnded` to a slow client.
const MATCH_ENDED_TIMEOUT: Duration = Duration::from_secs(1);

/// How long a finished pairing accepts a rematch (plan rematch D2).
const REMATCH_WINDOW: Duration = Duration::from_secs(30);

/// Per-seat bookkeeping.
struct Client {
    /// The session currently playing this seat.
    session_id: String,
    rejoin_token: String,
    side: Color,
    name: String,
    tx: mpsc::Sender<SessionEvent>,
    /// Since when this seat is **Away** (plan reconnect D5b): the one source
    /// of "away", in both phases. Cleared only by a rejoin.
    away_since: Option<Instant>,
    /// Away time already used up by earlier absences (the **Away budget**).
    away_used: Duration,
    /// Last input seq applied for this seat, so it keeps counting across
    /// duels. Stale while a duel runs (the duel holds it); `end_duel` is the
    /// only writer.
    ack_input_seq: u32,
}

impl Client {
    /// When this seat's away budget runs out, if it is away (D5c).
    fn budget_deadline(&self) -> Option<Instant> {
        self.away_since
            .map(|since| since + AWAY_BUDGET.saturating_sub(self.away_used))
    }
}

/// Chess clocks: time left per side, and whose clock runs since when.
struct Clocks {
    remaining: [Duration; 2],
    running: Option<(Color, Instant)>,
}

fn index(side: Color) -> usize {
    match side {
        Color::White => 0,
        Color::Black => 1,
    }
}

/// `winner` wins for `reason`.
fn win_for(winner: Color, reason: ResultReason) -> GameResult {
    GameResult {
        winner: Some(winner),
        reason,
    }
}

impl Clocks {
    /// Both sides at `tc`'s start, nobody running (plan time-controls).
    fn new(tc: TimeControl) -> Self {
        Self {
            remaining: [tc.start(); 2],
            running: None,
        }
    }

    fn left(&self, side: Color, now: Instant) -> Duration {
        let base = self.remaining[index(side)];
        match self.running {
            Some((s, since)) if s == side => base.saturating_sub(now - since),
            _ => base,
        }
    }

    /// Charge the running side for its time and stop its clock.
    fn stop(&mut self, now: Instant) {
        if let Some((side, _)) = self.running {
            self.remaining[index(side)] = self.left(side, now);
            self.running = None;
        }
    }

    fn start(&mut self, side: Color, now: Instant) {
        self.stop(now);
        self.running = Some((side, now));
    }

    /// Give `side` extra time (the **Increment**, plan time-controls D5).
    fn add(&mut self, side: Color, extra: Duration) {
        self.remaining[index(side)] += extra;
    }

    /// When the running clock reaches zero.
    fn deadline(&self) -> Option<Instant> {
        self.running
            .map(|(side, since)| since + self.remaining[index(side)])
    }

    /// The side whose clock has run out, if any.
    fn flagged(&self, now: Instant) -> Option<Color> {
        let (side, _) = self.running?;
        self.left(side, now).is_zero().then_some(side)
    }

    fn view(&self, now: Instant) -> protocol::Clocks {
        protocol::Clocks {
            white_ms: self.left(Color::White, now).as_millis() as u64,
            black_ms: self.left(Color::Black, now).as_millis() as u64,
            running: self.running.map(|(s, _)| s),
        }
    }
}

// One phase per match, replaced at most once per move: its size is moot.
#[allow(clippy::large_enum_variant)]
enum MatchPhase {
    Chess,
    /// A capture waiting on its duel.
    Duel {
        mv: ChessMove,
        duel: Duel,
        /// Counts it as live until it is decided or its match ends (plan
        /// observability D4).
        live: Option<Live>,
    },
}

/// Where the finished pairing stands after a command (plan rematch D7).
enum Rematch {
    Open,
    Accepted,
    Closed,
}

/// What the loop does after handling something.
enum Flow {
    Continue,
    /// Game over: tell whoever is left (`None` = nobody to tell).
    End(Option<GameResult>),
}

/// Why a message could not be delivered to a seat.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Failure {
    /// The session is gone.
    Closed,
    /// The session is stalled (its queue is full).
    Full,
}

impl<T> From<&mpsc::error::TrySendError<T>> for Failure {
    fn from(e: &mpsc::error::TrySendError<T>) -> Self {
        match e {
            mpsc::error::TrySendError::Closed(_) => Failure::Closed,
            mpsc::error::TrySendError::Full(_) => Failure::Full,
        }
    }
}

pub struct Match {
    match_id: String,
    game: ChessGame,
    phase: MatchPhase,
    /// Its **Time control**: the clocks' start and increment (plan
    /// time-controls D17: set only through `timed`).
    time_control: TimeControl,
    clocks: Clocks,
    draw_offer: Option<Color>,
    /// Seats by side (D26); a side is missing once it has been removed.
    clients: HashMap<Color, Client>,
    /// Snapshot tick counter; keeps counting across duels.
    tick: u64,
    next_net_id: u64,
    /// Our own handle, for `Assigned` on rejoin; weak so the match does not
    /// keep its command channel open (D21).
    me: Option<WeakMatchHandle>,
    /// Accounts by side, fixed at construction: progress is recorded from
    /// this, not from live clients, which may have left (plan accounts D13).
    accounts: HashMap<Color, AccountIdentity>,
    /// **Bot** seats by side, fixed at construction like `accounts` (plan
    /// bot D1): only shown to the opponent.
    bots: HashMap<Color, Difficulty>,
    /// White's and black's display names, fixed at construction like
    /// `accounts`: match history names a side even after it left (plan
    /// match-history D9). `seat` never runs on rejoin, so these never change.
    names: [String; 2],
    /// Wall-clock pairing time, for match history (plan match-history D10).
    started_at: DateTime<Utc>,
    /// Every decided duel so far, in order (plan duel-detail D9).
    duels: Vec<DuelRecord>,
    /// Where progress is written at the end; `None` = nowhere (no PostgreSQL).
    db: Option<sqlx::PgPool>,
    /// The arenas a duel may be fought in, the draw and the last one drawn
    /// (plan arena-pool D1, D6).
    arena_pool: Vec<Arena>,
    arena_rng: StdRng,
    last_arena: Option<String>,
    /// Where it counts itself (plan observability D3); unmetered by default.
    metrics: Metrics,
    /// Each duel's **Time limit** (plan e2e-smoke D3).
    duel_limit: Duration,
    /// The **Server restart** this match plays under (plan server-restart D3).
    shutdown: Shutdown,
    /// A human match's hold on the restart, from `spawn` (D4).
    hold: Option<Hold>,
}

/// The arena for the next duel: uniformly from `pool`, never the one named
/// `previous` unless nothing else is left (a pool of one; an unknown name
/// excludes nothing) (plan arena-pool D1).
pub(crate) fn pick(pool: &[Arena], previous: Option<&str>, rng: &mut impl Rng) -> Arena {
    debug_assert!(!pool.is_empty(), "an empty arena pool");
    let others: Vec<&Arena> = pool
        .iter()
        .filter(|a| Some(a.name.as_str()) != previous)
        .collect();
    let candidates = if others.is_empty() {
        pool.iter().collect()
    } else {
        others
    };
    candidates[rng.gen_range(0..candidates.len())].clone()
}

impl Match {
    pub fn new(match_id: String, white: Seat, black: Seat) -> Self {
        Self::build(match_id, white, black, ChessGame::new())
    }

    /// Match starting from a given chess position (tests).
    #[cfg(test)]
    pub fn with_game(match_id: String, white: Seat, black: Seat, game: ChessGame) -> Self {
        Self::build(match_id, white, black, game)
    }

    fn build(match_id: String, white: Seat, black: Seat, game: ChessGame) -> Self {
        let mut m = Self {
            match_id,
            game,
            tick: 0,
            next_net_id: 1,
            me: None,
            phase: MatchPhase::Chess,
            time_control: TimeControl::DEFAULT,
            clocks: Clocks::new(TimeControl::DEFAULT),
            draw_offer: None,
            clients: HashMap::new(),
            accounts: HashMap::new(),
            bots: HashMap::new(),
            names: Default::default(),
            started_at: Utc::now(),
            duels: Vec::new(),
            db: None,
            // Test builds duel in the crypt unless a test asks for the pool
            // (`with_pool`, D6); production always draws from the full pool.
            arena_pool: if cfg!(test) {
                vec![arena::crypt()]
            } else {
                arena::pool()
            },
            arena_rng: StdRng::from_entropy(),
            last_arena: None,
            metrics: Metrics::default(),
            duel_limit: DUEL_TIME_LIMIT,
            shutdown: Shutdown::default(),
            hold: None,
        };
        m.seat(Color::White, white);
        m.seat(Color::Black, black);
        m
    }

    /// Draw duel arenas from `pool` instead (tests; plan arena-pool D6).
    #[cfg(test)]
    pub fn with_pool(mut self, pool: Vec<Arena>) -> Self {
        self.arena_pool = pool;
        self
    }

    /// Seed the arena draw (tests).
    #[cfg(test)]
    pub fn with_arena_seed(mut self, seed: u64) -> Self {
        self.arena_rng = StdRng::seed_from_u64(seed);
        self
    }

    /// Count this match (and its rematches) in `metrics` (plan observability D3).
    pub fn metered(mut self, metrics: Metrics) -> Self {
        self.metrics = metrics;
        self
    }

    /// Every duel of this match (and its rematches) has this **Time limit**
    /// (the `DUEL_TIME_LIMIT_SECS` setting, plan e2e-smoke D3).
    pub fn duel_limit(mut self, limit: Duration) -> Self {
        self.duel_limit = limit;
        self
    }

    /// Play under this **Server restart** (and so its rematches; plan
    /// server-restart D3, D4).
    pub fn shutdown(mut self, shutdown: Shutdown) -> Self {
        self.shutdown = shutdown;
        self
    }

    /// Record logged-in seats' progress to `db` when the match ends (D13).
    pub fn recording_to(mut self, db: Option<sqlx::PgPool>) -> Self {
        self.db = db;
        self
    }

    /// Played under `tc` instead of the default 10+0 (plan time-controls
    /// D17). Before `spawn`: the clocks are reset to its start.
    pub fn timed(mut self, tc: TimeControl) -> Self {
        self.time_control = tc;
        self.clocks = Clocks::new(tc);
        self
    }

    /// Start the match loop on its own task. A human match holds the
    /// restart from here (taken before the task starts; a rematch carries
    /// its predecessor's; plan server-restart D4). A pairing that passed the
    /// matchmaker's restart check just before `begin` takes its hold a moment
    /// after it; `main`'s 1 s flush covers that window (accepted).
    pub fn spawn(mut self) -> MatchHandle {
        if self.bots.is_empty() && self.hold.is_none() {
            self.hold = Some(self.shutdown.hold());
        }
        let (tx, rx) = mpsc::channel(1024);
        let handle = MatchHandle { tx };
        tokio::spawn(self.run(rx, handle.clone()));
        handle
    }

    fn seat(&mut self, side: Color, seat: Seat) {
        self.names[index(side)] = seat.name.clone();
        if let Some(account) = seat.account {
            self.accounts.insert(side, account);
        }
        if let Some(level) = seat.bot {
            self.bots.insert(side, level);
        }
        self.clients.insert(
            side,
            Client {
                session_id: seat.session_id,
                rejoin_token: seat.rejoin_token,
                side,
                name: seat.name,
                tx: seat.tx,
                away_since: None,
                away_used: Duration::ZERO,
                ack_input_seq: 0,
            },
        );
    }

    async fn run(mut self, mut rx: mpsc::Receiver<MatchCommand>, handle: MatchHandle) {
        self.me = Some(handle.downgrade());
        let opponent = if self.bots.is_empty() {
            Opponent::Human
        } else {
            Opponent::Bot
        };
        // Live from its start until its result (plan observability D4).
        let live = self.metrics.match_live(opponent);
        let mut flow = self.announce(handle).await;
        // The fixed tick runs only while a duel runs and restarts with each
        // run, so the first snapshot after a start or resume is immediate.
        let mut ticker: Option<(u64, Interval)> = None;
        let mut restart = self.shutdown.subscribe();
        while let Flow::Continue = flow {
            // A bot match ends when the restart begins; a human one when its
            // grace runs out (plan server-restart D8, D9).
            let abort_at = (*restart.borrow_and_update()).map(|at| match opponent {
                Opponent::Bot => Instant::now(),
                Opponent::Human => at,
            });
            let duel_due = match &self.phase {
                MatchPhase::Duel { duel, .. } => {
                    if !duel.ticking() {
                        ticker = None;
                    } else if ticker.as_ref().map(|(n, _)| *n) != Some(duel.runs()) {
                        ticker = Some((duel.runs(), duel_ticker()));
                    }
                    duel.deadline()
                }
                MatchPhase::Chess => {
                    ticker = None;
                    None
                }
            };
            let flag = self.clocks.deadline();
            let budget = self.budget_deadline();
            flow = tokio::select! {
                biased;
                cmd = rx.recv() => match cmd {
                    Some(cmd) => self.handle(cmd, Instant::now()),
                    None => Flow::End(None),
                },
                _ = tick_opt(ticker.as_mut().map(|(_, t)| t)) => self.on_tick(Instant::now()),
                _ = sleep_until_opt(duel_due) => self.before(Instant::now()),
                _ = sleep_until_opt(flag) => self.before(Instant::now()),
                _ = sleep_until_opt(budget) => self.before(Instant::now()),
                Ok(()) = restart.changed() => Flow::Continue,
                _ = sleep_until_opt(abort_at) => self.abort(opponent).await,
            };
        }
        drop(live);
        // A duel the match ended in is over too; the phase itself stays
        // (test: a_match_ended_mid_duel_has_no_live_duel).
        if let MatchPhase::Duel { live, .. } = &mut self.phase {
            live.take();
        }
        if let Flow::End(Some(result)) = flow {
            self.metrics.match_finished(opponent);
            // Taken before the (possibly slow) final sends (plan rematch D2).
            let rematch_deadline = Instant::now() + REMATCH_WINDOW;
            if self.finish(result).await {
                self.coordinate_rematch(rx, rematch_deadline).await;
                return;
            }
        }
        tracing::debug!(match_id = %self.match_id, "match stopped");
    }

    /// `Assigned`, `MatchStarted` and the first `MatchState` to each seat
    /// (plan rematch D11): it waits for room for all three in every seat's
    /// queue, so none is dropped, and only then starts White's clock, so a
    /// slow receiver cannot eat into the fresh clocks. A seat whose session
    /// is gone has left.
    async fn announce(&mut self, handle: MatchHandle) -> Flow {
        let mut permits = Vec::new();
        let mut gone = Vec::new();
        for (side, client) in &self.clients {
            match reserve::<3>(&client.tx).await {
                Some(p) => permits.push((*side, p)),
                None => gone.push(*side),
            }
        }
        let now = Instant::now();
        self.clocks.start(Color::White, now);
        let mut states = Vec::new();
        for (side, [assigned, started, state]) in permits {
            let client = &self.clients[&side];
            let opponent_name = self
                .clients
                .get(&side.opposite())
                .map(|c| c.name.clone())
                .unwrap_or_default();
            assigned.send(SessionEvent::Assigned(handle.clone(), side));
            started.send(SessionEvent::ToClient(ServerMessage::MatchStarted {
                match_id: self.match_id.clone(),
                side,
                opponent_name,
                rejoin_token: client.rejoin_token.clone(),
                time_control: self.time_control,
                opponent_bot: self.bots.get(&side.opposite()).copied(),
            }));
            states.push((side, state));
        }
        let flow = self.remove(gone);
        if let Flow::Continue = flow {
            for (side, permit) in states {
                permit.send(SessionEvent::ToClient(
                    self.state_for(&self.clients[&side], now),
                ));
            }
        }
        flow
    }

    /// The state as `client` sees it.
    fn state_for(&self, client: &Client, now: Instant) -> ServerMessage {
        let to_move = self.game.side_to_move();
        let legal_moves = match self.phase {
            MatchPhase::Chess if client.side == to_move => self.game.legal_moves(),
            _ => Vec::new(),
        };
        let phase = match &self.phase {
            MatchPhase::Chess => PhaseView::Chess,
            MatchPhase::Duel { duel, mv, .. } => duel_phase(
                duel.view(client.side, now),
                Some(captured_square(&self.game.board(), *mv)),
            ),
        };
        ServerMessage::MatchState {
            phase,
            board: self.game.board(),
            side_to_move: to_move,
            clocks: self.clocks.view(now),
            legal_moves,
            draw_offer: self.draw_offer,
            check: self.game.in_check(),
            last_move: self.game.last_move(),
            opponent_away_ms: self
                .clients
                .get(&client.side.opposite())
                .and_then(Client::budget_deadline)
                .map(|at| at.saturating_duration_since(now).as_millis() as u64),
            moves: self.game.moves().to_vec(),
        }
    }

    /// Send each present seat its `MatchState` (D17, D25, D28).
    fn broadcast_state(&mut self, now: Instant) -> Flow {
        let mut failed = Vec::new();
        for (side, client) in &self.clients {
            if self.away(*side) {
                continue;
            }
            let msg = SessionEvent::ToClient(self.state_for(client, now));
            if let Err(e) = client.tx.try_send(msg) {
                failed.push((*side, Failure::from(&e)));
            }
        }
        self.seats_failed(failed, now)
    }

    /// Delivery failures (D28): a closed session is **Away**, in any phase
    /// (plan reconnect D7); a stalled one forfeits.
    fn seats_failed(&mut self, failed: Vec<(Color, Failure)>, now: Instant) -> Flow {
        let mut forfeit = Vec::new();
        let mut went_away = false;
        for (side, failure) in failed {
            match failure {
                Failure::Closed => went_away |= self.mark_away(side, now),
                _ => forfeit.push(side),
            }
        }
        match self.remove(forfeit) {
            Flow::Continue if went_away => self.broadcast_state(now),
            flow => flow,
        }
    }

    /// `side`'s session is gone: it is **Away**, and so is its duel seat if
    /// a duel runs (D5b). `false` if it was already away: its first instant
    /// stays (D13).
    fn mark_away(&mut self, side: Color, now: Instant) -> bool {
        let Some(client) = self.clients.get_mut(&side) else {
            return false;
        };
        if client.away_since.is_some() {
            return false;
        }
        client.away_since = Some(now);
        if let MatchPhase::Duel { duel, .. } = &mut self.phase {
            duel.away(side, now);
        }
        true
    }

    /// `side` has a session again (a rejoin or a takeover): its away time is
    /// charged to its budget and its duel seat is back (D6). `true` if it was
    /// away.
    fn mark_back(&mut self, side: Color, now: Instant) -> bool {
        let Some(client) = self.clients.get_mut(&side) else {
            return false;
        };
        let away_since = client.away_since.take();
        if let Some(since) = away_since {
            client.away_used += now.saturating_duration_since(since);
        }
        if let MatchPhase::Duel { duel, .. } = &mut self.phase {
            duel.back(side, now);
        }
        away_since.is_some()
    }

    /// The earliest away budget to run out (D5c).
    fn budget_deadline(&self) -> Option<Instant> {
        self.clients
            .values()
            .filter_map(Client::budget_deadline)
            .min()
    }

    /// An away seat whose budget ran out forfeits; a running duel is
    /// discarded (D1, D11). With the opponent away too, nobody is left to
    /// win: no result (D5).
    fn check_budget(&self, now: Instant) -> Flow {
        // Both past their deadline at once: either one found ends it the
        // same way (the other is away too: no result).
        let expired = self
            .clients
            .values()
            .find(|c| c.budget_deadline().is_some_and(|at| now >= at));
        match expired {
            Some(c) if self.away(c.side.opposite()) => Flow::End(None),
            Some(c) => Flow::End(Some(win_for(c.side.opposite(), ResultReason::OpponentLeft))),
            None => Flow::Continue,
        }
    }

    /// `side` is **Away** (plan reconnect D5b): skipped by every send.
    fn away(&self, side: Color) -> bool {
        self.clients
            .get(&side)
            .is_some_and(|c| c.away_since.is_some())
    }

    /// Players who left or whose session is gone forfeit (D1, D25).
    fn remove(&mut self, gone: Vec<Color>) -> Flow {
        if gone.is_empty() {
            return Flow::Continue;
        }
        for side in &gone {
            self.clients.remove(side);
        }
        match self.clients.keys().next() {
            Some(winner) => Flow::End(Some(win_for(*winner, ResultReason::OpponentLeft))),
            None => Flow::End(None),
        }
    }

    /// This match as finished at `finished_at` with `result`, from the
    /// construction-time snapshot (plan match-history H4, accounts D13).
    fn finished(&self, result: GameResult, finished_at: DateTime<Utc>) -> FinishedMatch {
        FinishedMatch {
            result,
            started_at: self.started_at,
            finished_at,
            sides: progress::scores(result, &self.accounts),
            names: self.names.clone(),
            duels: self.duels.clone(),
            time_control: self.time_control,
        }
    }

    /// End with **No result** for a **Server restart** (plan server-restart
    /// D8, D9): `match_aborted` to every seat at once, each send bounded.
    async fn abort(&self, opponent: Opponent) -> Flow {
        let sends = self.clients.values().map(|client| {
            tokio::time::timeout(
                MATCH_ENDED_TIMEOUT,
                client
                    .tx
                    .send(SessionEvent::ToClient(ServerMessage::MatchAborted)),
            )
        });
        futures_util::future::join_all(sends).await;
        // A bot match has nothing at stake: not counted (D8).
        if opponent == Opponent::Human {
            self.metrics.match_aborted();
            tracing::warn!(match_id = %self.match_id, "match aborted by restart");
        }
        Flow::End(None)
    }

    /// Tell whoever is still seated that the match is over. Unlike other
    /// messages this waits for buffer space (bounded), so it is not lost.
    /// Returns whether both connected players can rematch.
    async fn finish(&mut self, result: GameResult) -> bool {
        if let Some(db) = self.db.clone() {
            // Finish time taken now, before the spawn (plan match-history D10).
            let done = self.finished(result, Utc::now());
            // Spawned: a slow PostgreSQL never delays `MatchEnded`; a failure
            // is logged, never fails the match (D9).
            let metrics = self.metrics.clone();
            // The process waits for this write (plan server-restart D4).
            let hold = self.shutdown.hold();
            tokio::spawn(async move {
                let _hold = hold;
                // Counted as a PostgreSQL error and a record failure (plan observability D4).
                if let Err(e) = metrics.postgres(progress::record_result(&db, done).await) {
                    metrics.record_failed();
                    tracing::error!(error = %e, "recording match progress failed");
                }
            });
        }
        let eligible = self.clients.len() == 2
            && self
                .clients
                .values()
                .all(|client| client.away_since.is_none());
        let mut delivered = true;
        for client in self.clients.values() {
            let ended = SessionEvent::ToClient(ServerMessage::MatchEnded { result });
            delivered &= matches!(
                tokio::time::timeout(MATCH_ENDED_TIMEOUT, client.tx.send(ended)).await,
                Ok(Ok(()))
            );
        }
        // No rematch during a restart (plan server-restart D7).
        if !eligible || !delivered || self.shutdown.deadline().is_some() {
            return false;
        }
        let mut available = true;
        for client in self.clients.values() {
            available &= client
                .tx
                .try_send(SessionEvent::ToClient(ServerMessage::RematchAvailable))
                .is_ok();
        }
        if !available {
            self.close_rematch();
        }
        available
    }

    /// The finished pairing until its deadline (plan rematch D2–D10): one
    /// open offer at a time; an accepted offer starts the fresh match;
    /// declining, leaving, a seat's session closing or the deadline closes
    /// rematch for both. Commands are handled in receive order.
    async fn coordinate_rematch(self, mut rx: mpsc::Receiver<MatchCommand>, deadline: Instant) {
        enum Wake {
            Deadline,
            Command(Option<MatchCommand>),
            SeatClosed,
        }
        let mut offer = None;
        let mut restart = self.shutdown.subscribe();
        let step = loop {
            let wake = {
                let white = &self.clients[&Color::White].tx;
                let black = &self.clients[&Color::Black].tx;
                tokio::select! {
                    biased;
                    _ = tokio::time::sleep_until(deadline) => Wake::Deadline,
                    // A restart closes the window (plan server-restart D7).
                    _ = restart.wait_for(Option::is_some) => Wake::Deadline,
                    cmd = rx.recv() => Wake::Command(cmd),
                    _ = white.closed() => Wake::SeatClosed,
                    _ = black.closed() => Wake::SeatClosed,
                }
            };
            // The deadline is checked before any command is applied (D10).
            let cmd = match wake {
                Wake::Command(Some(cmd)) if Instant::now() < deadline => cmd,
                Wake::Deadline | Wake::Command(_) | Wake::SeatClosed => break Rematch::Closed,
            };
            match self.rematch_command(cmd, &mut offer) {
                Rematch::Open => continue,
                done => break done,
            }
        };
        match step {
            Rematch::Accepted => {
                let next = self.into_rematch();
                tracing::info!(match_id = %next.match_id, "rematch started");
                next.spawn();
            }
            _ => {
                self.close_rematch();
                tracing::debug!(match_id = %self.match_id, "rematch closed");
            }
        }
    }

    /// One command to the finished pairing; `offer` is the side whose
    /// offer is open (D7).
    fn rematch_command(&self, cmd: MatchCommand, offer: &mut Option<Color>) -> Rematch {
        match cmd {
            MatchCommand::OfferRematch { session_id } => match self.side_of(&session_id) {
                Some(side) if offer.is_none() => {
                    *offer = Some(side);
                    let offered = ServerMessage::RematchOffered { by: side };
                    let mut sent = true;
                    for client in self.clients.values() {
                        sent &= client
                            .tx
                            .try_send(SessionEvent::ToClient(offered.clone()))
                            .is_ok();
                    }
                    if sent {
                        Rematch::Open
                    } else {
                        Rematch::Closed
                    }
                }
                _ => Rematch::Open,
            },
            MatchCommand::AcceptRematch { session_id } => match self.side_of(&session_id) {
                // Receive order decides (D9): a seat whose session closed
                // after this accept is away or gone in the fresh match.
                Some(side) if *offer == Some(side.opposite()) => Rematch::Accepted,
                _ => Rematch::Open,
            },
            MatchCommand::DeclineRematch { session_id } => match self.side_of(&session_id) {
                Some(side) if *offer == Some(side.opposite()) => Rematch::Closed,
                _ => Rematch::Open,
            },
            MatchCommand::LeaveRematch { session_id } | MatchCommand::Leave { session_id } => {
                if self.side_of(&session_id).is_some() {
                    Rematch::Closed
                } else {
                    Rematch::Open
                }
            }
            // No rejoin into a finished match (D4).
            MatchCommand::Rejoin { tx, .. } => {
                let _ = tx.try_send(SessionEvent::ToClient(ServerMessage::RejoinRejected));
                Rematch::Open
            }
            // The game is over: chess and duel commands do nothing (D10).
            MatchCommand::Input { .. }
            | MatchCommand::ProposeMove { .. }
            | MatchCommand::Resign { .. }
            | MatchCommand::OfferDraw { .. }
            | MatchCommand::AcceptDraw { .. }
            | MatchCommand::DeclineDraw { .. } => Rematch::Open,
        }
    }

    /// The accepted rematch (D11): the same two sessions, names and
    /// accounts with sides swapped, a new match id and rejoin tokens, the
    /// same time control, arena pool and recording; everything else fresh.
    fn into_rematch(mut self) -> Match {
        let mut seat = |side: Color| {
            let client = self.clients.remove(&side).expect("both seats are present");
            Seat {
                session_id: client.session_id,
                name: client.name,
                tx: client.tx,
                rejoin_token: uuid::Uuid::new_v4().to_string(),
                account: self.accounts.remove(&side),
                bot: self.bots.remove(&side),
            }
        };
        // Last match's black is the new white.
        let white = seat(Color::Black);
        let black = seat(Color::White);
        let mut next = Match::new(uuid::Uuid::new_v4().to_string(), white, black)
            .timed(self.time_control)
            .recording_to(self.db.take())
            .metered(self.metrics.clone())
            .duel_limit(self.duel_limit)
            .shutdown(self.shutdown.clone());
        next.arena_pool = std::mem::take(&mut self.arena_pool);
        // No gap in the hold between the two matches (plan server-restart D4).
        next.hold = self.hold.take();
        next
    }

    fn close_rematch(&self) {
        for client in self.clients.values() {
            let _ = client
                .tx
                .try_send(SessionEvent::ToClient(ServerMessage::RematchClosed));
        }
    }

    /// Running out of time loses (D7, D18).
    fn check_flag(&mut self, now: Instant) -> Flow {
        match self.clocks.flagged(now) {
            Some(side) => Flow::End(Some(win_for(side.opposite(), ResultReason::Timeout))),
            None => Flow::Continue,
        }
    }

    /// Due timers first, on every wake: the flag (D18), then whatever the
    /// duel has due: a grace expiry (D16) or its time limit (D6).
    fn before(&mut self, now: Instant) -> Flow {
        if let Flow::End(result) = self.check_flag(now) {
            return Flow::End(result);
        }
        if let Flow::End(result) = self.check_budget(now) {
            return Flow::End(result);
        }
        let MatchPhase::Duel { duel, .. } = &mut self.phase else {
            return Flow::Continue;
        };
        match duel.due(now) {
            None => Flow::Continue,
            Some(Due::Over(outcome)) => self.end_duel(outcome, now),
            // Lost the duel only; still away on its budget (plan reconnect D4, D4b).
            Some(Due::Abandoned { outcome, .. }) => self.end_duel(outcome, now),
        }
    }

    fn handle(&mut self, cmd: MatchCommand, now: Instant) -> Flow {
        if let Flow::End(result) = self.before(now) {
            return Flow::End(result);
        }
        match cmd {
            MatchCommand::Input { session_id, frame } => {
                // Inputs only feed a duel (D9); the duel drops what it can't use.
                if let (Some(side), MatchPhase::Duel { duel, .. }) =
                    (self.side_of(&session_id), &mut self.phase)
                {
                    duel.input(side, frame);
                }
                Flow::Continue
            }
            MatchCommand::Leave { session_id } => match self.side_of(&session_id) {
                Some(side) => self.seats_failed(vec![(side, Failure::Closed)], now),
                None => Flow::Continue,
            },
            MatchCommand::ProposeMove { session_id, mv } => self.propose(&session_id, mv, now),
            MatchCommand::Resign { session_id } => match self.side_of(&session_id) {
                // Any phase, including a duel (D6).
                Some(side) => Flow::End(Some(win_for(side.opposite(), ResultReason::Resignation))),
                None => Flow::Continue,
            },
            MatchCommand::OfferDraw { session_id } => {
                match (self.side_of(&session_id), &self.phase, self.draw_offer) {
                    (Some(side), MatchPhase::Chess, None) => {
                        self.draw_offer = Some(side);
                        self.broadcast_state(now)
                    }
                    _ => Flow::Continue,
                }
            }
            MatchCommand::AcceptDraw { session_id } => {
                if self.answers_offer(&session_id) {
                    Flow::End(Some(GameResult {
                        winner: None,
                        reason: ResultReason::DrawAgreement,
                    }))
                } else {
                    Flow::Continue
                }
            }
            MatchCommand::DeclineDraw { session_id } => {
                if self.answers_offer(&session_id) {
                    self.draw_offer = None;
                    self.broadcast_state(now)
                } else {
                    Flow::Continue
                }
            }
            MatchCommand::Rejoin {
                token,
                session_id,
                tx,
            } => self.rejoin(&token, session_id, tx, now),
            // Only once the game is over (plan rematch D10).
            MatchCommand::OfferRematch { .. }
            | MatchCommand::AcceptRematch { .. }
            | MatchCommand::DeclineRematch { .. }
            | MatchCommand::LeaveRematch { .. } => Flow::Continue,
        }
    }

    /// A new session takes back a seat, away or not, in any phase (D19; plan
    /// reconnect D6). Away time is charged to the seat's budget.
    fn rejoin(
        &mut self,
        token: &str,
        session_id: String,
        tx: mpsc::Sender<SessionEvent>,
        now: Instant,
    ) -> Flow {
        let side = self
            .clients
            .values()
            .find(|c| c.rejoin_token == token)
            .map(|c| c.side);
        let handle = self.me.as_ref().and_then(WeakMatchHandle::upgrade);
        let (Some(side), Some(handle)) = (side, handle) else {
            let _ = tx.try_send(SessionEvent::ToClient(ServerMessage::RejoinRejected));
            return Flow::Continue;
        };
        let was_away = self.mark_back(side, now);
        let opponent_name = self
            .clients
            .get(&side.opposite())
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let client = self.clients.get_mut(&side).expect("found above");
        if !was_away {
            // Taking over a seated session (D19, D27).
            let _ = client.tx.try_send(SessionEvent::Replaced);
        }
        client.session_id = session_id;
        client.tx = tx;
        let _ = client.tx.try_send(SessionEvent::Assigned(handle, side));
        let _ = client
            .tx
            .try_send(SessionEvent::ToClient(ServerMessage::MatchStarted {
                match_id: self.match_id.clone(),
                side,
                opponent_name,
                rejoin_token: client.rejoin_token.clone(),
                time_control: self.time_control,
                opponent_bot: self.bots.get(&side.opposite()).copied(),
            }));
        self.broadcast_state(now)
    }

    fn side_of(&self, session_id: &str) -> Option<Color> {
        self.clients
            .values()
            .find(|c| c.session_id == session_id)
            .map(|c| c.side)
    }

    /// `session_id` may answer the open draw offer: it is the receiver and
    /// we are in the chess phase (D5, D20).
    fn answers_offer(&self, session_id: &str) -> bool {
        let Some(side) = self.side_of(session_id) else {
            return false;
        };
        matches!(self.phase, MatchPhase::Chess) && self.draw_offer == Some(side.opposite())
    }

    fn propose(&mut self, session_id: &str, mv: ChessMove, now: Instant) -> Flow {
        let Some(side) = self.side_of(session_id) else {
            return Flow::Continue;
        };
        if !matches!(self.phase, MatchPhase::Chess) {
            return self.reject(side, RejectReason::WrongPhase, now);
        }
        if side != self.game.side_to_move() {
            return self.reject(side, RejectReason::NotYourTurn, now);
        }
        let kind = match self.game.check_move(&mv) {
            Ok(kind) => kind,
            Err(MoveError::Illegal) => return self.reject(side, RejectReason::Illegal, now),
            Err(e) => unreachable!("match never sees {e:?}"),
        };
        // The opponent's move (a capture too) declines an open offer; the
        // offerer's own move keeps it (D5, D12).
        if self.draw_offer == Some(side.opposite()) {
            self.draw_offer = None;
        }
        if let MoveKind::Capture { attacker, defender } = kind {
            return self.start_duel(mv, attacker, defender, now);
        }
        self.game
            .play(&mv, None)
            .expect("move was checked legal just above");
        self.clocks.stop(now);
        // A move that ends the game earns nothing (plan time-controls D5).
        if self.game.result().is_none() {
            self.clocks.add(side, self.time_control.increment());
        }
        self.after_move(now)
    }

    /// After the board changed: game over (with a final state, D27) or the
    /// next turn's clock and state.
    fn after_move(&mut self, now: Instant) -> Flow {
        if let Some(result) = self.game.result() {
            // Final board first (D27). A seat that cannot receive it does
            // not change the result: the rules decided the game.
            let _ = self.broadcast_state(now);
            return Flow::End(Some(result));
        }
        self.clocks.start(self.game.side_to_move(), now);
        self.broadcast_state(now)
    }

    /// A capture: pause clocks, put both players into the FPS world.
    fn start_duel(
        &mut self,
        mv: ChessMove,
        attacker: Piece,
        defender: Piece,
        now: Instant,
    ) -> Flow {
        self.clocks.stop(now);
        // The capture is accepted: its increment now, before the duel and
        // whoever wins it (plan time-controls D5).
        self.clocks
            .add(self.game.side_to_move(), self.time_control.increment());
        let entrants = [Color::White, Color::Black].map(|side| {
            let client = &self.clients[&side];
            let net_id = self.next_net_id;
            self.next_net_id += 1;
            Entrant {
                side,
                name: client.name.clone(),
                net_id,
                ack: client.ack_input_seq,
            }
        });
        let arena = pick(
            &self.arena_pool,
            self.last_arena.as_deref(),
            &mut self.arena_rng,
        );
        self.last_arena = Some(arena.name.clone());
        let mut duel =
            Duel::start(attacker, defender, entrants, arena, now).limited(self.duel_limit);
        // A seat already away starts the duel away: its grace runs from now
        // (plan reconnect D3).
        for client in self.clients.values() {
            if client.away_since.is_some() {
                duel.away(client.side, now);
            }
        }
        let live = Some(self.metrics.duel_live());
        self.phase = MatchPhase::Duel { mv, duel, live };
        self.broadcast_state(now)
    }

    /// The duel is decided: tell both, apply it to the board (D8, D10).
    fn end_duel(&mut self, outcome: Outcome, now: Instant) -> Flow {
        let MatchPhase::Duel { mv, duel, live } =
            std::mem::replace(&mut self.phase, MatchPhase::Chess)
        else {
            return Flow::Continue;
        };
        drop(live);
        self.metrics.duel_decided(outcome.reason);
        for client in self.clients.values_mut() {
            client.ack_input_seq = duel.ack(client.side);
            if client.away_since.is_none() {
                let _ = client
                    .tx
                    .try_send(SessionEvent::ToClient(ServerMessage::DuelEnded {
                        winner: outcome.winner,
                        reason: outcome.reason,
                        attacker_health: outcome.attacker_health,
                        defender_health: outcome.defender_health,
                    }));
            }
        }
        self.duels.push(duel.record(mv, outcome, now));
        let winner = match outcome.winner {
            DuelRole::Attacker => DuelWinner::Attacker,
            DuelRole::Defender => DuelWinner::Defender,
        };
        self.game
            .play(&mv, Some(winner))
            .expect("the duel's capture was checked legal");
        self.after_move(now)
    }

    /// One fixed FPS tick: the duel steps, each present seat gets a snapshot.
    fn on_tick(&mut self, now: Instant) -> Flow {
        if let Flow::End(result) = self.before(now) {
            return Flow::End(result);
        }
        let MatchPhase::Duel { duel, .. } = &mut self.phase else {
            return Flow::Continue;
        };
        if !duel.ticking() {
            return Flow::Continue;
        }
        self.tick += 1;
        let (entities, shots) = match duel.tick(self.tick, now) {
            Tick::Over(outcome) => return self.end_duel(outcome, now),
            Tick::Snapshot { entities, shots } => (entities, shots),
        };
        let mut failed = Vec::new();
        for (side, client) in &self.clients {
            if client.away_since.is_some() {
                continue;
            }
            if client.tx.is_closed() {
                failed.push((*side, Failure::Closed));
                continue;
            }
            // Keep room for state messages (D17); a full queue is just slow.
            if client.tx.capacity() > STATE_RESERVE {
                let _ = client
                    .tx
                    .try_send(SessionEvent::ToClient(ServerMessage::Snapshot {
                        tick: self.tick,
                        ack_input_seq: duel.ack(*side),
                        // Each side sees the enemy's trait and magazine hidden (#34).
                        entities: duel.visible_to(*side, &entities),
                        shots: shots.clone(),
                    }));
            }
        }
        self.seats_failed(failed, now)
    }

    fn reject(&mut self, side: Color, reason: RejectReason, now: Instant) -> Flow {
        let Some(client) = self.clients.get(&side) else {
            return Flow::Continue;
        };
        let msg = SessionEvent::ToClient(ServerMessage::MoveRejected { reason });
        match client.tx.try_send(msg) {
            Ok(()) => Flow::Continue,
            Err(e) => self.seats_failed(vec![(side, Failure::from(&e))], now),
        }
    }
}

/// A duel as one side's `PhaseView` (matches and practice alike).
/// Where the piece a capture takes stands: the move's target, or beside it for en passant (the target is empty).
fn captured_square(board: &shared::chess::Board, mv: ChessMove) -> Square {
    if board.get(mv.to).is_some() {
        mv.to
    } else {
        Square {
            file: mv.to.file,
            rank: mv.from.rank,
        }
    }
}

fn duel_phase(v: duel::DuelView, capture_square: Option<Square>) -> PhaseView {
    PhaseView::Duel {
        capture_square,
        attacker: v.attacker,
        defender: v.defender,
        arena: v.arena,
        entity_id: v.entity_id,
        spawn_pos: v.spawn_pos,
        spawn_yaw: v.spawn_yaw,
        time_left_ms: v.time_left.as_millis() as u64,
        countdown_ms: v.countdown.as_millis() as u64,
        waiting_for: v.waiting.map(|(side, _)| side),
        grace_ms: v.waiting.map(|(_, grace)| grace.as_millis() as u64),
        weapon: WeaponView::of(v.weapon),
        enemy_weapon: WeaponView::of(v.enemy_weapon),
    }
}

fn duel_ticker() -> Interval {
    let mut t = interval(Duration::from_secs_f64(1.0 / TICK_RATE_HZ as f64));
    t.set_missed_tick_behavior(MissedTickBehavior::Skip);
    t
}

/// Next tick, or forever when no ticker runs.
async fn tick_opt(ticker: Option<&mut Interval>) {
    match ticker {
        Some(t) => {
            t.tick().await;
        }
        None => std::future::pending().await,
    }
}

/// Sleep until `at`, or forever when there is nothing to wait for.
async fn sleep_until_opt(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// `N` slots in `tx`'s queue, waiting for room; `None` if the session is gone.
async fn reserve<const N: usize>(
    tx: &mpsc::Sender<SessionEvent>,
) -> Option<[mpsc::OwnedPermit<SessionEvent>; N]> {
    let mut permits = Vec::with_capacity(N);
    for _ in 0..N {
        permits.push(tx.clone().reserve_owned().await.ok()?);
    }
    permits.try_into().ok()
}

#[cfg(test)]
mod tests;
