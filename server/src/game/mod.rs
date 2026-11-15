//! Match: one tokio task per match, owning the chess game, the chess clocks
//! and (during duels) the FPS world. Server is authoritative; clients only
//! propose moves and send inputs. Plans: docs/plans/match-phases.md,
//! docs/plans/capture-duel.md.
//!
//! On start each seat gets `Assigned`, `MatchStarted`, then a `MatchState`.

use std::{
    collections::{HashMap, VecDeque},
    f32::consts::PI,
};

use shared::{
    chess::{ChessMove, Color, GameResult, Piece, ResultReason},
    protocol::{
        self, DuelRole, InputFrame, PhaseView, RejectReason, ServerMessage, ShotEvent, WeaponView,
    },
    TICK_DT, TICK_RATE_HZ,
};
use tokio::{
    sync::mpsc,
    time::{interval, Duration, Instant, Interval, MissedTickBehavior},
};

use crate::rules::{ChessGame, DuelWinner, MoveError, MoveKind};

pub mod components;
mod duel;
mod systems;

use components::{NetId, Player, Transform};
use duel::{Duel, Outcome};

/// In a duel, white starts at -z facing +z (yaw PI)...
const WHITE_SPAWN: ([f32; 3], f32) = ([0.0, 0.0, -20.0], PI);
/// ...and black at +z facing -z (yaw 0).
const BLACK_SPAWN: ([f32; 3], f32) = ([0.0, 0.0, 20.0], 0.0);

/// The only arena until #9: open floor, bounded by `ARENA_HALF_SIZE`.
const ARENA: &str = "placeholder";

/// Grace per duelist per duel (D15).
const GRACE_PERIOD: Duration = Duration::from_secs(15);

/// A duel's time limit (D6).
const DUEL_TIME_LIMIT: Duration = Duration::from_secs(60);

/// Free event slots kept for state messages; snapshots are skipped when a
/// seat's queue has this few or fewer (D17).
const STATE_RESERVE: usize = 8;

/// Max queued inputs per player; older ones are dropped.
const MAX_PENDING_INPUTS: usize = 32;

/// Chess clock per side at the start (D7).
const CLOCK_START: Duration = Duration::from_secs(600);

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

/// How long an ending match waits to deliver `MatchEnded` to a slow client.
const MATCH_ENDED_TIMEOUT: Duration = Duration::from_secs(1);

/// Per-seat bookkeeping.
struct Client {
    /// The session currently playing this seat.
    session_id: String,
    rejoin_token: String,
    side: Color,
    name: String,
    tx: mpsc::Sender<SessionEvent>,
    /// The player's FPS body and its net id, only during a duel.
    body: Option<(hecs::Entity, u64)>,
    pending: VecDeque<InputFrame>,
    ack_input_seq: u32,
    /// In a duel: since when this seat's connection is gone (D13).
    away_since: Option<Instant>,
    /// Grace period left in the current duel (D15).
    grace_left: Duration,
}

impl Client {
    fn spawn_point(&self) -> ([f32; 3], f32) {
        match self.side {
            Color::White => WHITE_SPAWN,
            Color::Black => BLACK_SPAWN,
        }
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
    fn new() -> Self {
        Self {
            remaining: [CLOCK_START; 2],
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
        attacker: Piece,
        defender: Piece,
        /// When the time limit runs out; `None` while paused (D29).
        ends_at: Option<Instant>,
        /// Time limit left when last paused.
        time_left: Duration,
        duel: Duel,
    },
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
    clocks: Clocks,
    draw_offer: Option<Color>,
    /// Seats by side (D26); a side is missing once it has been removed.
    clients: HashMap<Color, Client>,
    /// FPS world: player bodies, only during a duel.
    world: hecs::World,
    tick: u64,
    next_net_id: u64,
    /// Bumped whenever the duel ticker must (re)start: duel start, resume.
    runs: u64,
    /// Our own handle, for `Assigned` on rejoin; weak so the match does not
    /// keep its command channel open (D21).
    me: Option<WeakMatchHandle>,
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
            world: hecs::World::new(),
            tick: 0,
            next_net_id: 1,
            runs: 0,
            me: None,
            phase: MatchPhase::Chess,
            clocks: Clocks::new(),
            draw_offer: None,
            clients: HashMap::new(),
        };
        m.seat(Color::White, white);
        m.seat(Color::Black, black);
        m
    }

    /// Start the match loop on its own task.
    pub fn spawn(self) -> MatchHandle {
        let (tx, rx) = mpsc::channel(1024);
        let handle = MatchHandle { tx };
        tokio::spawn(self.run(rx, handle.clone()));
        handle
    }

    fn seat(&mut self, side: Color, seat: Seat) {
        self.clients.insert(
            side,
            Client {
                session_id: seat.session_id,
                rejoin_token: seat.rejoin_token,
                side,
                name: seat.name,
                tx: seat.tx,
                body: None,
                pending: VecDeque::new(),
                ack_input_seq: 0,
                away_since: None,
                grace_left: GRACE_PERIOD,
            },
        );
    }

    async fn run(mut self, mut rx: mpsc::Receiver<MatchCommand>, handle: MatchHandle) {
        self.clocks.start(Color::White, Instant::now());
        self.me = Some(handle.downgrade());
        let mut flow = self.announce(handle);
        // The fixed tick runs only while a duel runs and restarts with each
        // run, so the first snapshot after a start or resume is immediate.
        let mut ticker: Option<(u64, Interval)> = None;
        while let Flow::Continue = flow {
            let duel_end = match self.phase {
                MatchPhase::Duel {
                    ends_at: Some(ends_at),
                    ..
                } => {
                    if ticker.as_ref().map(|(n, _)| *n) != Some(self.runs) {
                        ticker = Some((self.runs, duel_ticker()));
                    }
                    Some(ends_at)
                }
                _ => {
                    ticker = None;
                    None
                }
            };
            let flag = self.clocks.deadline();
            let grace = self.grace_deadline();
            flow = tokio::select! {
                biased;
                cmd = rx.recv() => match cmd {
                    Some(cmd) => self.handle(cmd, Instant::now()),
                    None => Flow::End(None),
                },
                _ = tick_opt(ticker.as_mut().map(|(_, t)| t)) => self.on_tick(Instant::now()),
                _ = sleep_until_opt(duel_end) => self.before(Instant::now()),
                _ = sleep_until_opt(flag) => self.before(Instant::now()),
                _ = sleep_until_opt(grace) => self.before(Instant::now()),
            };
        }
        if let Flow::End(Some(result)) = flow {
            self.finish(result).await;
        }
        tracing::debug!(match_id = %self.match_id, "match stopped");
    }

    /// `Assigned`, `MatchStarted` and the first `MatchState` to each seat.
    fn announce(&mut self, handle: MatchHandle) -> Flow {
        let mut gone = Vec::new();
        for (side, client) in &self.clients {
            let opponent_name = self
                .clients
                .get(&side.opposite())
                .map(|c| c.name.clone())
                .unwrap_or_default();
            let assigned = client
                .tx
                .try_send(SessionEvent::Assigned(handle.clone(), *side));
            let started = client
                .tx
                .try_send(SessionEvent::ToClient(ServerMessage::MatchStarted {
                    match_id: self.match_id.clone(),
                    side: *side,
                    opponent_name,
                    rejoin_token: client.rejoin_token.clone(),
                }));
            if is_gone(&assigned) || is_gone(&started) {
                gone.push(*side);
            }
        }
        let flow = self.remove(gone);
        if let Flow::Continue = flow {
            self.broadcast_state(Instant::now())
        } else {
            flow
        }
    }

    /// The away side and its grace left, if a duelist is away.
    fn waiting_for(&self, now: Instant) -> Option<(Color, Duration)> {
        self.clients.values().find_map(|c| {
            c.away_since
                .map(|since| (c.side, c.grace_left.saturating_sub(now - since)))
        })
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
            MatchPhase::Duel {
                attacker,
                defender,
                ends_at,
                time_left,
                duel,
                ..
            } => {
                let (spawn_pos, spawn_yaw) = client.spawn_point();
                let me = role_of(client.side, attacker);
                let enemy = role_of(client.side.opposite(), attacker);
                let time_left = match ends_at {
                    Some(at) => at.saturating_duration_since(now),
                    None => *time_left,
                };
                let waiting = self.waiting_for(now);
                PhaseView::Duel {
                    attacker: *attacker,
                    defender: *defender,
                    arena: ARENA.into(),
                    entity_id: client.body.map(|(_, id)| id).unwrap_or_default(),
                    spawn_pos,
                    spawn_yaw,
                    time_left_ms: time_left.as_millis() as u64,
                    waiting_for: waiting.map(|(side, _)| side),
                    grace_ms: waiting.map(|(_, grace)| grace.as_millis() as u64),
                    weapon: WeaponView::of(duel.weapon(me)),
                    enemy_weapon: WeaponView::of(duel.weapon(enemy)),
                }
            }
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
        }
    }

    /// Send each present seat its `MatchState` (D17, D25, D28).
    fn broadcast_state(&mut self, now: Instant) -> Flow {
        let mut failed = Vec::new();
        for (side, client) in &self.clients {
            if client.away_since.is_some() {
                continue;
            }
            let msg = SessionEvent::ToClient(self.state_for(client, now));
            if let Err(e) = client.tx.try_send(msg) {
                failed.push((*side, Failure::from(&e)));
            }
        }
        self.seats_failed(failed, now)
    }

    /// Delivery failures (D28): in a duel a closed session is away (D13);
    /// otherwise, or when a session is stalled, it forfeits.
    fn seats_failed(&mut self, failed: Vec<(Color, Failure)>, now: Instant) -> Flow {
        let in_duel = matches!(self.phase, MatchPhase::Duel { .. });
        let mut forfeit = Vec::new();
        let mut went_away = false;
        for (side, failure) in failed {
            if in_duel && failure == Failure::Closed {
                went_away |= self.mark_away(side, now);
            } else {
                forfeit.push(side);
            }
        }
        match self.remove(forfeit) {
            Flow::Continue if went_away => self.broadcast_state(now),
            flow => flow,
        }
    }

    /// A seat's connection is gone during a duel: pause (D13, D14).
    /// `false` if it was already away (D31).
    fn mark_away(&mut self, side: Color, now: Instant) -> bool {
        let Some(client) = self.clients.get_mut(&side) else {
            return false;
        };
        if client.away_since.is_some() {
            return false;
        }
        client.away_since = Some(now);
        for c in self.clients.values_mut() {
            c.pending.clear();
        }
        if let MatchPhase::Duel {
            ends_at, time_left, ..
        } = &mut self.phase
        {
            if let Some(at) = ends_at.take() {
                *time_left = at.saturating_duration_since(now);
            }
        }
        true
    }

    /// When the first away duelist's grace runs out.
    fn grace_deadline(&self) -> Option<Instant> {
        self.clients
            .values()
            .filter_map(|c| c.away_since.map(|since| since + c.grace_left))
            .min()
    }

    /// `side`'s grace ran out: it loses the duel, then, still absent in the
    /// chess phase, the match (D16). Nobody left to play: stop quietly.
    fn abandon(&mut self, side: Color, now: Instant) -> Flow {
        let other_away = self
            .clients
            .get(&side.opposite())
            .is_some_and(|c| c.away_since.is_some());
        if other_away {
            return Flow::End(None);
        }
        let MatchPhase::Duel { attacker, duel, .. } = &self.phase else {
            return Flow::Continue;
        };
        let role = role_of(side, attacker);
        let outcome = duel.abandoned(role);
        match self.end_duel(outcome, now) {
            Flow::Continue => self.remove(vec![side]),
            flow => flow,
        }
    }

    fn paused(&self) -> bool {
        self.clients.values().any(|c| c.away_since.is_some())
    }

    /// Players who left or whose session is gone forfeit (D1, D25).
    fn remove(&mut self, gone: Vec<Color>) -> Flow {
        if gone.is_empty() {
            return Flow::Continue;
        }
        for side in &gone {
            if let Some(Client {
                body: Some((entity, _)),
                ..
            }) = self.clients.remove(side)
            {
                let _ = self.world.despawn(entity);
            }
        }
        match self.clients.keys().next() {
            Some(winner) => Flow::End(Some(win_for(*winner, ResultReason::OpponentLeft))),
            None => Flow::End(None),
        }
    }

    /// Tell whoever is still seated that the match is over. Unlike other
    /// messages this waits for buffer space (bounded), so it is not lost.
    async fn finish(&mut self, result: GameResult) {
        for client in self.clients.values() {
            let ended = SessionEvent::ToClient(ServerMessage::MatchEnded { result });
            let _ = tokio::time::timeout(MATCH_ENDED_TIMEOUT, client.tx.send(ended)).await;
        }
    }

    /// Running out of time loses (D7, D18).
    fn check_flag(&mut self, now: Instant) -> Flow {
        match self.clocks.flagged(now) {
            Some(side) => Flow::End(Some(win_for(side.opposite(), ResultReason::Timeout))),
            None => Flow::Continue,
        }
    }

    /// Due timers first, on every wake: flag (D18), grace (D16), then the
    /// duel's time limit while it runs (D6).
    fn before(&mut self, now: Instant) -> Flow {
        if let Flow::End(result) = self.check_flag(now) {
            return Flow::End(result);
        }
        let expired = self.clients.values().find_map(|c| {
            let since = c.away_since?;
            (now >= since + c.grace_left).then_some(c.side)
        });
        if let Some(side) = expired {
            return self.abandon(side, now);
        }
        match &self.phase {
            MatchPhase::Duel {
                ends_at: Some(at),
                duel,
                ..
            } if now >= *at => {
                let outcome = duel.timeout();
                self.end_duel(outcome, now)
            }
            _ => Flow::Continue,
        }
    }

    fn handle(&mut self, cmd: MatchCommand, now: Instant) -> Flow {
        if let Flow::End(result) = self.before(now) {
            return Flow::End(result);
        }
        match cmd {
            MatchCommand::Input { session_id, frame } => {
                // Inputs only feed a running duel (D9, D14).
                let paused = self.paused();
                if let Some(c) = self.client_mut(&session_id) {
                    let in_duel = c.body.is_some();
                    if in_duel
                        && !paused
                        && frame.seq > c.ack_input_seq
                        && c.pending.len() < MAX_PENDING_INPUTS
                    {
                        c.pending.push_back(frame);
                    }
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
        }
    }

    /// A new session takes back a seat during a duel, away or not (D19).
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
        let (Some(side), Some(handle), MatchPhase::Duel { attacker, duel, .. }) =
            (side, handle, &mut self.phase)
        else {
            let _ = tx.try_send(SessionEvent::ToClient(ServerMessage::RejoinRejected));
            return Flow::Continue;
        };
        let role = role_of(side, attacker);
        duel.release(role);
        let opponent_name = self
            .clients
            .get(&side.opposite())
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let client = self.clients.get_mut(&side).expect("found above");
        match client.away_since.take() {
            Some(since) => client.grace_left = client.grace_left.saturating_sub(now - since),
            // Taking over a seated session (D19, D27).
            None => {
                let _ = client.tx.try_send(SessionEvent::Replaced);
            }
        }
        client.session_id = session_id;
        client.tx = tx;
        client.ack_input_seq = 0;
        client.pending.clear();
        let _ = client.tx.try_send(SessionEvent::Assigned(handle, side));
        let _ = client
            .tx
            .try_send(SessionEvent::ToClient(ServerMessage::MatchStarted {
                match_id: self.match_id.clone(),
                side,
                opponent_name,
                rejoin_token: client.rejoin_token.clone(),
            }));
        if !self.paused() {
            self.resume(now);
        }
        self.broadcast_state(now)
    }

    /// Nobody is away any more: a paused duel's time limit runs again
    /// (D14). A running duel (takeover) is left as it is.
    fn resume(&mut self, now: Instant) {
        if let MatchPhase::Duel {
            ends_at: ends_at @ None,
            time_left,
            ..
        } = &mut self.phase
        {
            *ends_at = Some(now + *time_left);
            self.runs += 1;
        }
    }

    fn side_of(&self, session_id: &str) -> Option<Color> {
        self.clients
            .values()
            .find(|c| c.session_id == session_id)
            .map(|c| c.side)
    }

    fn client_mut(&mut self, session_id: &str) -> Option<&mut Client> {
        self.clients
            .values_mut()
            .find(|c| c.session_id == session_id)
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
        self.runs += 1;
        self.phase = MatchPhase::Duel {
            mv,
            attacker,
            defender,
            ends_at: Some(now + DUEL_TIME_LIMIT),
            time_left: DUEL_TIME_LIMIT,
            duel: Duel::new(attacker.kind, defender.kind),
        };
        for client in self.clients.values_mut() {
            let net_id = self.next_net_id;
            self.next_net_id += 1;
            let (pos, yaw) = client.spawn_point();
            let role = role_of(client.side, &attacker);
            let piece = match role {
                DuelRole::Attacker => attacker,
                DuelRole::Defender => defender,
            };
            let entity = self.world.spawn((
                NetId(net_id),
                Transform { pos, yaw },
                Player {
                    name: client.name.clone(),
                    role,
                    piece,
                },
            ));
            client.body = Some((entity, net_id));
            client.pending.clear();
            client.away_since = None;
            client.grace_left = GRACE_PERIOD;
        }
        self.broadcast_state(now)
    }

    /// The duel is decided: tell both, apply it to the board (D8, D10).
    fn end_duel(&mut self, outcome: Outcome, now: Instant) -> Flow {
        let MatchPhase::Duel { mv, .. } = std::mem::replace(&mut self.phase, MatchPhase::Chess)
        else {
            return Flow::Continue;
        };
        for client in self.clients.values_mut() {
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
            if let Some((entity, _)) = client.body.take() {
                let _ = self.world.despawn(entity);
            }
            client.pending.clear();
        }
        let winner = match outcome.winner {
            DuelRole::Attacker => DuelWinner::Attacker,
            DuelRole::Defender => DuelWinner::Defender,
        };
        self.game
            .play(&mv, Some(winner))
            .expect("the duel's capture was checked legal");
        self.after_move(now)
    }

    /// One fixed FPS tick: apply inputs, shoot, send each seat a snapshot.
    fn on_tick(&mut self, now: Instant) -> Flow {
        if let Flow::End(result) = self.before(now) {
            return Flow::End(result);
        }
        let MatchPhase::Duel {
            attacker,
            duel,
            ends_at: Some(_),
            ..
        } = &mut self.phase
        else {
            return Flow::Continue;
        };
        self.tick += 1;
        let mut attacker_pos = [0.0; 3];
        let mut defender_pos = [0.0; 3];
        let mut net_ids = [0; 2];
        for client in self.clients.values_mut() {
            let Some((entity, net_id)) = client.body else {
                continue;
            };
            let role = role_of(client.side, attacker);
            let applied = systems::apply_inputs(
                &mut self.world,
                entity,
                &mut client.pending,
                &mut client.ack_input_seq,
                TICK_DT,
            );
            if let Some(frame) = applied.last {
                duel.aim(role, &frame, applied.reload);
            }
            if let Ok(t) = self.world.get::<&Transform>(entity) {
                match role {
                    DuelRole::Attacker => attacker_pos = t.pos,
                    DuelRole::Defender => defender_pos = t.pos,
                }
            }
            net_ids[role_index(role)] = net_id;
        }
        let step = duel.tick(attacker_pos, defender_pos);
        if let Some(outcome) = step.outcome {
            return self.end_duel(outcome, now);
        }
        let entities = systems::snapshot(&self.world, |role| duel.view(role));
        let net_id = |role| net_ids[role_index(role)];
        let shots: Vec<ShotEvent> = step
            .shots
            .iter()
            .map(|s| ShotEvent {
                shooter: net_id(s.shooter),
                origin: s.origin,
                dir: s.dir,
                hit: s.hit.then(|| net_id(other_role(s.shooter))),
                damage: s.damage,
            })
            .collect();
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
                        ack_input_seq: client.ack_input_seq,
                        entities: entities.clone(),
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

fn role_index(role: DuelRole) -> usize {
    match role {
        DuelRole::Attacker => 0,
        DuelRole::Defender => 1,
    }
}

fn other_role(role: DuelRole) -> DuelRole {
    match role {
        DuelRole::Attacker => DuelRole::Defender,
        DuelRole::Defender => DuelRole::Attacker,
    }
}

/// `side`'s role in a duel whose attacking piece is `attacker`.
fn role_of(side: Color, attacker: &Piece) -> DuelRole {
    if side == attacker.color {
        DuelRole::Attacker
    } else {
        DuelRole::Defender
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

/// A send failed because the session is gone (not merely full).
fn is_gone<T>(result: &Result<(), mpsc::error::TrySendError<T>>) -> bool {
    matches!(result, Err(mpsc::error::TrySendError::Closed(_)))
}

#[cfg(test)]
mod tests;
