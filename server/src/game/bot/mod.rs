//! A **Bot** (plan bot, ADR-0015): a virtual seat. Its task reads the
//! same `SessionEvent`s a player's session gets and answers with the same
//! `MatchCommand`s, so the match never plays differently against it.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use rand::{rngs::StdRng, Rng, SeedableRng};
use shared::{
    chess::{Board, ChessMove, Color},
    protocol::{Difficulty, DuelRole, PhaseView, ServerMessage},
    ticks,
};
use tokio::{
    sync::mpsc,
    task::JoinHandle,
    time::{sleep_until, Instant},
};

use super::{MatchCommand, MatchHandle, Seat, SessionEvent};

pub mod chess;
pub mod difficulty;
pub mod duel;
#[cfg(test)]
pub mod sim;

use chess::{choose, duel_odds, think_budget, DuelTally, Mirror, Think};
use duel::{DuelBrain, DuelSetup};

/// The bot's event queue: as deep as a player's session's (D10: it drains
/// it continuously, so it is never stalled).
const EVENT_BUFFER: usize = ticks(2133) as usize;

/// The shortest and longest wait before a chess move (plan bot D4: a
/// readable pace), never more than a twentieth of its clock.
const PACE_MS: (u64, u64) = (400, 900);

/// The bot's seat for a match, and its task. The seat's name is `Bot`; its
/// rejoin token is never registered (D9b). Must run inside tokio.
pub fn spawn(level: Difficulty, seed: u64) -> (Seat, JoinHandle<()>) {
    let (tx, rx) = mpsc::channel(EVENT_BUFFER);
    let session_id = format!("bot-{}", uuid::Uuid::new_v4());
    let seat = Seat {
        session_id: session_id.clone(),
        name: "Bot".into(),
        tx,
        rejoin_token: uuid::Uuid::new_v4().to_string(),
        account: None,
        bot: Some(level),
    };
    let bot = Bot {
        session_id,
        level,
        rng: StdRng::seed_from_u64(seed),
        handle: None,
        side: Color::White,
        increment: Duration::ZERO,
        seq: 0,
        mirror: Mirror::new(),
        tally: DuelTally::default(),
        duel: None,
        asked: None,
        rejected: 0,
        thinking: None,
    };
    (seat, tokio::spawn(bot.run(rx)))
}

/// The running duel: the bot's role and its duelist.
struct DuelSeat {
    role: DuelRole,
    brain: DuelBrain,
}

/// The chess position the bot is to move in, its legal moves and its clock.
struct Asked {
    board: Board,
    side_to_move: Color,
    legal_moves: Vec<ChessMove>,
    left: Duration,
}

/// A running search, and the flag that stops it early.
struct Thinking {
    task: JoinHandle<Option<ChessMove>>,
    cancel: Arc<AtomicBool>,
}

impl Thinking {
    /// Stop it: the async side at once, the blocking search at its next check.
    fn stop(self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.task.abort();
    }
}

/// Rejections in a row searched again before the first legal move is played
/// (plan bot edge cases).
const REJECTIONS_SEARCHED: usize = 2;

struct Bot {
    session_id: String,
    level: Difficulty,
    rng: StdRng,
    /// The current match, from `Assigned` (D1).
    handle: Option<MatchHandle>,
    side: Color,
    /// The match's **Increment**, from `MatchStarted`.
    increment: Duration,
    /// Input sequence: counts up for the bot's whole life (D13).
    seq: u32,
    mirror: Mirror,
    /// Its duels this match, for Hard's **Duel odds** (plan bot D5).
    tally: DuelTally,
    duel: Option<DuelSeat>,
    asked: Option<Asked>,
    /// `MoveRejected`s in a row for the current position.
    rejected: usize,
    /// The search for `asked`, at most one at a time (D1 lifecycle).
    thinking: Option<Thinking>,
}

/// What woke the bot.
// Built and matched at once, one per wake: boxing would only allocate.
#[allow(clippy::large_enum_variant)]
enum Wake {
    Event(Option<SessionEvent>),
    Thought(Option<ChessMove>),
}

impl Bot {
    async fn run(mut self, mut rx: mpsc::Receiver<SessionEvent>) {
        loop {
            let wake = tokio::select! {
                event = rx.recv() => Wake::Event(event),
                mv = thought(&mut self.thinking) => Wake::Thought(mv),
            };
            let go_on = match wake {
                Wake::Event(None) | Wake::Event(Some(SessionEvent::Replaced)) => false,
                Wake::Event(Some(SessionEvent::Assigned(handle, side))) => {
                    self.reset(handle, side);
                    true
                }
                Wake::Event(Some(SessionEvent::ToClient(msg))) => self.on_message(msg).await,
                Wake::Thought(mv) => {
                    self.thinking = None;
                    self.play(mv).await;
                    true
                }
            };
            if !go_on {
                break;
            }
        }
        if let Some(t) = self.thinking.take() {
            t.stop();
        }
        tracing::debug!(bot = %self.session_id, "bot stopped");
    }

    /// A new match (incl. a rematch on the same channel): everything but
    /// `seq` starts over (D1 lifecycle).
    fn reset(&mut self, handle: MatchHandle, side: Color) {
        self.handle = Some(handle);
        self.side = side;
        self.mirror = Mirror::new();
        self.tally = DuelTally::default();
        self.duel = None;
        self.asked = None;
        self.rejected = 0;
        if let Some(t) = self.thinking.take() {
            t.stop();
        }
    }

    /// `false` once the pairing has closed.
    async fn on_message(&mut self, msg: ServerMessage) -> bool {
        match msg {
            ServerMessage::MatchStarted { time_control, .. } => {
                self.increment = time_control.increment();
                true
            }
            ServerMessage::MatchState {
                phase,
                board,
                side_to_move,
                clocks,
                legal_moves,
                draw_offer,
                last_move,
                ..
            } => {
                if draw_offer == Some(self.side.opposite()) {
                    self.command(|session_id| MatchCommand::DeclineDraw { session_id })
                        .await;
                }
                match phase {
                    PhaseView::Duel {
                        attacker,
                        defender,
                        arena,
                        entity_id,
                        spawn_pos,
                        spawn_yaw,
                        countdown_ms,
                        weapon,
                        ..
                    } => match &mut self.duel {
                        // A resent state (pause, rejoin, draw offer): same duel.
                        Some(duel) => duel.brain.countdown(countdown_ms),
                        None => {
                            let (role, piece) = if attacker.color == self.side {
                                (DuelRole::Attacker, attacker.kind)
                            } else {
                                (DuelRole::Defender, defender.kind)
                            };
                            let setup = DuelSetup {
                                arena,
                                me: entity_id,
                                piece,
                                weapon,
                                spawn_pos,
                                spawn_yaw,
                                countdown_ms,
                            };
                            let brain = DuelBrain::new(setup, self.level, self.rng.gen());
                            self.duel = Some(DuelSeat { role, brain });
                        }
                    },
                    PhaseView::Chess => {
                        self.duel = None;
                        self.mirror.state(&board, side_to_move, last_move);
                        let left = match self.side {
                            Color::White => clocks.white_ms,
                            Color::Black => clocks.black_ms,
                        };
                        self.on_chess(
                            board,
                            side_to_move,
                            legal_moves,
                            Duration::from_millis(left),
                        );
                    }
                }
                true
            }
            ServerMessage::MoveRejected { .. } => {
                self.rejected().await;
                true
            }
            ServerMessage::Snapshot {
                tick,
                entities,
                shots,
                ..
            } => {
                if let Some(duel) = &mut self.duel {
                    self.seq += 1;
                    let mut frame = duel.brain.on_snapshot(&entities, &shots);
                    frame.seq = self.seq;
                    frame.view_tick = tick;
                    self.command(|session_id| MatchCommand::Input { session_id, frame })
                        .await;
                }
                true
            }
            ServerMessage::DuelEnded { winner, .. } => {
                if let Some(duel) = self.duel.take() {
                    if duel.role == winner {
                        self.tally.won += 1;
                    } else {
                        self.tally.lost += 1;
                    }
                }
                self.mirror.duel_ended(winner);
                true
            }
            ServerMessage::RematchOffered { by } => {
                if by != self.side {
                    self.command(|session_id| MatchCommand::AcceptRematch { session_id })
                        .await;
                }
                true
            }
            ServerMessage::RematchClosed => false,
            _ => true,
        }
    }

    /// On its turn, once per position (a resent state asks nothing new):
    /// think about it. Any other position drops a running search.
    fn on_chess(
        &mut self,
        board: Board,
        side_to_move: Color,
        legal_moves: Vec<ChessMove>,
        left: Duration,
    ) {
        let mine = side_to_move == self.side && !legal_moves.is_empty();
        let same = self
            .asked
            .as_ref()
            .is_some_and(|a| a.board == board && a.side_to_move == side_to_move);
        // The same position resent (a draw offer, a rejoin): nothing new to
        // think about; its slightly older `left` clock is good enough.
        if same {
            return;
        }
        if let Some(t) = self.thinking.take() {
            t.stop();
        }
        self.asked = mine.then_some(Asked {
            board,
            side_to_move,
            legal_moves,
            left,
        });
        self.rejected = 0;
        self.think();
    }

    /// The match refused its move: think again (with its pace, never at
    /// once); past `REJECTIONS_SEARCHED`, play the first legal move; past
    /// that, wait for a new state.
    async fn rejected(&mut self) {
        self.rejected += 1;
        if self.rejected <= REJECTIONS_SEARCHED {
            self.think();
        } else if self.rejected == REJECTIONS_SEARCHED + 1 {
            // `asked` exists only with legal moves (`on_chess`'s `mine`).
            let first = self.asked.as_ref().map(|a| a.legal_moves[0]);
            self.propose(first).await;
        }
    }

    /// Search the asked position on a blocking thread, answering no sooner
    /// than the pace.
    fn think(&mut self) {
        let Some(asked) = &self.asked else { return };
        if let Some(t) = self.thinking.take() {
            t.stop();
        }
        let level = self.level;
        let game = self.mirror.game().clone();
        let budget = think_budget(level, asked.left, self.increment);
        let pace =
            Duration::from_millis(self.rng.gen_range(PACE_MS.0..=PACE_MS.1)).min(asked.left / 20);
        let seed: u64 = self.rng.gen();
        let tally = self.tally;
        let earliest = Instant::now() + pace;
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let task = tokio::spawn(async move {
            let found = tokio::task::spawn_blocking(move || {
                let l = difficulty::chess(level);
                let odds = move |a, d, attacks| duel_odds(a, d, attacks, l.learns.then_some(tally));
                let think = Think {
                    depth: l.depth,
                    noise_cp: l.noise_cp,
                    deadline: Some(std::time::Instant::now() + budget),
                    odds: l.odds.then_some(&odds as &chess::Odds),
                    cancel: Some(&stop),
                };
                choose(&game, &think, &mut StdRng::seed_from_u64(seed))
            })
            .await;
            sleep_until(earliest).await;
            found.unwrap_or_else(|e| {
                tracing::warn!("bot search failed: {e}");
                None
            })
        });
        self.thinking = Some(Thinking { task, cancel });
    }

    /// Play a finished search's move, if the position still asks for one; a
    /// move the state does not offer (the mirror drifted) becomes its first.
    async fn play(&mut self, mv: Option<ChessMove>) {
        let Some(asked) = &self.asked else { return };
        let mv = mv
            .filter(|m| asked.legal_moves.contains(m))
            .unwrap_or(asked.legal_moves[0]);
        self.propose(Some(mv)).await;
    }

    async fn propose(&mut self, mv: Option<ChessMove>) {
        if let Some(mv) = mv {
            self.command(|session_id| MatchCommand::ProposeMove { session_id, mv })
                .await;
        }
    }

    /// Send a command to the current match; a stopped match is ignored (its
    /// channel closing ends the bot).
    async fn command(&self, make: impl FnOnce(String) -> MatchCommand) {
        if let Some(handle) = &self.handle {
            let _ = handle.send(make(self.session_id.clone())).await;
        }
    }
}

/// The running search's answer; never resolves while none runs.
async fn thought(thinking: &mut Option<Thinking>) -> Option<ChessMove> {
    match thinking {
        Some(t) => (&mut t.task).await.ok().flatten(),
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests;
