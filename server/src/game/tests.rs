//! Match behaviour through its public seam: the `MatchHandle` and each
//! seat's event channel. Time is paused (`start_paused`), so clocks are exact.

use super::*;
use shared::{
    chess::{Board, ChessMove, PieceKind, Square},
    protocol::{Clocks, PhaseView, RejectReason},
};
use tokio::time::{advance, timeout};

fn seat(session_id: &str, name: &str) -> (Seat, mpsc::Receiver<SessionEvent>) {
    let (tx, rx) = mpsc::channel(64);
    let seat = Seat {
        session_id: session_id.into(),
        name: name.into(),
        tx,
    };
    (seat, rx)
}

type Rx = mpsc::Receiver<SessionEvent>;

/// Spawned match "m1": alice (session "w") white, bob (session "b") black.
fn start() -> (MatchHandle, Rx, Rx) {
    let (white, rw) = seat("w", "alice");
    let (black, rb) = seat("b", "bob");
    (Match::new("m1".into(), white, black).spawn(), rw, rb)
}

async fn next_event(rx: &mut Rx) -> SessionEvent {
    timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("timed out waiting for an event")
        .expect("event channel closed")
}

/// Nothing arrives on `rx` within `d` (of paused time).
async fn assert_quiet(rx: &mut Rx, d: Duration) {
    advance(d).await;
    tokio::task::yield_now().await;
    assert!(
        matches!(rx.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
        "expected no event"
    );
}

#[derive(Debug)]
struct State {
    phase: PhaseView,
    board: Board,
    side_to_move: Color,
    clocks: Clocks,
    legal_moves: Vec<ChessMove>,
    draw_offer: Option<Color>,
}

fn as_state(event: SessionEvent) -> State {
    match event {
        SessionEvent::ToClient(ServerMessage::MatchState {
            phase,
            board,
            side_to_move,
            clocks,
            legal_moves,
            draw_offer,
        }) => State {
            phase,
            board,
            side_to_move,
            clocks,
            legal_moves,
            draw_offer,
        },
        _ => panic!("expected MatchState"),
    }
}

async fn next_state(rx: &mut Rx) -> State {
    as_state(next_event(rx).await)
}

/// Reads `Assigned`, `MatchStarted`, first `MatchState`; returns the latter.
async fn started(rx: &mut Rx, side: Color, opponent: &str) -> State {
    match next_event(rx).await {
        SessionEvent::Assigned(_, s) => assert_eq!(s, side),
        _ => panic!("first event must be Assigned"),
    }
    match next_event(rx).await {
        SessionEvent::ToClient(ServerMessage::MatchStarted {
            match_id,
            side: s,
            opponent_name,
        }) => {
            assert_eq!(match_id, "m1");
            assert_eq!(s, side);
            assert_eq!(opponent_name, opponent);
        }
        _ => panic!("second event must be MatchStarted"),
    }
    next_state(rx).await
}

async fn start_both() -> (MatchHandle, Rx, Rx) {
    let (h, mut rw, mut rb) = start();
    started(&mut rw, Color::White, "bob").await;
    started(&mut rb, Color::Black, "alice").await;
    (h, rw, rb)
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

async fn propose(h: &MatchHandle, session: &str, uci: &str) {
    h.send(MatchCommand::ProposeMove {
        session_id: session.into(),
        mv: mv(uci),
    })
    .await
    .unwrap();
}

async fn expect_rejected(rx: &mut Rx) -> RejectReason {
    match next_event(rx).await {
        SessionEvent::ToClient(ServerMessage::MoveRejected { reason }) => reason,
        _ => panic!("expected MoveRejected"),
    }
}

/// Skips snapshots and states; the next other event must be `MatchEnded`.
async fn expect_ended(rx: &mut Rx) -> GameResult {
    loop {
        match next_event(rx).await {
            SessionEvent::ToClient(
                ServerMessage::Snapshot { .. } | ServerMessage::MatchState { .. },
            ) => continue,
            SessionEvent::ToClient(ServerMessage::MatchEnded { result }) => return result,
            _ => panic!("expected MatchEnded"),
        }
    }
}

async fn expect_stopped(handle: &MatchHandle) {
    timeout(Duration::from_secs(1), async {
        while !handle.is_closed() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("match task should have stopped");
}

const FULL_CLOCKS: Clocks = Clocks {
    white_ms: 600_000,
    black_ms: 600_000,
    running: Some(Color::White),
};

// ---- chess phase -------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_match_starts_in_the_chess_phase_with_white_to_move() {
    let (_h, mut rw, mut rb) = start();
    let white = started(&mut rw, Color::White, "bob").await;
    let black = started(&mut rb, Color::Black, "alice").await;
    for state in [&white, &black] {
        assert_eq!(state.phase, PhaseView::Chess);
        assert_eq!(state.board, Board::standard());
        assert_eq!(state.side_to_move, Color::White);
        assert_eq!(state.clocks, FULL_CLOCKS);
        assert_eq!(state.draw_offer, None);
    }
    assert_eq!(white.legal_moves.len(), 20);
    assert!(black.legal_moves.is_empty());
}

#[tokio::test(start_paused = true)]
async fn nothing_is_sent_while_nobody_moves() {
    let (_h, mut rw, _rb) = start_both().await;
    assert_quiet(&mut rw, Duration::from_secs(1)).await;
}

#[tokio::test(start_paused = true)]
async fn a_quiet_move_passes_the_turn() {
    let (h, mut rw, mut rb) = start_both().await;
    propose(&h, "w", "e2e4").await;
    let white = next_state(&mut rw).await;
    let black = next_state(&mut rb).await;
    for state in [&white, &black] {
        assert_eq!(
            state.board.get(sq("e4")).map(|p| p.kind),
            Some(PieceKind::Pawn)
        );
        assert_eq!(state.side_to_move, Color::Black);
        assert_eq!(state.clocks.running, Some(Color::Black));
    }
    assert!(white.legal_moves.is_empty());
    assert_eq!(black.legal_moves.len(), 20);
}

#[tokio::test(start_paused = true)]
async fn moving_out_of_turn_is_rejected() {
    let (h, mut rw, mut rb) = start_both().await;
    propose(&h, "b", "e7e5").await;
    assert_eq!(expect_rejected(&mut rb).await, RejectReason::NotYourTurn);
    assert_quiet(&mut rw, Duration::from_millis(100)).await;
}

#[tokio::test(start_paused = true)]
async fn an_out_of_turn_move_is_not_your_turn_even_if_illegal() {
    let (h, _rw, mut rb) = start_both().await;
    propose(&h, "b", "a1h8").await;
    assert_eq!(expect_rejected(&mut rb).await, RejectReason::NotYourTurn);
}

#[tokio::test(start_paused = true)]
async fn an_illegal_move_is_rejected_to_the_mover_only() {
    let (h, mut rw, mut rb) = start_both().await;
    propose(&h, "w", "e2e5").await;
    assert_eq!(expect_rejected(&mut rw).await, RejectReason::Illegal);
    assert_quiet(&mut rb, Duration::from_millis(100)).await;
}

#[tokio::test(start_paused = true)]
async fn commands_from_a_session_not_in_the_match_are_ignored() {
    let (h, mut rw, mut rb) = start_both().await;
    propose(&h, "stranger", "e2e4").await;
    assert_quiet(&mut rw, Duration::from_millis(100)).await;
    assert_quiet(&mut rb, Duration::from_millis(0)).await;
}

// ---- leaving -------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn when_a_player_leaves_the_opponent_wins_and_the_match_stops() {
    let (h, _rw, mut rb) = start_both().await;
    h.send(MatchCommand::Leave {
        session_id: "w".into(),
    })
    .await
    .unwrap();
    assert_eq!(
        expect_ended(&mut rb).await,
        GameResult {
            winner: Some(Color::Black),
            reason: ResultReason::OpponentLeft
        }
    );
    expect_stopped(&h).await;
}

#[tokio::test(start_paused = true)]
async fn a_leave_from_a_session_not_in_the_match_is_ignored() {
    let (h, mut rw, _rb) = start_both().await;
    h.send(MatchCommand::Leave {
        session_id: "stranger".into(),
    })
    .await
    .unwrap();
    assert_quiet(&mut rw, Duration::from_millis(100)).await;
    assert!(!h.is_closed());
}

#[tokio::test(start_paused = true)]
async fn a_player_whose_session_is_gone_before_the_start_has_left() {
    let (white, rw) = seat("w", "alice");
    let (black, mut rb) = seat("b", "bob");
    drop(rw);
    let h = Match::new("m1".into(), white, black).spawn();
    assert!(matches!(
        next_event(&mut rb).await,
        SessionEvent::Assigned(..)
    ));
    assert!(matches!(
        next_event(&mut rb).await,
        SessionEvent::ToClient(ServerMessage::MatchStarted { .. })
    ));
    assert_eq!(
        expect_ended(&mut rb).await,
        GameResult {
            winner: Some(Color::Black),
            reason: ResultReason::OpponentLeft
        }
    );
    expect_stopped(&h).await;
}

#[tokio::test(start_paused = true)]
async fn a_match_whose_players_are_both_gone_stops_quietly() {
    let (white, rw) = seat("w", "alice");
    let (black, rb) = seat("b", "bob");
    drop((rw, rb));
    let h = Match::new("m1".into(), white, black).spawn();
    expect_stopped(&h).await;
}

// ---- game end ------------------------------------------------------------

async fn play_line(h: &MatchHandle, rw: &mut Rx, rb: &mut Rx, moves: &[&str]) {
    for (i, m) in moves.iter().enumerate() {
        let who = if i % 2 == 0 { "w" } else { "b" };
        propose(h, who, m).await;
        if i + 1 < moves.len() {
            next_state(rw).await;
            next_state(rb).await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn checkmate_sends_the_final_board_then_ends_the_match() {
    let (h, mut rw, mut rb) = start_both().await;
    play_line(&h, &mut rw, &mut rb, &["f2f3", "e7e5", "g2g4", "d8h4"]).await;
    for rx in [&mut rw, &mut rb] {
        let last = next_state(rx).await;
        assert_eq!(
            last.board.get(sq("h4")).map(|p| p.kind),
            Some(PieceKind::Queen)
        );
        assert!(last.legal_moves.is_empty());
        assert_eq!(last.clocks.running, None);
        assert_eq!(
            expect_ended(rx).await,
            GameResult {
                winner: Some(Color::Black),
                reason: ResultReason::Checkmate
            }
        );
    }
    expect_stopped(&h).await;
}

#[tokio::test(start_paused = true)]
async fn threefold_repetition_ends_the_match_in_a_draw() {
    let (h, mut rw, mut rb) = start_both().await;
    let shuffle = ["g1f3", "g8f6", "f3g1", "f6g8"];
    let line: Vec<&str> = shuffle.iter().chain(shuffle.iter()).copied().collect();
    play_line(&h, &mut rw, &mut rb, &line).await;
    assert_eq!(
        expect_ended(&mut rw).await,
        GameResult {
            winner: None,
            reason: ResultReason::ThreefoldRepetition
        }
    );
}

#[tokio::test(start_paused = true)]
async fn a_seat_that_cannot_receive_its_state_forfeits() {
    let (h, rw, mut rb) = start_both().await;
    drop(rw);
    // White's session is gone; the next MatchState cannot reach it.
    propose(&h, "w", "e2e4").await;
    assert_eq!(
        expect_ended(&mut rb).await,
        GameResult {
            winner: Some(Color::Black),
            reason: ResultReason::OpponentLeft
        }
    );
    expect_stopped(&h).await;
}

// ---- clocks --------------------------------------------------------------

async fn next_event_within(rx: &mut Rx, d: Duration) -> SessionEvent {
    timeout(d, rx.recv())
        .await
        .expect("timed out waiting for an event")
        .expect("event channel closed")
}

#[tokio::test(start_paused = true)]
async fn the_side_to_move_is_charged_for_its_thinking_time() {
    let (h, mut rw, _rb) = start_both().await;
    advance(Duration::from_secs(3)).await;
    propose(&h, "w", "e2e4").await;
    let state = next_state(&mut rw).await;
    assert_eq!(
        state.clocks,
        Clocks {
            white_ms: 597_000,
            black_ms: 600_000,
            running: Some(Color::Black),
        }
    );
}

#[tokio::test(start_paused = true)]
async fn running_out_of_time_loses_at_exactly_ten_minutes() {
    let (_h, mut rw, mut rb) = start_both().await;
    advance(Duration::from_millis(599_999)).await;
    tokio::task::yield_now().await;
    assert!(matches!(
        rw.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
    let ended = next_event_within(&mut rb, Duration::from_secs(1)).await;
    let SessionEvent::ToClient(ServerMessage::MatchEnded { result }) = ended else {
        panic!("expected MatchEnded");
    };
    assert_eq!(
        result,
        GameResult {
            winner: Some(Color::Black),
            reason: ResultReason::Timeout
        }
    );
}

#[test]
fn a_move_after_the_flag_fell_is_never_applied() {
    let (white, _rw) = seat("w", "alice");
    let (black, _rb) = seat("b", "bob");
    let mut m = Match::new("m1".into(), white, black);
    let t0 = Instant::now();
    m.clocks.start(Color::White, t0);
    let flow = m.handle(
        MatchCommand::ProposeMove {
            session_id: "w".into(),
            mv: mv("e2e4"),
        },
        t0 + Duration::from_secs(601),
    );
    assert!(matches!(
        flow,
        Flow::End(Some(GameResult {
            winner: Some(Color::Black),
            reason: ResultReason::Timeout
        }))
    ));
    assert_eq!(m.game.board(), Board::standard());
}
