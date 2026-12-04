//! A **Practice range** session (plan practice-range, ADR-0014): one task
//! per session ticking a practice `Duel` against the **Target dummy**. No
//! chess, no rating, no storage: it never records anything (T8).

use shared::{
    arena::Arena,
    chess::{Board, Color, PieceKind},
    protocol::{Clocks, InputFrame, PracticeMode, ServerMessage},
};
use tokio::{sync::mpsc, time::Instant};

use crate::metrics::Metrics;

use super::{
    duel::{Duel, PracticeStats, Tick},
    duel_phase, duel_ticker, SessionEvent, STATE_RESERVE,
};

/// What a session tells its practice.
#[derive(Debug)]
pub enum PracticeCommand {
    Input(InputFrame),
    SetMode(PracticeMode),
    Leave,
}

/// The session's way to its practice task; dropping it stops the task.
pub struct PracticeHandle {
    tx: mpsc::Sender<PracticeCommand>,
}

impl PracticeHandle {
    pub async fn send(&self, cmd: PracticeCommand) {
        // Never blocks for long: the task only awaits in its three opening
        // sends, and drains commands every loop otherwise. A stopped task
        // says so through the event channel closing.
        let _ = self.tx.send(cmd).await;
    }

    /// The practice task has stopped (T7).
    #[cfg(test)]
    pub async fn closed(&self) {
        self.tx.closed().await
    }
}

/// Start a practice as `piece` in `arena` for the session behind `events`
/// (practice-range D11): `practice_started`, the first stats, the duel's
/// `match_state`, then a snapshot every tick. Must run inside tokio.
pub fn spawn(
    name: String,
    piece: PieceKind,
    arena: Arena,
    events: mpsc::Sender<SessionEvent>,
    metrics: Metrics,
) -> PracticeHandle {
    let (tx, rx) = mpsc::channel(64);
    // Live for the task's life (plan observability D4).
    let live = metrics.practice_live();
    tokio::spawn(async move {
        let _live = live;
        run(name, piece, arena, events, rx).await
    });
    PracticeHandle { tx }
}

async fn run(
    name: String,
    piece: PieceKind,
    arena: Arena,
    events: mpsc::Sender<SessionEvent>,
    mut rx: mpsc::Receiver<PracticeCommand>,
) {
    let arena_name = arena.name.clone();
    let now = Instant::now();
    let mut duel = Duel::practice(piece, name, arena, now);
    let mut stats = duel.practice_stats().unwrap_or_default();
    let opening = [
        ServerMessage::PracticeStarted {
            piece,
            arena: arena_name,
        },
        stats_message(stats),
        state(&duel, now),
    ];
    for msg in opening {
        if events.send(SessionEvent::ToClient(msg)).await.is_err() {
            return;
        }
    }
    let mut ticker = duel_ticker();
    let mut tick: u64 = 0;
    loop {
        tokio::select! {
            cmd = rx.recv() => match cmd {
                None | Some(PracticeCommand::Leave) => return,
                Some(PracticeCommand::Input(frame)) => duel.input(Color::White, frame),
                Some(PracticeCommand::SetMode(mode)) => duel.set_mode(mode),
            },
            _ = ticker.tick() => {
                if events.is_closed() {
                    return;
                }
                tick += 1;
                let Tick::Snapshot { entities, shots } = duel.tick(tick, Instant::now()) else {
                    // A practice never ends by itself (D3b).
                    continue;
                };
                // Keep room for the stats; a full queue is just slow (as a match).
                if events.capacity() > STATE_RESERVE {
                    let _ = events.try_send(SessionEvent::ToClient(ServerMessage::Snapshot {
                        tick,
                        ack_input_seq: duel.ack(Color::White),
                        entities: duel.visible_to(Color::White, &entities),
                        shots,
                    }));
                }
                let now_stats = duel.practice_stats().unwrap_or_default();
                // Only a delivered update counts: a full queue retries next tick.
                if now_stats != stats
                    && events
                        .try_send(SessionEvent::ToClient(stats_message(now_stats)))
                        .is_ok()
                {
                    stats = now_stats;
                }
            }
        }
    }
}

fn stats_message(s: PracticeStats) -> ServerMessage {
    ServerMessage::PracticeStats {
        shots: s.shots,
        hits: s.hits,
        last_ttk_ms: s.last_ttk.map(|d| d.as_millis() as u64),
        best_ttk_ms: s.best_ttk.map(|d| d.as_millis() as u64),
    }
}

/// The practice's one `match_state` (practice-range D11): a duel phase, no
/// board, no clocks.
fn state(duel: &Duel, now: Instant) -> ServerMessage {
    ServerMessage::MatchState {
        phase: duel_phase(duel.view(Color::White, now), None),
        board: Board::empty(),
        side_to_move: Color::White,
        clocks: Clocks {
            white_ms: 0,
            black_ms: 0,
            running: None,
        },
        legal_moves: Vec::new(),
        draw_offer: None,
        check: None,
        last_move: None,
        opponent_away_ms: None,
        moves: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::{timeout, Duration};

    // G6 (plan observability): a practice is live while its session is there.
    #[tokio::test]
    async fn a_practice_is_counted_while_it_runs() {
        let metrics = crate::metrics::Metrics::default();
        let (tx, rx) = mpsc::channel(256);
        let handle = spawn(
            "neo".into(),
            PieceKind::Rook,
            shared::arena::crypt(),
            tx,
            metrics.clone(),
        );
        tokio::task::yield_now().await;
        assert_eq!(metrics.practices_live(), 1);
        drop(rx);
        timeout(Duration::from_secs(2), handle.closed())
            .await
            .expect("stopped");
        assert_eq!(metrics.practices_live(), 0);
    }

    // T7, T8: the task stops when its session is gone; `spawn` takes no
    // storage, so a practice can never record a match.
    #[tokio::test]
    async fn a_practice_stops_when_its_session_is_gone() {
        let (tx, mut rx) = mpsc::channel(256);
        let handle = spawn(
            "neo".into(),
            PieceKind::Rook,
            shared::arena::crypt(),
            tx,
            Default::default(),
        );
        assert!(matches!(
            rx.recv().await,
            Some(SessionEvent::ToClient(
                ServerMessage::PracticeStarted { .. }
            ))
        ));
        drop(rx);
        timeout(Duration::from_secs(2), handle.closed())
            .await
            .expect("the task stopped");
    }
}
