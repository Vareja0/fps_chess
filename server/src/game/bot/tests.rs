//! The bot task against a real `Match` (plan bot T1–T6): a human seat's
//! event channel on one side, `spawn`'s seat on the other. Time is paused.

use super::*;
use crate::game::{Match, MatchCommand, MatchHandle, Seat, SessionEvent};
use shared::{
    chess::{ChessMove, Color, PieceKind, Square},
    protocol::{Difficulty, ServerMessage},
};
use tokio::{
    sync::mpsc,
    time::{timeout, Duration},
};

type Rx = mpsc::Receiver<SessionEvent>;

fn human() -> (Seat, Rx) {
    let (tx, rx) = mpsc::channel(256);
    let seat = Seat {
        session_id: "h".into(),
        name: "alice".into(),
        tx,
        rejoin_token: "token-h".into(),
        account: None,
        bot: None,
    };
    (seat, rx)
}

fn sq(name: &str) -> Square {
    let b = name.as_bytes();
    Square::new(b[0] - b'a', b[1] - b'1').expect("square")
}

fn mv(uci: &str) -> ChessMove {
    ChessMove {
        from: sq(&uci[0..2]),
        to: sq(&uci[2..4]),
        promotion: uci.chars().nth(4).map(|_| PieceKind::Queen),
    }
}

/// A match with the human on `human_side` against a Normal bot.
fn start(human_side: Color) -> (MatchHandle, Rx, tokio::task::JoinHandle<()>) {
    let (h, rx) = human();
    let (bot, task) = spawn(Difficulty::Normal, 7);
    let (white, black) = match human_side {
        Color::White => (h, bot),
        Color::Black => (bot, h),
    };
    (Match::new("m1".into(), white, black).spawn(), rx, task)
}

async fn next_msg(rx: &mut Rx) -> ServerMessage {
    loop {
        let event = timeout(Duration::from_secs(30), rx.recv())
            .await
            .expect("timed out waiting for an event")
            .expect("event channel closed");
        if let SessionEvent::ToClient(msg) = event {
            return msg;
        }
    }
}

/// The next `MatchState` (skipping snapshots and others).
async fn next_state(rx: &mut Rx) -> ServerMessage {
    loop {
        let msg = next_msg(rx).await;
        if matches!(msg, ServerMessage::MatchState { .. }) {
            return msg;
        }
    }
}

fn last_move(state: &ServerMessage) -> Option<ChessMove> {
    match state {
        ServerMessage::MatchState { last_move, .. } => *last_move,
        _ => None,
    }
}

async fn propose(h: &MatchHandle, uci: &str) {
    h.send(MatchCommand::ProposeMove {
        session_id: "h".into(),
        mv: mv(uci),
    })
    .await
    .unwrap();
}

/// Waits for a state whose last move is not `after`, i.e. the bot moved.
async fn bot_moves(rx: &mut Rx, after: Option<ChessMove>) -> ServerMessage {
    loop {
        let state = next_state(rx).await;
        if last_move(&state).is_some() && last_move(&state) != after {
            return state;
        }
    }
}

// T1
#[tokio::test(start_paused = true)]
async fn the_bot_answers_a_move_with_a_legal_move() {
    let (h, mut rx, _task) = start(Color::White);
    next_state(&mut rx).await;
    propose(&h, "e2e4").await;
    let state = bot_moves(&mut rx, Some(mv("e2e4"))).await;
    let ServerMessage::MatchState { side_to_move, .. } = state else {
        unreachable!()
    };
    // Its move was applied: it is the human's turn again.
    assert_eq!(side_to_move, Color::White);
}

// T2
#[tokio::test(start_paused = true)]
async fn a_white_bot_moves_first_unasked() {
    let (_h, mut rx, _task) = start(Color::Black);
    let state = bot_moves(&mut rx, None).await;
    let ServerMessage::MatchState { side_to_move, .. } = state else {
        unreachable!()
    };
    assert_eq!(side_to_move, Color::Black);
}

// T4
#[tokio::test(start_paused = true)]
async fn the_bot_declines_a_draw_offer() {
    let (h, mut rx, _task) = start(Color::White);
    next_state(&mut rx).await;
    propose(&h, "e2e4").await;
    bot_moves(&mut rx, Some(mv("e2e4"))).await;
    h.send(MatchCommand::OfferDraw {
        session_id: "h".into(),
    })
    .await
    .unwrap();
    // The offer shows, then is cleared by the bot's decline; the match goes on.
    loop {
        match next_state(&mut rx).await {
            ServerMessage::MatchState {
                draw_offer: Some(Color::White),
                ..
            } => continue,
            ServerMessage::MatchState {
                draw_offer: None, ..
            } => break,
            _ => unreachable!(),
        }
    }
}

async fn resign_and_rematch(h: &MatchHandle, rx: &mut Rx) {
    h.send(MatchCommand::Resign {
        session_id: "h".into(),
    })
    .await
    .unwrap();
    loop {
        if let ServerMessage::RematchAvailable = next_msg(rx).await {
            break;
        }
    }
    h.send(MatchCommand::OfferRematch {
        session_id: "h".into(),
    })
    .await
    .unwrap();
}

// T5
#[tokio::test(start_paused = true)]
async fn the_bot_accepts_a_rematch_and_sides_swap() {
    let (h, mut rx, _task) = start(Color::White);
    next_state(&mut rx).await;
    resign_and_rematch(&h, &mut rx).await;
    let side = loop {
        if let ServerMessage::MatchStarted {
            side, opponent_bot, ..
        } = next_msg(&mut rx).await
        {
            assert_eq!(opponent_bot, Some(Difficulty::Normal));
            break side;
        }
    };
    assert_eq!(side, Color::Black);
    // The bot, now white, opens the rematch.
    bot_moves(&mut rx, None).await;
}

// T6
#[tokio::test(start_paused = true)]
async fn the_bot_task_stops_when_the_pairing_closes() {
    let (h, mut rx, task) = start(Color::White);
    next_state(&mut rx).await;
    h.send(MatchCommand::Resign {
        session_id: "h".into(),
    })
    .await
    .unwrap();
    loop {
        if let ServerMessage::RematchAvailable = next_msg(&mut rx).await {
            break;
        }
    }
    h.send(MatchCommand::LeaveRematch {
        session_id: "h".into(),
    })
    .await
    .unwrap();
    timeout(Duration::from_secs(5), task)
        .await
        .expect("the bot task stopped")
        .unwrap();
}

// The task plays its search's move (plan bot D4): a hanging queen is taken.
#[tokio::test(start_paused = true)]
async fn the_bot_plays_the_searched_move() {
    use crate::rules::ChessGame;
    let (h, mut rx) = human();
    let (bot, _task) = spawn(Difficulty::Normal, 3);
    // Black (the bot) to move, White's queen on d5 hangs to the e6 pawn.
    let game = ChessGame::from_fen("4k3/8/4p3/3Q4/8/8/8/4K3 b - - 0 1");
    let m = Match::with_game("m1".into(), h, bot, game).spawn();
    let state = bot_moves(&mut rx, None).await;
    assert_eq!(last_move(&state), Some(mv("e6d5")));
    drop(m);
}

// T3: in a duel the bot fights through its inputs: in an open arena it shoots
// the human, who stands still.
#[tokio::test(start_paused = true)]
async fn the_bot_shoots_in_a_duel() {
    use crate::rules::ChessGame;
    use shared::arena::Arena;
    let open = Arena {
        name: "open".into(),
        spawns: [[0.0, 0.0, -10.0], [0.0, 0.0, 10.0]],
        boxes: vec![],
        ramps: vec![],
    };
    let (h, mut rx) = human();
    let (bot, _task) = spawn(Difficulty::Hard, 5);
    let game = ChessGame::from_fen("4k3/8/8/8/8/8/7p/4K2R w - - 0 1");
    let m = Match::with_game("m1".into(), h, bot, game)
        .with_pool(vec![open])
        .spawn();
    next_state(&mut rx).await;
    propose(&m, "h1h2").await;
    let mine = loop {
        if let ServerMessage::MatchState {
            phase: shared::protocol::PhaseView::Duel { entity_id, .. },
            ..
        } = next_msg(&mut rx).await
        {
            break entity_id;
        }
    };
    loop {
        match next_msg(&mut rx).await {
            ServerMessage::Snapshot { shots, .. } if shots.iter().any(|s| s.shooter != mine) => {
                break
            }
            ServerMessage::DuelEnded { .. } => panic!("the duel ended without a bot shot"),
            _ => {}
        }
    }
}
