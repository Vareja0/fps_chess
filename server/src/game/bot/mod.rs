//! A **Bot** (plan bot, ADR-0015): a virtual seat. Its task reads the
//! same `SessionEvent`s a player's session gets and answers with the same
//! `MatchCommand`s, so the match never plays differently against it.

use shared::{
    chess::{Board, ChessMove, Color},
    protocol::{Difficulty, InputFrame, NetId, PhaseView, ServerMessage},
    ticks,
};
use tokio::{sync::mpsc, task::JoinHandle};

use super::{MatchCommand, MatchHandle, Seat, SessionEvent};

pub mod chess;

/// The bot's event queue: as deep as a player's session's (D10: it drains
/// it continuously, so it is never stalled).
const EVENT_BUFFER: usize = ticks(2133) as usize;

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
        seed,
        handle: None,
        side: Color::White,
        seq: 0,
        duel: None,
        asked: None,
        rejected: 0,
    };
    (seat, tokio::spawn(bot.run(rx)))
}

/// What the bot fights with in the running duel.
struct DuelSeat {
    #[allow(dead_code)]
    entity_id: NetId,
    yaw: f32,
}

/// The chess position the bot last proposed a move for, and its legal moves.
struct Asked {
    board: Board,
    side_to_move: Color,
    legal_moves: Vec<ChessMove>,
}

struct Bot {
    session_id: String,
    #[allow(dead_code)]
    level: Difficulty,
    #[allow(dead_code)]
    seed: u64,
    /// The current match, from `Assigned` (D1).
    handle: Option<MatchHandle>,
    side: Color,
    /// Input sequence: counts up for the bot's whole life (D13).
    seq: u32,
    duel: Option<DuelSeat>,
    asked: Option<Asked>,
    /// `MoveRejected`s in a row for the current position.
    rejected: usize,
}

impl Bot {
    async fn run(mut self, mut rx: mpsc::Receiver<SessionEvent>) {
        while let Some(event) = rx.recv().await {
            let go_on = match event {
                SessionEvent::Assigned(handle, side) => {
                    self.reset(handle, side);
                    true
                }
                SessionEvent::Replaced => false,
                SessionEvent::ToClient(msg) => self.on_message(msg).await,
            };
            if !go_on {
                break;
            }
        }
        tracing::debug!(bot = %self.session_id, "bot stopped");
    }

    /// A new match (incl. a rematch on the same channel): everything but
    /// `seq` starts over (D1 lifecycle).
    fn reset(&mut self, handle: MatchHandle, side: Color) {
        self.handle = Some(handle);
        self.side = side;
        self.duel = None;
        self.asked = None;
        self.rejected = 0;
    }

    /// `false` once the pairing has closed.
    async fn on_message(&mut self, msg: ServerMessage) -> bool {
        match msg {
            ServerMessage::MatchState {
                phase,
                board,
                side_to_move,
                legal_moves,
                draw_offer,
                ..
            } => {
                if draw_offer == Some(self.side.opposite()) {
                    self.command(|session_id| MatchCommand::DeclineDraw { session_id })
                        .await;
                }
                match phase {
                    PhaseView::Duel {
                        entity_id,
                        spawn_yaw,
                        ..
                    } => {
                        if self.duel.is_none() {
                            self.duel = Some(DuelSeat {
                                entity_id,
                                yaw: spawn_yaw,
                            });
                        }
                    }
                    PhaseView::Chess => {
                        self.duel = None;
                        self.on_chess(board, side_to_move, legal_moves).await;
                    }
                }
                true
            }
            ServerMessage::MoveRejected { .. } => {
                self.rejected += 1;
                self.propose().await;
                true
            }
            ServerMessage::Snapshot { tick, .. } => {
                if let Some(duel) = &self.duel {
                    self.seq += 1;
                    let mut frame = InputFrame::neutral(self.seq, duel.yaw, 0.0);
                    frame.view_tick = tick;
                    self.command(|session_id| MatchCommand::Input { session_id, frame })
                        .await;
                }
                true
            }
            ServerMessage::DuelEnded { .. } => {
                self.duel = None;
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

    /// On its turn, once per position (a resent state asks nothing new).
    async fn on_chess(&mut self, board: Board, side_to_move: Color, legal_moves: Vec<ChessMove>) {
        if side_to_move != self.side || legal_moves.is_empty() {
            return;
        }
        let same = self
            .asked
            .as_ref()
            .is_some_and(|a| a.board == board && a.side_to_move == side_to_move);
        if same {
            return;
        }
        self.asked = Some(Asked {
            board,
            side_to_move,
            legal_moves,
        });
        self.rejected = 0;
        self.propose().await;
    }

    /// Propose a move for the asked position; after a rejection, the next
    /// legal move in order (edge cases: never stall).
    async fn propose(&mut self) {
        let Some(asked) = &self.asked else { return };
        let mv = asked.legal_moves[self.rejected % asked.legal_moves.len()];
        self.command(|session_id| MatchCommand::ProposeMove { session_id, mv })
            .await;
    }

    /// Send a command to the current match; a stopped match is ignored (its
    /// channel closing ends the bot).
    async fn command(&self, make: impl FnOnce(String) -> MatchCommand) {
        if let Some(handle) = &self.handle {
            let _ = handle.send(make(self.session_id.clone())).await;
        }
    }
}

#[cfg(test)]
mod tests;
