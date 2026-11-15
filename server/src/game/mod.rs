//! Match: one tokio task per match, owning the chess game, the chess clocks
//! and (during duels) the FPS world. Server is authoritative; clients only
//! propose moves and send inputs. Plan: docs/plans/match-phases.md.
//!
//! On start each seat gets `Assigned`, `MatchStarted`, then a `MatchState`.

use std::{
    collections::{HashMap, VecDeque},
    f32::consts::PI,
};

use shared::{
    chess::{ChessMove, Color, GameResult, ResultReason},
    protocol::{self, InputFrame, PhaseView, RejectReason, ServerMessage},
};
use tokio::{
    sync::mpsc,
    time::{Duration, Instant},
};

use crate::rules::{ChessGame, DuelWinner, MoveError, MoveKind};

// The FPS world is used only by duels (#5 slice 5).
#[allow(dead_code)]
pub mod components;
#[allow(dead_code)]
mod systems;

/// White starts behind rank 1 (-z) facing the board (+z, yaw PI).
#[allow(dead_code)] // used by duels (#5 slice 5)
const WHITE_SPAWN: ([f32; 3], f32) = ([0.0, 0.0, -20.0], PI);
/// Black starts behind rank 8 (+z) facing the board (-z, yaw 0).
#[allow(dead_code)] // used by duels (#5 slice 5)
const BLACK_SPAWN: ([f32; 3], f32) = ([0.0, 0.0, 20.0], 0.0);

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
}

/// What a match (or the matchmaker) sends to a session.
// Nearly every event is `ToClient`, so boxing it would not save memory.
#[allow(clippy::large_enum_variant)]
pub enum SessionEvent {
    /// Forward this message to the client.
    ToClient(ServerMessage),
    /// You are in this match, playing this side; send commands to it.
    Assigned(MatchHandle, Color),
}

/// A player taking one side of a match.
pub struct Seat {
    pub session_id: String,
    pub name: String,
    pub tx: mpsc::Sender<SessionEvent>,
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
}

/// How long an ending match waits to deliver `MatchEnded` to a slow client.
const MATCH_ENDED_TIMEOUT: Duration = Duration::from_secs(1);

/// Per-seat bookkeeping.
struct Client {
    side: Color,
    name: String,
    tx: mpsc::Sender<SessionEvent>,
    #[allow(dead_code)] // used by duels (#5 slice 5)
    pending: VecDeque<InputFrame>,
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

fn other(side: Color) -> Color {
    match side {
        Color::White => Color::Black,
        Color::Black => Color::White,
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

enum MatchPhase {
    Chess,
}

/// What the loop does after handling something.
enum Flow {
    Continue,
    /// Game over: tell whoever is left (`None` = nobody to tell).
    End(Option<GameResult>),
}

pub struct Match {
    match_id: String,
    game: ChessGame,
    phase: MatchPhase,
    clocks: Clocks,
    draw_offer: Option<Color>,
    clients: HashMap<String, Client>,
}

impl Match {
    pub fn new(match_id: String, white: Seat, black: Seat) -> Self {
        let mut m = Self {
            match_id,
            game: ChessGame::new(),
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
            seat.session_id,
            Client {
                side,
                name: seat.name,
                tx: seat.tx,
                pending: VecDeque::new(),
            },
        );
    }

    async fn run(mut self, mut rx: mpsc::Receiver<MatchCommand>, handle: MatchHandle) {
        self.clocks.start(Color::White, Instant::now());
        let mut flow = self.announce(handle);
        while let Flow::Continue = flow {
            let flag = self.clocks.deadline();
            flow = tokio::select! {
                biased;
                cmd = rx.recv() => match cmd {
                    Some(cmd) => self.handle(cmd, Instant::now()),
                    None => Flow::End(None),
                },
                _ = sleep_until_opt(flag) => self.check_flag(Instant::now()),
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
        for (session_id, client) in &self.clients {
            let opponent_name = self
                .clients
                .values()
                .find(|c| c.side != client.side)
                .map(|c| c.name.clone())
                .unwrap_or_default();
            let assigned = client
                .tx
                .try_send(SessionEvent::Assigned(handle.clone(), client.side));
            let started = client
                .tx
                .try_send(SessionEvent::ToClient(ServerMessage::MatchStarted {
                    match_id: self.match_id.clone(),
                    side: client.side,
                    opponent_name,
                }));
            if is_gone(&assigned) || is_gone(&started) {
                gone.push(session_id.clone());
            }
        }
        let flow = self.remove(gone);
        if let Flow::Continue = flow {
            self.broadcast_state(Instant::now())
        } else {
            flow
        }
    }

    /// The state as `client` sees it.
    fn state_for(&self, client: &Client, now: Instant) -> ServerMessage {
        let to_move = self.game.side_to_move();
        let legal_moves = match self.phase {
            MatchPhase::Chess if client.side == to_move => self.game.legal_moves(),
            _ => Vec::new(),
        };
        ServerMessage::MatchState {
            phase: PhaseView::Chess,
            board: self.game.board(),
            side_to_move: to_move,
            clocks: self.clocks.view(now),
            legal_moves,
            draw_offer: self.draw_offer,
        }
    }

    /// Send each seat its `MatchState` (D17, D25).
    fn broadcast_state(&mut self, now: Instant) -> Flow {
        let mut gone = Vec::new();
        for (session_id, client) in &self.clients {
            let msg = SessionEvent::ToClient(self.state_for(client, now));
            if client.tx.try_send(msg).is_err() {
                gone.push(session_id.clone());
            }
        }
        self.remove(gone)
    }

    /// Players who left or whose session is gone forfeit (D1, D25).
    fn remove(&mut self, gone: Vec<String>) -> Flow {
        if gone.is_empty() {
            return Flow::Continue;
        }
        for session_id in &gone {
            self.clients.remove(session_id);
        }
        match self.clients.values().next() {
            Some(winner) => Flow::End(Some(GameResult {
                winner: Some(winner.side),
                reason: ResultReason::OpponentLeft,
            })),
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
            Some(side) => Flow::End(Some(GameResult {
                winner: Some(other(side)),
                reason: ResultReason::Timeout,
            })),
            None => Flow::Continue,
        }
    }

    fn handle(&mut self, cmd: MatchCommand, now: Instant) -> Flow {
        // The flag is checked before anything else is applied (D18).
        if let Flow::End(result) = self.check_flag(now) {
            return Flow::End(result);
        }
        match cmd {
            // No FPS world outside duels: inputs are dropped (D9).
            MatchCommand::Input { .. } => Flow::Continue,
            MatchCommand::Leave { session_id } => {
                if self.clients.contains_key(&session_id) {
                    self.remove(vec![session_id])
                } else {
                    Flow::Continue
                }
            }
            MatchCommand::ProposeMove { session_id, mv } => self.propose(&session_id, mv, now),
        }
    }

    fn propose(&mut self, session_id: &str, mv: ChessMove, now: Instant) -> Flow {
        let Some(client) = self.clients.get(session_id) else {
            return Flow::Continue;
        };
        let side = client.side;
        if side != self.game.side_to_move() {
            return self.reject(session_id, RejectReason::NotYourTurn);
        }
        let duel = match self.game.check_move(&mv) {
            Ok(MoveKind::Quiet | MoveKind::KingCapture) => None,
            // Stand-in until the duel phase lands (#5 slice 5): attacker wins.
            Ok(MoveKind::Capture { .. }) => Some(DuelWinner::Attacker),
            Err(MoveError::Illegal) => return self.reject(session_id, RejectReason::Illegal),
            Err(e) => unreachable!("match never sees {e:?}"),
        };
        self.game
            .play(&mv, duel)
            .expect("move was checked legal just above");
        self.clocks.stop(now);
        if let Some(result) = self.game.result() {
            // Final board first (D27); the rules result stands even if a
            // seat can no longer receive it.
            let _ = self.broadcast_state(now);
            return Flow::End(Some(result));
        }
        self.clocks.start(self.game.side_to_move(), now);
        self.broadcast_state(now)
    }

    fn reject(&mut self, session_id: &str, reason: RejectReason) -> Flow {
        let Some(client) = self.clients.get(session_id) else {
            return Flow::Continue;
        };
        let msg = SessionEvent::ToClient(ServerMessage::MoveRejected { reason });
        if client.tx.try_send(msg).is_err() {
            return self.remove(vec![session_id.to_string()]);
        }
        Flow::Continue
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
