//! Match behaviour through its public seam: the `MatchHandle` and each
//! seat's event channel. Time is paused (`start_paused`), so clocks are exact.

use super::*;
use shared::{
    chess::{Board, ChessMove, DuelMark, ListedMove, PieceKind, Square},
    protocol::{Clocks, DuelEndReason, DuelRole, PhaseView, RejectReason, ShotEvent, WeaponView},
    weapons::WeaponKind,
};
use tokio::time::{advance, timeout};

fn seat(session_id: &str, name: &str) -> (Seat, mpsc::Receiver<SessionEvent>) {
    let (tx, rx) = mpsc::channel(64);
    let seat = Seat {
        session_id: session_id.into(),
        name: name.into(),
        tx,
        rejoin_token: format!("token-{session_id}"),
        account: None,
        bot: None,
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
    match rx.try_recv() {
        Err(mpsc::error::TryRecvError::Empty) => {}
        Ok(SessionEvent::ToClient(msg)) => panic!("expected no event, got {msg:?}"),
        _ => panic!("expected no event"),
    }
}

#[derive(Debug)]
struct State {
    phase: PhaseView,
    board: Board,
    side_to_move: Color,
    clocks: Clocks,
    legal_moves: Vec<ChessMove>,
    draw_offer: Option<Color>,
    check: Option<Color>,
    last_move: Option<ChessMove>,
    opponent_away_ms: Option<u64>,
    moves: Vec<ListedMove>,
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
            check,
            last_move,
            opponent_away_ms,
            moves,
        }) => State {
            phase,
            board,
            side_to_move,
            clocks,
            legal_moves,
            draw_offer,
            check,
            last_move,
            opponent_away_ms,
            moves,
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
            ..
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

fn left(winner: Color) -> GameResult {
    GameResult {
        winner: Some(winner),
        reason: ResultReason::OpponentLeft,
    }
}

// S1 (plan reconnect): a chess-phase leave keeps the seat; the opponent sees it away.
#[tokio::test(start_paused = true)]
async fn a_player_who_leaves_in_the_chess_phase_is_away_not_gone() {
    let (h, _rw, mut rb) = start_both().await;
    h.send(leave("w")).await.unwrap();
    let state = next_state(&mut rb).await;
    assert_eq!(state.opponent_away_ms, Some(60_000));
    assert!(matches!(state.phase, PhaseView::Chess));
    assert!(!h.is_closed());
}

// S2: the Away budget runs out at exactly 60 s: the opponent wins.
#[tokio::test(start_paused = true)]
async fn an_away_player_forfeits_when_its_away_budget_runs_out() {
    let (h, _rw, mut rb) = start_both().await;
    h.send(leave("w")).await.unwrap();
    next_state(&mut rb).await;
    assert_quiet(&mut rb, Duration::from_millis(59_999)).await;
    advance(Duration::from_millis(1)).await;
    assert_eq!(expect_ended(&mut rb).await, left(Color::Black));
    expect_stopped(&h).await;
}

// S3: the away player's clock keeps running; the flag falls first.
#[tokio::test(start_paused = true)]
async fn an_away_players_clock_keeps_running_and_can_flag() {
    let (h, mut rw, mut rb) = start_timed("1+0".parse().unwrap());
    started_timed(&mut rw).await;
    started_timed(&mut rb).await;
    advance(Duration::from_secs(30)).await;
    h.send(leave("w")).await.unwrap();
    let state = next_state(&mut rb).await;
    assert_eq!(state.clocks.white_ms, 30_000);
    assert_quiet(&mut rb, Duration::from_millis(29_999)).await;
    advance(Duration::from_millis(1)).await;
    assert_eq!(
        expect_ended(&mut rb).await,
        GameResult {
            winner: Some(Color::Black),
            reason: ResultReason::Timeout,
        }
    );
}

// S4: the present player may move while the opponent is away.
#[tokio::test(start_paused = true)]
async fn the_present_player_moves_while_the_opponent_is_away() {
    let (h, mut rw, mut rb) = start_both().await;
    propose(&h, "w", "e2e4").await;
    next_state(&mut rw).await;
    next_state(&mut rb).await;
    h.send(leave("w")).await.unwrap();
    next_state(&mut rb).await;
    propose(&h, "b", "e7e5").await;
    let state = next_state(&mut rb).await;
    assert_eq!(state.side_to_move, Color::White);
    assert_eq!(state.opponent_away_ms, Some(60_000));
}

// S19: a second leave for an away seat keeps its first instant (D13).
#[tokio::test(start_paused = true)]
async fn a_second_leave_does_not_restart_the_away_budget() {
    let (h, _rw, mut rb) = start_both().await;
    h.send(leave("w")).await.unwrap();
    next_state(&mut rb).await;
    advance(Duration::from_secs(30)).await;
    h.send(leave("w")).await.unwrap();
    assert_quiet(&mut rb, Duration::from_millis(29_999)).await;
    advance(Duration::from_millis(1)).await;
    assert_eq!(expect_ended(&mut rb).await, left(Color::Black));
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
    expect_window_expires(&h, &mut rw, &mut rb).await;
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
async fn a_seat_whose_session_vanished_is_away_and_forfeits_after_its_budget() {
    let (h, rw, mut rb) = start_both().await;
    drop(rw);
    // White's session is gone; the next MatchState cannot reach it: white is away.
    propose(&h, "w", "e2e4").await;
    // The move's state first, then the one that shows white away.
    assert_eq!(next_state(&mut rb).await.opponent_away_ms, None);
    assert_eq!(next_state(&mut rb).await.opponent_away_ms, Some(60_000));
    advance(AWAY_BUDGET).await;
    assert_eq!(expect_ended(&mut rb).await, left(Color::Black));
    expect_stopped(&h).await;
}

// S12 (plan reconnect D7): a stalled session (its queue full) still forfeits at once.
#[tokio::test(start_paused = true)]
async fn a_stalled_seat_forfeits_at_once() {
    // Room for Assigned, MatchStarted and the first state only, never read.
    let (tx, _stalled) = mpsc::channel(3);
    let white = Seat {
        session_id: "w".into(),
        name: "alice".into(),
        tx,
        rejoin_token: "token-w".into(),
        account: None,
        bot: None,
    };
    let (black, mut rb) = seat("b", "bob");
    let h = Match::new("m1".into(), white, black).spawn();
    started(&mut rb, Color::Black, "alice").await;
    propose(&h, "w", "e2e4").await;
    assert_eq!(expect_ended(&mut rb).await, left(Color::Black));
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
    advance(Duration::from_millis(1)).await;
    for _ in 0..5 {
        tokio::task::yield_now().await;
    }
    let timeout_loss = GameResult {
        winner: Some(Color::Black),
        reason: ResultReason::Timeout,
    };
    for rx in [&mut rw, &mut rb] {
        match rx.try_recv() {
            Ok(SessionEvent::ToClient(ServerMessage::MatchEnded { result })) => {
                assert_eq!(result, timeout_loss)
            }
            _ => panic!("MatchEnded must arrive at exactly 600 s"),
        }
    }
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

// ---- time controls (plan time-controls) --------------------------------

fn blitz() -> TimeControl {
    "3+2".parse().unwrap()
}

/// Spawned match "m1" (alice white, bob black) under `tc`.
fn start_timed(tc: TimeControl) -> (MatchHandle, Rx, Rx) {
    let (white, rw) = seat("w", "alice");
    let (black, rb) = seat("b", "bob");
    (
        Match::new("m1".into(), white, black).timed(tc).spawn(),
        rw,
        rb,
    )
}

/// `MatchStarted`'s time control, then the first `MatchState`.
async fn started_timed(rx: &mut Rx) -> (TimeControl, State) {
    assert!(matches!(next_event(rx).await, SessionEvent::Assigned(..)));
    let tc = match next_event(rx).await {
        SessionEvent::ToClient(ServerMessage::MatchStarted { time_control, .. }) => time_control,
        _ => panic!("second event must be MatchStarted"),
    };
    (tc, next_state(rx).await)
}

#[tokio::test(start_paused = true)]
async fn a_timed_match_starts_both_clocks_at_its_minutes() {
    let (_h, mut rw, mut rb) = start_timed(blitz());
    for rx in [&mut rw, &mut rb] {
        let (tc, state) = started_timed(rx).await;
        assert_eq!(tc, blitz());
        assert_eq!(
            state.clocks,
            Clocks {
                white_ms: 180_000,
                black_ms: 180_000,
                running: Some(Color::White),
            }
        );
    }
}

#[tokio::test(start_paused = true)]
async fn an_untimed_match_announces_the_default_control() {
    let (_h, mut rw, _rb) = start();
    let (tc, state) = started_timed(&mut rw).await;
    assert_eq!(tc, TimeControl::DEFAULT);
    assert_eq!(state.clocks, FULL_CLOCKS);
}

#[tokio::test(start_paused = true)]
async fn a_bullet_match_flags_after_one_minute() {
    let (_h, mut rw, mut rb) = start_timed("1+0".parse().unwrap());
    started_timed(&mut rw).await;
    started_timed(&mut rb).await;
    advance(Duration::from_millis(59_999)).await;
    tokio::task::yield_now().await;
    assert!(matches!(
        rw.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
    advance(Duration::from_millis(1)).await;
    assert_eq!(
        expect_ended(&mut rw).await,
        GameResult {
            winner: Some(Color::Black),
            reason: ResultReason::Timeout,
        }
    );
}

#[test]
fn a_finished_match_carries_its_time_control() {
    let (white, _rw) = seat("w", "alice");
    let (black, _rb) = seat("b", "bob");
    let result = GameResult {
        winner: None,
        reason: ResultReason::DrawAgreement,
    };
    let timed = Match::new("m1".into(), white, black).timed(blitz());
    assert_eq!(timed.finished(result, Utc::now()).time_control, blitz());
    let (white, _rw) = seat("w", "alice");
    let (black, _rb) = seat("b", "bob");
    let plain = Match::new("m1".into(), white, black);
    assert_eq!(
        plain.finished(result, Utc::now()).time_control,
        TimeControl::DEFAULT
    );
}

// ---- stand-in duel -------------------------------------------------------

use shared::{
    chess::Piece,
    protocol::{EntityKind, EntityState},
};
use std::f32::consts::PI;

fn pawn(color: Color) -> Piece {
    Piece {
        color,
        kind: PieceKind::Pawn,
    }
}

/// `e2e4 d7d5`, then white proposes `e4d5`; returns both duel-start states,
/// with the **Duel countdown** waited out (its snapshots drained): the fight is on.
async fn to_duel(h: &MatchHandle, rw: &mut Rx, rb: &mut Rx) -> (State, State) {
    let states = to_countdown(h, rw, rb).await;
    past_countdown(rw, rb).await;
    states
}

/// As `to_duel`, but returns as the duel opens: the countdown runs.
async fn to_countdown(h: &MatchHandle, rw: &mut Rx, rb: &mut Rx) -> (State, State) {
    play_line(h, rw, rb, &["e2e4", "d7d5"]).await;
    next_state(rw).await;
    next_state(rb).await;
    propose(h, "w", "e4d5").await;
    (next_state(rw).await, next_state(rb).await)
}

/// Let the countdown run out, dropping the snapshots it sent.
async fn past_countdown(rw: &mut Rx, rb: &mut Rx) {
    let step = Duration::from_millis(100);
    let mut waited = Duration::ZERO;
    while waited < duel::DUEL_COUNTDOWN {
        advance(step).await;
        tokio::task::yield_now().await;
        waited += step;
        for rx in [&mut *rw, &mut *rb] {
            while let Ok(e) = rx.try_recv() {
                assert!(
                    matches!(e, SessionEvent::ToClient(ServerMessage::Snapshot { .. })),
                    "only snapshots during the countdown"
                );
            }
        }
    }
}

/// Own entity id in a duel-phase state.
fn duel_entity(state: &State) -> u64 {
    match state.phase {
        PhaseView::Duel { entity_id, .. } => entity_id,
        PhaseView::Chess => panic!("expected the duel phase"),
    }
}

async fn next_snapshot(rx: &mut Rx) -> (u32, Vec<EntityState>) {
    match next_event(rx).await {
        SessionEvent::ToClient(ServerMessage::Snapshot {
            ack_input_seq,
            entities,
            ..
        }) => (ack_input_seq, entities),
        _ => panic!("expected Snapshot"),
    }
}

fn find(entities: &[EntityState], id: u64) -> &EntityState {
    entities
        .iter()
        .find(|e| e.id == id)
        .expect("entity in snapshot")
}

fn forward(seq: u32) -> MatchCommand {
    MatchCommand::Input {
        session_id: "w".into(),
        frame: InputFrame {
            seq,
            move_x: 0.0,
            move_z: 1.0,
            yaw: PI,
            pitch: 0.0,
            fire: false,
            reload: false,
            jump: false,
            ability: false,
            view_tick: 0,
        },
    }
}

/// Reads events until a chess-phase `MatchState`; returns it.
async fn until_chess_state(rx: &mut Rx) -> State {
    loop {
        match next_event(rx).await {
            SessionEvent::ToClient(
                ServerMessage::Snapshot { .. } | ServerMessage::DuelEnded { .. },
            ) => continue,
            other => {
                let state = as_state(other);
                if state.phase == PhaseView::Chess {
                    return state;
                }
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_capture_starts_a_duel_instead_of_capturing() {
    let (h, mut rw, mut rb) = start_both().await;
    let (white, black) = to_duel(&h, &mut rw, &mut rb).await;
    assert_eq!(
        white.phase,
        PhaseView::Duel {
            attacker: pawn(Color::White),
            defender: pawn(Color::Black),
            arena: shared::arena::crypt(),
            entity_id: duel_entity(&white),
            spawn_pos: [0.0, 0.0, -20.0],
            spawn_yaw: PI,
            time_left_ms: 60_000,
            countdown_ms: 3_000,
            waiting_for: None,
            grace_ms: None,
            weapon: WeaponView::of(WeaponKind::Pistol),
            enemy_weapon: WeaponView::of(WeaponKind::Pistol),
            // e4xd5: the black pawn on d5 is being captured (plan duel-board-animations D7).
            capture_square: Some(Square { file: 3, rank: 4 }),
        }
    );
    assert_eq!(
        black.phase,
        PhaseView::Duel {
            attacker: pawn(Color::White),
            defender: pawn(Color::Black),
            arena: shared::arena::crypt(),
            entity_id: duel_entity(&black),
            spawn_pos: [0.0, 0.0, 20.0],
            spawn_yaw: 0.0,
            time_left_ms: 60_000,
            countdown_ms: 3_000,
            waiting_for: None,
            grace_ms: None,
            weapon: WeaponView::of(WeaponKind::Pistol),
            enemy_weapon: WeaponView::of(WeaponKind::Pistol),
            // e4xd5: the black pawn on d5 is being captured (plan duel-board-animations D7).
            capture_square: Some(Square { file: 3, rank: 4 }),
        }
    );
    assert_ne!(duel_entity(&white), duel_entity(&black));
    for state in [&white, &black] {
        assert_eq!(state.clocks.running, None);
        assert_eq!(state.board.get(sq("e4")), Some(pawn(Color::White)));
        assert_eq!(state.board.get(sq("d5")), Some(pawn(Color::Black)));
        assert!(state.legal_moves.is_empty());
    }
    let (_, entities) = next_snapshot(&mut rw).await;
    assert_eq!(entities.len(), 2);
    assert!(entities
        .iter()
        .all(|e| matches!(e.kind, EntityKind::Player { health: 100, .. })));
    assert_eq!(find(&entities, duel_entity(&white)).pos, [0.0, 0.0, -20.0]);
    assert_eq!(find(&entities, duel_entity(&black)).pos, [0.0, 0.0, 20.0]);
}

#[tokio::test(start_paused = true)]
async fn moves_are_rejected_during_a_duel() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    propose(&h, "b", "a7a6").await;
    loop {
        match next_event(&mut rb).await {
            SessionEvent::ToClient(ServerMessage::Snapshot { .. }) => continue,
            SessionEvent::ToClient(ServerMessage::MoveRejected { reason }) => {
                assert_eq!(reason, RejectReason::WrongPhase);
                break;
            }
            _ => panic!("expected MoveRejected"),
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_running_duel_sends_a_snapshot_per_tick() {
    // Plan tick-60 K3: one snapshot per tick, `TICK_RATE_HZ` a second.
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    next_snapshot(&mut rw).await;
    let from = Instant::now();
    let mut count = 0;
    while Instant::now() - from < Duration::from_secs(1) {
        next_snapshot(&mut rw).await;
        count += 1;
    }
    let hz = shared::TICK_RATE_HZ;
    assert!(
        (hz - 1..=hz + 1).contains(&count),
        "{count} snapshots in a second"
    );
}

#[tokio::test(start_paused = true)]
async fn inputs_move_the_senders_player_during_a_duel() {
    let (h, mut rw, mut rb) = start_both().await;
    let (white, _) = to_duel(&h, &mut rw, &mut rb).await;
    h.send(forward(1)).await.unwrap();
    let entities = loop {
        let (ack, entities) = next_snapshot(&mut rw).await;
        if ack == 1 {
            break entities;
        }
    };
    // White faces +z (yaw PI); one tick forward from rest reaches 60 m/s² ×
    // dt (movement-feel D1) and moves that speed × dt.
    let dt = shared::TICK_DT;
    let z = find(&entities, duel_entity(&white)).pos[2];
    assert!((z - (-20.0 + 60.0 * dt * dt)).abs() < 1e-4, "got {z}");
}

#[tokio::test(start_paused = true)]
async fn each_side_sees_its_own_trait_and_ammo_but_not_the_enemys() {
    // Plan hide-enemy-state H3: White's pawn charges (Shift) on frame 1.
    let (h, mut rw, mut rb) = start_both().await;
    let (white, _) = to_duel(&h, &mut rw, &mut rb).await;
    let MatchCommand::Input { session_id, frame } = forward(1) else {
        unreachable!()
    };
    let charge = InputFrame {
        ability: true,
        ..frame
    };
    h.send(MatchCommand::Input {
        session_id,
        frame: charge,
    })
    .await
    .unwrap();
    let own = loop {
        let (ack, entities) = next_snapshot(&mut rw).await;
        if ack == 1 {
            break find(&entities, duel_entity(&white)).clone();
        }
    };
    assert_eq!(own.ability.cooldown, shared::movement::CHARGE_COOLDOWN);
    assert!(matches!(own.kind, EntityKind::Player { ammo: 8, .. }));
    // Black's next snapshots (its queue holds older ones first, so read past
    // the charge's tick): White's trait and magazine hidden in all of them.
    for _ in 0..shared::ticks(500) {
        let (_, entities) = next_snapshot(&mut rb).await;
        let enemy = find(&entities, duel_entity(&white));
        assert_eq!(enemy.ability.cooldown, 0, "White's cooldown leaked");
        assert!(matches!(
            enemy.kind,
            EntityKind::Player {
                ammo: 0,
                reloading: false,
                ..
            }
        ));
    }
}

#[tokio::test(start_paused = true)]
async fn inputs_with_an_already_applied_seq_are_ignored() {
    let (h, mut rw, mut rb) = start_both().await;
    let (white, _) = to_duel(&h, &mut rw, &mut rb).await;
    h.send(forward(5)).await.unwrap();
    let before = loop {
        let (ack, entities) = next_snapshot(&mut rw).await;
        if ack == 5 {
            break find(&entities, duel_entity(&white)).pos;
        }
    };
    h.send(forward(3)).await.unwrap();
    for _ in 0..3 {
        let (ack, entities) = next_snapshot(&mut rw).await;
        assert_eq!(ack, 5);
        assert_eq!(find(&entities, duel_entity(&white)).pos, before);
    }
}

#[tokio::test(start_paused = true)]
async fn inputs_sent_in_the_chess_phase_are_not_applied_later() {
    let (h, mut rw, mut rb) = start_both().await;
    h.send(forward(1)).await.unwrap();
    let (white, _) = to_duel(&h, &mut rw, &mut rb).await;
    for _ in 0..3 {
        let (ack, entities) = next_snapshot(&mut rw).await;
        assert_eq!(ack, 0);
        assert_eq!(find(&entities, duel_entity(&white)).pos, [0.0, 0.0, -20.0]);
    }
}

/// Pitch from a spawn's eye to the other spawn's chest (1.1 m, a pawn's
/// collar: just under it is its thin neck), 40 m away,
/// so the pistol's spread always stays on the body.
fn chest_pitch() -> f32 {
    -(0.6_f32 / 40.0).atan()
}

/// `session` aims at the opponent's chest from its spawn (white yaw PI,
/// black yaw 0) and holds or releases the trigger with input `seq`.
fn trigger(session: &str, seq: u32, fire: bool) -> MatchCommand {
    MatchCommand::Input {
        session_id: session.into(),
        frame: InputFrame {
            seq,
            move_x: 0.0,
            move_z: 0.0,
            yaw: if session == "w" { PI } else { 0.0 },
            pitch: chest_pitch(),
            fire,
            reload: false,
            jump: false,
            ability: false,
            view_tick: 0,
        },
    }
}

/// `session` holds the trigger at the opponent, like a client: one fire
/// frame per tick from `seq` on, for at most a duel's length (the server
/// fires only on frames it applies, plan per-frame-fire D2). Abort the task
/// to release the trigger.
fn hold_fire(h: &MatchHandle, session: &str, seq: u32) -> tokio::task::JoinHandle<()> {
    let (h, session) = (h.clone(), session.to_string());
    tokio::spawn(async move {
        let frames = shared::TICK_RATE_HZ * 60;
        for seq in seq..seq + frames {
            if h.send(trigger(&session, seq, true)).await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_secs_f32(shared::TICK_DT)).await;
        }
    })
}

/// `session` holds the trigger at the opponent until the duel ends.
async fn win_duel(h: &MatchHandle, session: &str, seq: u32) {
    hold_fire(h, session, seq);
}

/// Sends `cmd` (input `seq`) and waits for the snapshot that applied it:
/// one frame per tick, the honest client's rate. The shots of every snapshot
/// read, and the last one's entities.
async fn send_applied(
    h: &MatchHandle,
    rx: &mut Rx,
    cmd: MatchCommand,
    seq: u32,
) -> (Vec<EntityState>, Vec<ShotEvent>) {
    h.send(cmd).await.unwrap();
    let mut all = Vec::new();
    loop {
        let (ack, entities, shots) = next_snapshot_with_shots(rx).await;
        all.extend(shots);
        if ack == seq {
            return (entities, all);
        }
    }
}

/// Health of `name`'s player in a snapshot.
fn health(entities: &[EntityState], name: &str) -> u32 {
    entities
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Player {
                name: n, health, ..
            } if n == name => Some(*health),
            _ => None,
        })
        .expect("player in snapshot")
}

/// Skips snapshots; the next event must be `DuelEnded`.
async fn expect_duel_ended(rx: &mut Rx) -> (DuelRole, DuelEndReason, u32, u32) {
    loop {
        match next_event(rx).await {
            SessionEvent::ToClient(ServerMessage::Snapshot { .. }) => continue,
            SessionEvent::ToClient(ServerMessage::DuelEnded {
                winner,
                reason,
                attacker_health,
                defender_health,
            }) => return (winner, reason, attacker_health, defender_health),
            _ => panic!("expected DuelEnded"),
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_shot_at_the_opponent_takes_health() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    h.send(trigger("w", 1, true)).await.unwrap();
    let entities = loop {
        let (ack, entities) = next_snapshot(&mut rw).await;
        if ack == 1 {
            break entities;
        }
    };
    assert_eq!(health(&entities, "bob"), 92);
    assert_eq!(health(&entities, "alice"), 100);
}

#[tokio::test(start_paused = true)]
async fn the_attacker_eliminating_the_defender_takes_the_square() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    win_duel(&h, "w", 1).await;
    for rx in [&mut rw, &mut rb] {
        assert_eq!(
            expect_duel_ended(rx).await,
            (DuelRole::Attacker, DuelEndReason::Eliminated, 100, 0)
        );
        let after = next_state(rx).await;
        assert_eq!(after.phase, PhaseView::Chess);
        assert_eq!(after.board.get(sq("d5")), Some(pawn(Color::White)));
        assert_eq!(after.board.get(sq("e4")), None);
        assert_eq!(after.side_to_move, Color::Black);
        assert_eq!(after.clocks.running, Some(Color::Black));
    }
    // No more snapshots once the duel is over.
    assert_quiet(&mut rw, Duration::from_secs(1)).await;
}

#[tokio::test(start_paused = true)]
async fn the_defender_eliminating_the_attacker_removes_the_attacking_piece() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    win_duel(&h, "b", 1).await;
    for rx in [&mut rw, &mut rb] {
        assert_eq!(
            expect_duel_ended(rx).await,
            (DuelRole::Defender, DuelEndReason::Eliminated, 0, 100)
        );
        let after = next_state(rx).await;
        assert_eq!(after.board.get(sq("e4")), None);
        assert_eq!(after.board.get(sq("d5")), Some(pawn(Color::Black)));
        assert_eq!(after.side_to_move, Color::Black);
    }
}

#[tokio::test(start_paused = true)]
async fn eliminating_each_other_at_once_goes_to_the_defender() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    hold_fire(&h, "w", 1);
    hold_fire(&h, "b", 1);
    assert_eq!(
        expect_duel_ended(&mut rw).await,
        (DuelRole::Defender, DuelEndReason::Eliminated, 0, 0)
    );
}

#[tokio::test(start_paused = true)]
async fn a_duel_nobody_wins_in_sixty_seconds_goes_to_the_defender() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    let started_at = Instant::now();
    assert_eq!(
        expect_duel_ended(&mut rw).await,
        (DuelRole::Defender, DuelEndReason::Timeout, 100, 100)
    );
    assert_eq!(Instant::now() - started_at, Duration::from_secs(60));
    let after = next_state(&mut rw).await;
    assert_eq!(after.board.get(sq("e4")), None);
    assert_eq!(after.board.get(sq("d5")), Some(pawn(Color::Black)));
}

#[tokio::test(start_paused = true)]
async fn on_timeout_the_duelist_with_more_health_wins() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    let started_at = Instant::now();
    h.send(trigger("w", 1, true)).await.unwrap();
    loop {
        let (ack, _) = next_snapshot(&mut rw).await;
        if ack == 1 {
            break;
        }
    }
    h.send(trigger("w", 2, false)).await.unwrap();
    assert_eq!(
        expect_duel_ended(&mut rw).await,
        (DuelRole::Attacker, DuelEndReason::Timeout, 100, 92)
    );
    assert_eq!(Instant::now() - started_at, Duration::from_secs(60));
    let after = next_state(&mut rw).await;
    assert_eq!(after.board.get(sq("d5")), Some(pawn(Color::White)));
}

/// Match "m1" from a FEN position, start messages read.
async fn start_from(fen: &str) -> (MatchHandle, Rx, Rx) {
    let (white, mut rw) = seat("w", "alice");
    let (black, mut rb) = seat("b", "bob");
    let h = Match::with_game("m1".into(), white, black, ChessGame::from_fen(fen)).spawn();
    started(&mut rw, Color::White, "bob").await;
    started(&mut rb, Color::Black, "alice").await;
    (h, rw, rb)
}

/// White proposes `uci` (a capture); both read the duel-start state.
async fn white_captures(h: &MatchHandle, rw: &mut Rx, rb: &mut Rx, uci: &str) -> State {
    propose(h, "w", uci).await;
    next_state(rb).await;
    next_state(rw).await
}

#[tokio::test(start_paused = true)]
async fn clocks_stay_paused_for_the_whole_duel() {
    let (h, mut rw, mut rb) = start_both().await;
    let (duel_start, _) = to_duel(&h, &mut rw, &mut rb).await;
    let after = until_chess_state(&mut rw).await; // 60 s timeout
    assert_eq!(after.clocks.white_ms, duel_start.clocks.white_ms);
    assert_eq!(after.clocks.black_ms, duel_start.clocks.black_ms);
}

#[tokio::test(start_paused = true)]
async fn every_duel_starts_at_full_health() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    // Black lands one shot, then white eliminates black.
    h.send(trigger("b", 1, true)).await.unwrap();
    loop {
        if next_snapshot(&mut rb).await.0 == 1 {
            break;
        }
    }
    let firing = hold_fire(&h, "w", 1);
    assert_eq!(
        expect_duel_ended(&mut rw).await,
        (DuelRole::Attacker, DuelEndReason::Eliminated, 92, 0)
    );
    firing.abort();
    next_state(&mut rw).await;
    until_chess_state(&mut rb).await;
    // Black's queen takes back on d5: a second duel.
    propose(&h, "b", "d8d5").await;
    next_state(&mut rw).await;
    let (_, entities) = next_snapshot(&mut rw).await;
    assert_eq!(health(&entities, "alice"), 100);
    assert_eq!(health(&entities, "bob"), 100);
}

#[tokio::test(start_paused = true)]
async fn an_attacking_king_that_loses_its_duel_loses_the_game() {
    let (h, mut rw, mut rb) = start_from("k7/8/8/8/8/8/3p4/4K3 w - - 0 1").await;
    white_captures(&h, &mut rw, &mut rb, "e1d2").await;
    win_duel(&h, "b", 1).await;
    assert_eq!(expect_duel_ended(&mut rw).await.0, DuelRole::Defender);
    let last = next_state(&mut rw).await;
    assert_eq!(last.board.get(sq("e1")), None);
    assert!(last.legal_moves.is_empty());
    assert_eq!(
        expect_ended(&mut rw).await,
        GameResult {
            winner: Some(Color::Black),
            reason: ResultReason::KingLostDuel
        }
    );
}

#[tokio::test(start_paused = true)]
async fn a_king_exposed_by_a_failed_capture_is_taken_without_a_duel() {
    // White is in check from the rook and captures it with the knight.
    let (h, mut rw, mut rb) = start_from("k7/8/8/4r3/2N5/8/8/4K3 w - - 0 1").await;
    white_captures(&h, &mut rw, &mut rb, "c4e5").await;
    win_duel(&h, "b", 1).await;
    expect_duel_ended(&mut rb).await;
    let exposed = next_state(&mut rb).await;
    assert_eq!(exposed.legal_moves, vec![mv("e5e1")]);
    until_chess_state(&mut rw).await;
    propose(&h, "b", "e5e1").await;
    let last = next_state(&mut rb).await;
    assert_eq!(last.phase, PhaseView::Chess, "no duel for a king capture");
    assert_eq!(
        expect_ended(&mut rb).await,
        GameResult {
            winner: Some(Color::Black),
            reason: ResultReason::KingCapture
        }
    );
}

/// `start_from` under `tc`.
async fn start_timed_from(fen: &str, tc: TimeControl) -> (MatchHandle, Rx, Rx) {
    let (white, mut rw) = seat("w", "alice");
    let (black, mut rb) = seat("b", "bob");
    let h = Match::with_game("m1".into(), white, black, ChessGame::from_fen(fen))
        .timed(tc)
        .spawn();
    started(&mut rw, Color::White, "bob").await;
    started(&mut rb, Color::Black, "alice").await;
    (h, rw, rb)
}

#[tokio::test(start_paused = true)]
async fn a_quiet_move_earns_the_increment() {
    let (h, mut rw, _rb) = start_timed_from(
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        blitz(),
    )
    .await;
    advance(Duration::from_secs(5)).await;
    propose(&h, "w", "e2e4").await;
    assert_eq!(
        next_state(&mut rw).await.clocks,
        Clocks {
            white_ms: 177_000,
            black_ms: 180_000,
            running: Some(Color::Black),
        }
    );
}

#[tokio::test(start_paused = true)]
async fn a_capture_earns_the_increment_once_when_its_duel_starts() {
    let (h, mut rw, mut rb) = start_timed_from("k7/8/8/3p4/4P3/8/8/4K3 w - - 0 1", blitz()).await;
    advance(Duration::from_secs(4)).await;
    let duel = white_captures(&h, &mut rw, &mut rb, "e4d5").await;
    assert_eq!(duel.clocks.white_ms, 178_000);
    assert_eq!(duel.clocks.running, None);
    let after = until_chess_state(&mut rw).await; // the duel times out
    assert_eq!(
        after.clocks.white_ms, 178_000,
        "no increment after the duel"
    );
}

#[tokio::test(start_paused = true)]
async fn a_mating_move_earns_no_increment() {
    let (h, mut rw, _rb) = start_timed_from("k7/8/1K6/8/8/8/8/7R w - - 0 1", blitz()).await;
    advance(Duration::from_secs(5)).await;
    propose(&h, "w", "h1h8").await;
    let last = next_state(&mut rw).await;
    assert_eq!(last.clocks.white_ms, 175_000);
    assert_eq!(expect_ended(&mut rw).await.reason, ResultReason::Checkmate);
}

#[tokio::test(start_paused = true)]
async fn a_king_capture_earns_no_increment() {
    // White's knight fails to take the checking rook; black then takes the
    // exposed king (as in `a_king_exposed_by_a_failed_capture_...`).
    let (h, mut rw, mut rb) = start_timed_from("k7/8/8/4r3/2N5/8/8/4K3 w - - 0 1", blitz()).await;
    white_captures(&h, &mut rw, &mut rb, "c4e5").await;
    win_duel(&h, "b", 1).await;
    expect_duel_ended(&mut rb).await;
    next_state(&mut rb).await;
    advance(Duration::from_secs(3)).await;
    propose(&h, "b", "e5e1").await;
    let last = next_state(&mut rb).await;
    assert_eq!(last.clocks.black_ms, 177_000);
    assert_eq!(
        expect_ended(&mut rb).await.reason,
        ResultReason::KingCapture
    );
}

#[test]
fn the_increment_never_rescues_a_fallen_flag() {
    let (white, _rw) = seat("w", "alice");
    let (black, _rb) = seat("b", "bob");
    let mut m = Match::new("m1".into(), white, black).timed(blitz());
    let t0 = Instant::now();
    m.clocks.start(Color::White, t0);
    let flow = m.handle(
        MatchCommand::ProposeMove {
            session_id: "w".into(),
            mv: mv("e2e4"),
        },
        t0 + Duration::from_secs(181),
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

#[tokio::test(start_paused = true)]
async fn en_passant_is_a_duel_against_the_pawn_taken() {
    let (h, mut rw, mut rb) = start_both().await;
    play_line(&h, &mut rw, &mut rb, &["e2e4", "a7a6", "e4e5", "d7d5"]).await;
    next_state(&mut rw).await;
    next_state(&mut rb).await;
    let duel = white_captures(&h, &mut rw, &mut rb, "e5d6").await;
    let PhaseView::Duel {
        attacker, defender, ..
    } = duel.phase
    else {
        panic!("expected a duel");
    };
    assert_eq!(
        (attacker, defender),
        (pawn(Color::White), pawn(Color::Black))
    );
    win_duel(&h, "w", 1).await;
    let after = until_chess_state(&mut rw).await;
    assert_eq!(after.board.get(sq("d6")), Some(pawn(Color::White)));
    assert_eq!(after.board.get(sq("d5")), None);
}

// ---- weapons --------------------------------------------------------------

/// The next snapshot's ack, entities and shots.
async fn next_snapshot_with_shots(rx: &mut Rx) -> (u32, Vec<EntityState>, Vec<ShotEvent>) {
    match next_event(rx).await {
        SessionEvent::ToClient(ServerMessage::Snapshot {
            ack_input_seq,
            entities,
            shots,
            ..
        }) => (ack_input_seq, entities, shots),
        _ => panic!("expected Snapshot"),
    }
}

/// `(ammo, reloading)` of `name`'s player in a snapshot.
fn magazine(entities: &[EntityState], name: &str) -> (u32, bool) {
    entities
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Player {
                name: n,
                ammo,
                reloading,
                ..
            } if n == name => Some((*ammo, *reloading)),
            _ => None,
        })
        .expect("player in snapshot")
}

fn weapons_of(state: &State) -> (WeaponKind, WeaponKind) {
    match &state.phase {
        PhaseView::Duel {
            weapon,
            enemy_weapon,
            ..
        } => (weapon.kind, enemy_weapon.kind),
        PhaseView::Chess => panic!("expected the duel phase"),
    }
}

#[tokio::test(start_paused = true)]
async fn each_duelist_gets_its_pieces_weapon() {
    let (h, mut rw, mut rb) = start_from("4k3/8/8/3n4/8/8/8/3QK3 w - - 0 1").await;
    let white = white_captures(&h, &mut rw, &mut rb, "d1d5").await;
    assert_eq!(weapons_of(&white), (WeaponKind::Heavy, WeaponKind::Shotgun));
    // Each sees its own magazine; the enemy's is hidden (plan hide-enemy-state).
    let (_, entities) = next_snapshot(&mut rw).await;
    assert_eq!(magazine(&entities, "alice"), (60, false));
    let (_, entities) = next_snapshot(&mut rb).await;
    assert_eq!(magazine(&entities, "bob"), (5, false));
}

#[tokio::test(start_paused = true)]
async fn snapshots_report_each_shot_and_its_hit() {
    let (h, mut rw, mut rb) = start_both().await;
    let (white, black) = to_duel(&h, &mut rw, &mut rb).await;
    h.send(trigger("w", 1, true)).await.unwrap();
    let (entities, shots) = loop {
        let (ack, entities, shots) = next_snapshot_with_shots(&mut rw).await;
        if ack == 1 {
            break (entities, shots);
        }
    };
    assert_eq!(shots.len(), 1);
    assert_eq!(shots[0].shooter, duel_entity(&white));
    assert_eq!(shots[0].hit, Some(duel_entity(&black)));
    assert_eq!(shots[0].damage, 8);
    assert_eq!(health(&entities, "bob"), 92);
    assert_eq!(magazine(&entities, "alice"), (7, false));
}

#[tokio::test(start_paused = true)]
async fn the_server_holds_each_weapon_to_its_fire_rate() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    // A held trigger, one frame per tick: the pistol pulls on frame 1 and one
    // interval (0.4 s, counted in applied frames) later.
    let p = shared::ticks(400);
    let mut pulls = Vec::new();
    for seq in 1..=2 * p {
        let (_, shots) = send_applied(&h, &mut rw, trigger("w", seq, true), seq).await;
        if !shots.is_empty() {
            pulls.push(seq);
        }
    }
    assert_eq!(pulls, vec![1, p + 1], "pistol: one pull per interval");
}

#[tokio::test(start_paused = true)]
async fn the_server_empties_the_magazine_then_reloads() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    // (shots fired, ammo, reloading) after each held fire frame, one per tick:
    // 8 pulls 0.4 s apart, a 1.5 s reload, the next pull.
    let (p, r) = (shared::ticks(400) as usize, shared::ticks(1500) as usize);
    let last = 7 * p;
    let mut seen = Vec::new();
    for seq in 1..=(last + r + 1) as u32 {
        let (entities, shots) = send_applied(&h, &mut rw, trigger("w", seq, true), seq).await;
        let (ammo, reloading) = magazine(&entities, "alice");
        seen.push((shots.len(), ammo, reloading));
    }
    let pulls: Vec<usize> = (0..seen.len()).filter(|&i| seen[i].0 > 0).collect();
    let expected: Vec<usize> = (0..8).map(|k| k * p).chain([last + r]).collect();
    assert_eq!(&pulls[..9], &expected[..]);
    assert_eq!(
        seen[last],
        (1, 0, true),
        "the 8th pull empties it and starts the reload"
    );
    assert!(seen[last + 1..last + r]
        .iter()
        .all(|&(n, _, reloading)| n == 0 && reloading));
    assert_eq!(seen[last + r], (1, 7, false));
}

#[tokio::test(start_paused = true)]
async fn the_reload_key_refills_and_a_broken_frame_cannot_trigger_it() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    let frame = |seq: u32, yaw: f32, fire: bool, reload: bool| MatchCommand::Input {
        session_id: "w".into(),
        frame: InputFrame {
            seq,
            move_x: 0.0,
            move_z: 0.0,
            yaw,
            pitch: 0.0,
            fire,
            reload,
            jump: false,
            ability: false,
            view_tick: 0,
        },
    };
    async fn until_ack(rx: &mut Rx, seq: u32) -> (u32, bool) {
        loop {
            let (ack, entities, _) = next_snapshot_with_shots(rx).await;
            if ack == seq {
                return magazine(&entities, "alice");
            }
        }
    }
    h.send(frame(1, PI, true, false)).await.unwrap();
    assert_eq!(until_ack(&mut rw, 1).await, (7, false));
    h.send(frame(2, f32::NAN, false, true)).await.unwrap();
    assert_eq!(
        until_ack(&mut rw, 2).await,
        (7, false),
        "a NaN frame is dropped, reload too"
    );
    h.send(frame(3, PI, false, true)).await.unwrap();
    assert_eq!(until_ack(&mut rw, 3).await, (7, true));
}

#[tokio::test(start_paused = true)]
async fn shots_name_the_defender_as_shooter_and_report_misses() {
    let (h, mut rw, mut rb) = start_both().await;
    let (white, black) = to_duel(&h, &mut rw, &mut rb).await;
    h.send(trigger("b", 1, true)).await.unwrap();
    let shots = loop {
        let (ack, _, shots) = next_snapshot_with_shots(&mut rb).await;
        if ack == 1 {
            break shots;
        }
    };
    assert_eq!(shots.len(), 1);
    assert_eq!(shots[0].shooter, duel_entity(&black));
    assert_eq!(shots[0].hit, Some(duel_entity(&white)));
    // White fires the other way: a miss.
    h.send(MatchCommand::Input {
        session_id: "w".into(),
        frame: InputFrame {
            seq: 1,
            move_x: 0.0,
            move_z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            fire: true,
            reload: false,
            jump: false,
            ability: false,
            view_tick: 0,
        },
    })
    .await
    .unwrap();
    let miss = loop {
        let (_, _, shots) = next_snapshot_with_shots(&mut rw).await;
        if let Some(s) = shots.iter().find(|s| s.shooter == duel_entity(&white)) {
            break s.clone();
        }
    };
    assert_eq!((miss.hit, miss.damage), (None, 0));
}

#[tokio::test(start_paused = true)]
async fn a_reload_survives_a_pause_and_a_rejoin_and_only_its_remaining_ticks_run() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    h.send(trigger("w", 1, true)).await.unwrap();
    while next_snapshot_with_shots(&mut rw).await.0 < 1 {}
    h.send(MatchCommand::Input {
        session_id: "w".into(),
        frame: InputFrame {
            seq: 2,
            move_x: 0.0,
            move_z: 0.0,
            yaw: PI,
            pitch: 0.0,
            fire: false,
            reload: true,
            jump: false,
            ability: false,
            view_tick: 0,
        },
    })
    .await
    .unwrap();
    // The reload started on frame 2 (weapon clock 2) and ends at clock
    // 2 + the 1.5 s reload. The weapon clock counts applied frames, so neither the
    // ticks before leaving nor the 5 s absence use up reload time.
    loop {
        let (ack, entities, _) = next_snapshot_with_shots(&mut rw).await;
        if ack == 2 {
            assert!(magazine(&entities, "alice").1, "reloading");
            break;
        }
    }
    for _ in 0..10 {
        let (_, entities, _) = next_snapshot_with_shots(&mut rw).await;
        assert!(
            magazine(&entities, "alice").1,
            "no frames, no reload progress"
        );
    }
    h.send(leave("w")).await.unwrap();
    advance(Duration::from_secs(5)).await;
    let mut rw2 = rejoin(&h, "token-w", "w2").await;
    let resumed = rejoined(&mut rw2, Color::White, "bob", "token-w").await;
    assert_eq!(
        weapons_of(&resumed),
        (WeaponKind::Pistol, WeaponKind::Pistol)
    );
    // The reload's last frame completes it.
    let reload = shared::ticks(1500);
    for seq in 1..=reload {
        let (entities, _) = send_applied(&h, &mut rw2, trigger("w2", seq, false), seq).await;
        let expected = if seq < reload { (7, true) } else { (8, false) };
        assert_eq!(magazine(&entities, "alice"), expected, "frame {seq}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_rejoin_gets_its_own_weapon_and_the_opponents_back() {
    let (h, mut rw, mut rb) = start_from("4k3/8/8/3n4/8/8/8/3QK3 w - - 0 1").await;
    white_captures(&h, &mut rw, &mut rb, "d1d5").await;
    h.send(leave("b")).await.unwrap();
    let mut rb2 = rejoin(&h, "token-b", "b2").await;
    let resumed = rejoined(&mut rb2, Color::Black, "alice", "token-b").await;
    assert_eq!(
        weapons_of(&resumed),
        (WeaponKind::Shotgun, WeaponKind::Heavy)
    );
}

#[tokio::test(start_paused = true)]
async fn a_defenders_miss_is_reported_with_no_hit() {
    let (h, mut rw, mut rb) = start_both().await;
    let (_, black) = to_duel(&h, &mut rw, &mut rb).await;
    h.send(MatchCommand::Input {
        session_id: "b".into(),
        frame: InputFrame {
            seq: 1,
            move_x: 0.0,
            move_z: 0.0,
            yaw: PI, // facing away from white
            pitch: 0.0,
            fire: true,
            reload: false,
            jump: false,
            ability: false,
            view_tick: 0,
        },
    })
    .await
    .unwrap();
    let miss = loop {
        let (_, _, shots) = next_snapshot_with_shots(&mut rb).await;
        if let Some(s) = shots.into_iter().next() {
            break s;
        }
    };
    assert_eq!(
        (miss.shooter, miss.hit, miss.damage),
        (duel_entity(&black), None, 0)
    );
}

#[tokio::test(start_paused = true)]
async fn the_arena_walls_stop_a_duelist() {
    let (h, mut rw, mut rb) = start_both().await;
    let (_, black) = to_duel(&h, &mut rw, &mut rb).await;
    // Black (z = 20, facing -z) backs into the north wall (interior face z = 28).
    let mut last_z = 0.0;
    for seq in 1..=shared::ticks(2000) {
        h.send(MatchCommand::Input {
            session_id: "b".into(),
            frame: InputFrame {
                seq,
                move_x: 0.0,
                move_z: -1.0,
                yaw: 0.0,
                pitch: 0.0,
                fire: false,
                reload: false,
                jump: false,
                ability: false,
                view_tick: 0,
            },
        })
        .await
        .unwrap();
        let (_, entities, _) = loop {
            let snap = next_snapshot_with_shots(&mut rb).await;
            if snap.0 == seq {
                break snap;
            }
        };
        last_z = find(&entities, duel_entity(&black)).pos[2];
        assert!(last_z <= 27.6 + 1e-4, "through the wall: {last_z}");
    }
    assert!((last_z - 27.6).abs() < 1e-4, "{last_z}");
}

#[tokio::test(start_paused = true)]
async fn a_promoting_capture_promotes_when_the_attacker_wins() {
    let (white, mut rw) = seat("w", "alice");
    let (black, mut rb) = seat("b", "bob");
    let game = ChessGame::from_fen("3r4/4P3/8/8/8/8/k7/4K3 w - - 0 1");
    let h = Match::with_game("m1".into(), white, black, game).spawn();
    started(&mut rw, Color::White, "bob").await;
    started(&mut rb, Color::Black, "alice").await;
    propose(&h, "w", "e7d8q").await;
    win_duel(&h, "w", 1).await;
    let after = until_chess_state(&mut rw).await;
    assert_eq!(
        after.board.get(sq("d8")),
        Some(Piece {
            color: Color::White,
            kind: PieceKind::Queen
        })
    );
}

fn leave(session_id: &str) -> MatchCommand {
    MatchCommand::Leave {
        session_id: session_id.into(),
    }
}

/// `(waiting_for, grace_ms, time_left_ms)` of a duel-phase state.
fn pause_of(state: &State) -> (Option<Color>, Option<u64>, u64) {
    match state.phase {
        PhaseView::Duel {
            waiting_for,
            grace_ms,
            time_left_ms,
            ..
        } => (waiting_for, grace_ms, time_left_ms),
        PhaseView::Chess => panic!("expected the duel phase"),
    }
}

/// Skips snapshots; the next event must be a `MatchState`.
async fn next_state_skipping_snapshots(rx: &mut Rx) -> State {
    loop {
        match next_event(rx).await {
            SessionEvent::ToClient(ServerMessage::Snapshot { .. }) => continue,
            other => return as_state(other),
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_duelist_who_leaves_pauses_the_duel_for_the_grace_period() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    advance(Duration::from_secs(10)).await;
    h.send(leave("w")).await.unwrap();
    let paused = next_state_skipping_snapshots(&mut rb).await;
    let (waiting_for, grace_ms, time_left_ms) = pause_of(&paused);
    assert_eq!(waiting_for, Some(Color::White));
    assert_eq!(grace_ms, Some(15_000));
    assert!(
        (49_900..=50_000).contains(&time_left_ms),
        "got {time_left_ms}"
    );
    // Paused: no snapshots, no result, inputs ignored.
    h.send(trigger("b", 1, true)).await.unwrap();
    assert_quiet(&mut rb, Duration::from_secs(10)).await;
    assert!(!h.is_closed());
}

#[tokio::test(start_paused = true)]
async fn a_duelist_whose_session_vanishes_is_away() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    drop(rb);
    let paused = next_state_skipping_snapshots(&mut rw).await;
    assert_eq!(pause_of(&paused).0, Some(Color::Black));
    assert!(!h.is_closed());
}

#[tokio::test(start_paused = true)]
async fn the_present_duelist_can_resign_during_a_pause() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    h.send(leave("w")).await.unwrap();
    next_state_skipping_snapshots(&mut rb).await;
    send_cmd(&h, resign, "b").await;
    assert_eq!(
        expect_ended(&mut rb).await,
        GameResult {
            winner: Some(Color::White),
            reason: ResultReason::Resignation
        }
    );
}

/// Skips snapshots and states; the next other event, waiting up to `d`.
async fn next_message_within(rx: &mut Rx, d: Duration) -> ServerMessage {
    loop {
        match next_event_within(rx, d).await {
            SessionEvent::ToClient(ServerMessage::Snapshot { .. }) => continue,
            SessionEvent::ToClient(msg) => return msg,
            _ => panic!("expected a message for the client"),
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_duelist_who_does_not_return_in_time_loses_the_duel_and_the_match_goes_on() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    h.send(leave("w")).await.unwrap();
    next_state_skipping_snapshots(&mut rb).await;
    let left_at = Instant::now();
    let ended = next_message_within(&mut rb, Duration::from_secs(16)).await;
    assert_eq!(Instant::now() - left_at, Duration::from_secs(15));
    assert_eq!(
        ended,
        ServerMessage::DuelEnded {
            winner: DuelRole::Defender,
            reason: DuelEndReason::Abandoned,
            attacker_health: 100,
            defender_health: 100,
        }
    );
    let after = next_state(&mut rb).await;
    assert_eq!(after.phase, PhaseView::Chess);
    assert_eq!(after.board.get(sq("e4")), None);
    assert_eq!(after.board.get(sq("d5")), Some(pawn(Color::Black)));
    // S8 (plan reconnect D4): still away on its budget, not forfeited.
    assert_eq!(after.opponent_away_ms, Some(45_000));
    assert!(!h.is_closed());
    let mut rw2 = rejoin(&h, "token-w", "w2").await;
    let back = rejoined(&mut rw2, Color::White, "bob", "token-w").await;
    assert_eq!(back.phase, PhaseView::Chess);
    // M2 (plan move-list): a rejoin gets the whole list, the lost capture marked.
    assert_eq!(
        back.moves,
        [
            listed("e4", None),
            listed("d5", None),
            listed("exd5", Some(DuelMark::Lost))
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_defender_who_does_not_return_loses_the_square() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    h.send(leave("b")).await.unwrap();
    next_state_skipping_snapshots(&mut rw).await;
    let ended = next_message_within(&mut rw, Duration::from_secs(16)).await;
    assert!(matches!(
        ended,
        ServerMessage::DuelEnded {
            winner: DuelRole::Attacker,
            reason: DuelEndReason::Abandoned,
            ..
        }
    ));
    let after = next_state(&mut rw).await;
    assert_eq!(after.board.get(sq("d5")), Some(pawn(Color::White)));
    assert_eq!(after.opponent_away_ms, Some(45_000));
    assert!(!h.is_closed());
}

#[tokio::test(start_paused = true)]
async fn an_attacking_king_that_does_not_return_loses_the_game_by_the_board() {
    let (h, mut rw, mut rb) = start_from("k7/8/8/8/8/8/3p4/4K3 w - - 0 1").await;
    white_captures(&h, &mut rw, &mut rb, "e1d2").await;
    h.send(leave("w")).await.unwrap();
    next_state_skipping_snapshots(&mut rb).await;
    let ended = next_message_within(&mut rb, Duration::from_secs(16)).await;
    assert!(matches!(ended, ServerMessage::DuelEnded { .. }));
    assert_eq!(
        expect_ended(&mut rb).await,
        GameResult {
            winner: Some(Color::Black),
            reason: ResultReason::KingLostDuel
        }
    );
}

#[tokio::test(start_paused = true)]
async fn when_both_duelists_are_away_the_first_grace_loses_the_duel_and_the_match_goes_on() {
    // S13, S21 (plan reconnect D4b): both leave at once; the first seat in
    // the duel's order (the attacker, white) loses the duel.
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    h.send(leave("w")).await.unwrap();
    h.send(leave("b")).await.unwrap();
    // Let the match take both leaves now, before the clock moves.
    for _ in 0..3 {
        tokio::task::yield_now().await;
    }
    advance(Duration::from_secs(15)).await;
    tokio::task::yield_now().await;
    assert!(!h.is_closed(), "the match goes on");
    let mut rw2 = rejoin(&h, "token-w", "w2").await;
    let back = rejoined(&mut rw2, Color::White, "bob", "token-w").await;
    assert_eq!(back.phase, PhaseView::Chess);
    assert_eq!(back.board.get(sq("e4")), None);
    assert_eq!(back.board.get(sq("d5")), Some(pawn(Color::Black)));
    assert_eq!(back.opponent_away_ms, Some(45_000));
}

/// A new session `session` sends `Rejoin` with `token`; returns its channel.
async fn rejoin(h: &MatchHandle, token: &str, session: &str) -> Rx {
    let (tx, rx) = mpsc::channel(64);
    h.send(MatchCommand::Rejoin {
        token: token.into(),
        session_id: session.into(),
        tx,
    })
    .await
    .unwrap();
    rx
}

/// Reads `Assigned`, `MatchStarted` and the `MatchState` a rejoin gets.
async fn rejoined(rx: &mut Rx, side: Color, opponent: &str, token: &str) -> State {
    match next_event(rx).await {
        SessionEvent::Assigned(_, s) => assert_eq!(s, side),
        _ => panic!("first event must be Assigned"),
    }
    match next_event(rx).await {
        SessionEvent::ToClient(ServerMessage::MatchStarted {
            match_id,
            side: s,
            opponent_name,
            rejoin_token,
            ..
        }) => {
            assert_eq!(match_id, "m1");
            assert_eq!(s, side);
            assert_eq!(opponent_name, opponent);
            assert_eq!(rejoin_token, token);
        }
        _ => panic!("second event must be MatchStarted"),
    }
    next_state(rx).await
}

async fn expect_rejoin_rejected(rx: &mut Rx) {
    assert!(matches!(
        next_event(rx).await,
        SessionEvent::ToClient(ServerMessage::RejoinRejected)
    ));
}

/// `(countdown_ms, time_left_ms, waiting_for)` of a duel-phase state.
fn countdown_of(state: &State) -> (u64, u64, Option<Color>) {
    match state.phase {
        PhaseView::Duel {
            countdown_ms,
            time_left_ms,
            waiting_for,
            ..
        } => (countdown_ms, time_left_ms, waiting_for),
        PhaseView::Chess => panic!("expected the duel phase"),
    }
}

#[tokio::test(start_paused = true)]
async fn s9_a_duel_opens_with_its_countdown() {
    let (h, mut rw, mut rb) = start_both().await;
    let (white, black) = to_countdown(&h, &mut rw, &mut rb).await;
    assert_eq!(countdown_of(&white), (3_000, 60_000, None));
    assert_eq!(countdown_of(&black), (3_000, 60_000, None));
}

#[tokio::test(start_paused = true)]
async fn s10_a_rejoin_during_the_countdown_restarts_it_for_both() {
    let (h, mut rw, mut rb) = start_both().await;
    to_countdown(&h, &mut rw, &mut rb).await;
    advance(Duration::from_secs(1)).await;
    h.send(leave("w")).await.unwrap();
    let paused = next_state_skipping_snapshots(&mut rb).await;
    assert_eq!(countdown_of(&paused), (3_000, 60_000, Some(Color::White)));
    advance(Duration::from_secs(2)).await;
    let mut rw2 = rejoin(&h, "token-w", "w2").await;
    let resumed = rejoined(&mut rw2, Color::White, "bob", "token-w").await;
    assert_eq!(countdown_of(&resumed), (3_000, 60_000, None));
    assert_eq!(
        countdown_of(&next_state(&mut rb).await),
        (3_000, 60_000, None)
    );
}

#[tokio::test(start_paused = true)]
async fn a_duelist_who_rejoins_in_time_resumes_the_duel_as_it_was() {
    let (h, mut rw, mut rb) = start_both().await;
    let (white, _) = to_duel(&h, &mut rw, &mut rb).await;
    // White lands a shot and steps forward, then leaves.
    h.send(trigger("w", 1, true)).await.unwrap();
    loop {
        if next_snapshot(&mut rw).await.0 == 1 {
            break;
        }
    }
    h.send(forward(2)).await.unwrap();
    let before = loop {
        let (ack, entities) = next_snapshot(&mut rw).await;
        if ack == 2 {
            break entities;
        }
    };
    h.send(leave("w")).await.unwrap();
    next_state_skipping_snapshots(&mut rb).await;
    // Black's inputs during the pause are dropped.
    h.send(MatchCommand::Input {
        session_id: "b".into(),
        frame: InputFrame {
            seq: 1,
            move_x: 1.0,
            move_z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            fire: false,
            reload: false,
            jump: false,
            ability: false,
            view_tick: 0,
        },
    })
    .await
    .unwrap();
    advance(Duration::from_secs(5)).await;
    let mut rw2 = rejoin(&h, "token-w", "w2").await;
    let resumed = rejoined(&mut rw2, Color::White, "bob", "token-w").await;
    assert_eq!(pause_of(&resumed).0, None);
    assert_eq!(duel_entity(&resumed), duel_entity(&white));
    assert_eq!(pause_of(&next_state(&mut rb).await).0, None);
    let (_, after) = next_snapshot(&mut rw2).await;
    assert_eq!(health(&after, "bob"), health(&before, "bob"));
    assert_eq!(health(&after, "bob"), 92);
    for e in &before {
        assert_eq!(find(&after, e.id).pos, e.pos);
    }
    next_snapshot(&mut rb).await;
}

#[tokio::test(start_paused = true)]
async fn the_time_limit_does_not_run_while_a_duelist_is_away() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    let started_at = Instant::now();
    advance(Duration::from_secs(10)).await;
    h.send(leave("w")).await.unwrap();
    next_state_skipping_snapshots(&mut rb).await;
    advance(Duration::from_secs(5)).await;
    let _rw2 = rejoin(&h, "token-w", "w2").await;
    next_state_skipping_snapshots(&mut rb).await;
    let (winner, reason, ..) = expect_duel_ended(&mut rb).await;
    assert_eq!(
        (winner, reason),
        (DuelRole::Defender, DuelEndReason::Timeout)
    );
    assert_eq!(Instant::now() - started_at, Duration::from_secs(65));
}

#[tokio::test(start_paused = true)]
async fn the_grace_period_is_a_budget_for_the_whole_duel() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    h.send(leave("w")).await.unwrap();
    next_state_skipping_snapshots(&mut rb).await;
    advance(Duration::from_secs(10)).await;
    let mut rw2 = rejoin(&h, "token-w", "w2").await;
    rejoined(&mut rw2, Color::White, "bob", "token-w").await;
    next_state_skipping_snapshots(&mut rb).await;
    h.send(leave("w2")).await.unwrap();
    let paused = next_state_skipping_snapshots(&mut rb).await;
    assert_eq!(pause_of(&paused).1, Some(5_000));
    let left_at = Instant::now();
    let ended = next_message_within(&mut rb, Duration::from_secs(6)).await;
    assert!(matches!(
        ended,
        ServerMessage::DuelEnded {
            reason: DuelEndReason::Abandoned,
            ..
        }
    ));
    assert_eq!(Instant::now() - left_at, Duration::from_secs(5));
}

#[tokio::test(start_paused = true)]
async fn a_rejoin_with_an_unknown_token_is_rejected() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    h.send(leave("w")).await.unwrap();
    next_state_skipping_snapshots(&mut rb).await;
    let mut unknown = rejoin(&h, "nope", "x").await;
    expect_rejoin_rejected(&mut unknown).await;
    assert_quiet(&mut rb, Duration::from_millis(100)).await;
}

#[tokio::test(start_paused = true)]
async fn a_rejoined_seat_takes_inputs_from_its_new_session_from_seq_one() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    h.send(forward(7)).await.unwrap();
    loop {
        if next_snapshot(&mut rw).await.0 == 7 {
            break;
        }
    }
    h.send(leave("w")).await.unwrap();
    let mut rw2 = rejoin(&h, "token-w", "w2").await;
    rejoined(&mut rw2, Color::White, "bob", "token-w").await;
    // The old session is no longer this seat.
    h.send(forward(8)).await.unwrap();
    assert_eq!(next_snapshot(&mut rw2).await.0, 0);
    h.send(MatchCommand::Input {
        session_id: "w2".into(),
        frame: InputFrame {
            seq: 1,
            move_x: 0.0,
            move_z: 1.0,
            yaw: PI,
            pitch: 0.0,
            fire: false,
            reload: false,
            jump: false,
            ability: false,
            view_tick: 0,
        },
    })
    .await
    .unwrap();
    loop {
        if next_snapshot(&mut rw2).await.0 == 1 {
            break;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_rejoin_takes_over_a_seat_whose_old_session_is_still_seated() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    let mut rw2 = rejoin(&h, "token-w", "w2").await;
    rejoined(&mut rw2, Color::White, "bob", "token-w").await;
    // The old session is told it was replaced.
    loop {
        match next_event(&mut rw).await {
            SessionEvent::ToClient(ServerMessage::Snapshot { .. }) => continue,
            SessionEvent::Replaced => break,
            _ => panic!("expected Replaced"),
        }
    }
    // Its late Leave is for a session no longer seated.
    h.send(leave("w")).await.unwrap();
    assert_eq!(
        pause_of(&next_state_skipping_snapshots(&mut rb).await).0,
        None
    );
    advance(Duration::from_secs(1)).await;
    // No grace was used (and the late Leave paused nothing): a real
    // disconnect now gets the full budget.
    h.send(leave("w2")).await.unwrap();
    let paused = next_state_skipping_snapshots(&mut rb).await;
    assert_eq!(
        pause_of(&paused),
        (Some(Color::White), Some(15_000), pause_of(&paused).2)
    );
}

#[tokio::test(start_paused = true)]
async fn a_takeover_does_not_extend_the_time_limit() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    let started_at = Instant::now();
    advance(Duration::from_secs(50)).await;
    let mut rw2 = rejoin(&h, "token-w", "w2").await;
    let state = rejoined(&mut rw2, Color::White, "bob", "token-w").await;
    assert!(pause_of(&state).2 <= 10_000, "got {}", pause_of(&state).2);
    let (_, reason, ..) = expect_duel_ended(&mut rw2).await;
    assert_eq!(reason, DuelEndReason::Timeout);
    assert_eq!(Instant::now() - started_at, Duration::from_secs(60));
}

#[tokio::test(start_paused = true)]
async fn a_frame_with_a_non_finite_value_is_ignored() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    h.send(MatchCommand::Input {
        session_id: "w".into(),
        frame: InputFrame {
            seq: 1,
            move_x: 0.0,
            move_z: 1.0,
            yaw: f32::INFINITY,
            pitch: 0.0,
            fire: true,
            reload: false,
            jump: false,
            ability: false,
            view_tick: 0,
        },
    })
    .await
    .unwrap();
    let entities = loop {
        let (ack, entities) = next_snapshot(&mut rw).await;
        if ack == 1 {
            break entities;
        }
    };
    for e in &entities {
        assert!(e.pos.iter().all(|v| v.is_finite()), "got {:?}", e.pos);
    }
    assert_eq!(health(&entities, "bob"), 100);
}

#[tokio::test(start_paused = true)]
async fn a_duel_against_a_seat_already_gone_starts_paused() {
    let (h, mut rw, mut rb) = start_both().await;
    play_line(&h, &mut rw, &mut rb, &["e2e4", "d7d5"]).await;
    next_state(&mut rw).await;
    drop(rb);
    propose(&h, "w", "e4d5").await;
    let paused = loop {
        let state = next_state(&mut rw).await;
        if pause_of(&state).0.is_some() {
            break state;
        }
    };
    assert_eq!(pause_of(&paused).0, Some(Color::Black));
    assert_quiet(&mut rw, Duration::from_secs(1)).await;
}

#[tokio::test(start_paused = true)]
async fn a_slow_player_still_gets_the_state_after_the_duel() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    win_duel(&h, "w", 1).await;
    // Black never reads during the whole duel.
    until_chess_state(&mut rw).await;
    let mut got_state = false;
    while let Ok(event) = rb.try_recv() {
        if let SessionEvent::ToClient(ServerMessage::MatchState { phase, .. }) = event {
            got_state |= phase == PhaseView::Chess;
        }
    }
    assert!(got_state, "black must still receive the post-duel state");
    assert!(!h.is_closed());
}

#[tokio::test(start_paused = true)]
async fn match_ended_reaches_a_slow_player_once_it_catches_up() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    // Let black's queue fill up with snapshots, then white resigns.
    for _ in 0..80 {
        next_snapshot(&mut rw).await;
    }
    send_cmd(&h, resign, "w").await;
    while rw.recv().await.is_some() {}
    assert_eq!(
        expect_ended(&mut rb).await.reason,
        ResultReason::Resignation
    );
}

// ---- resign and draw offers ---------------------------------------------

async fn send_cmd(h: &MatchHandle, cmd: fn(String) -> MatchCommand, session: &str) {
    h.send(cmd(session.into())).await.unwrap();
}

fn resign(session_id: String) -> MatchCommand {
    MatchCommand::Resign { session_id }
}
fn offer(session_id: String) -> MatchCommand {
    MatchCommand::OfferDraw { session_id }
}
fn accept(session_id: String) -> MatchCommand {
    MatchCommand::AcceptDraw { session_id }
}
fn decline(session_id: String) -> MatchCommand {
    MatchCommand::DeclineDraw { session_id }
}

#[tokio::test(start_paused = true)]
async fn resigning_loses_on_either_turn() {
    for (who, winner) in [("w", Color::Black), ("b", Color::White)] {
        let (h, mut rw, mut rb) = start_both().await;
        send_cmd(&h, resign, who).await;
        let resigned = GameResult {
            winner: Some(winner),
            reason: ResultReason::Resignation,
        };
        assert_eq!(expect_ended(&mut rw).await, resigned);
        assert_eq!(expect_ended(&mut rb).await, resigned);
        expect_window_expires(&h, &mut rw, &mut rb).await;
    }
}

#[tokio::test(start_paused = true)]
async fn resigning_during_a_duel_loses() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    send_cmd(&h, resign, "b").await;
    assert_eq!(
        expect_ended(&mut rw).await,
        GameResult {
            winner: Some(Color::White),
            reason: ResultReason::Resignation
        }
    );
}

#[tokio::test(start_paused = true)]
async fn an_accepted_draw_offer_ends_the_match_in_a_draw() {
    let (h, mut rw, mut rb) = start_both().await;
    send_cmd(&h, offer, "w").await;
    assert_eq!(next_state(&mut rw).await.draw_offer, Some(Color::White));
    assert_eq!(next_state(&mut rb).await.draw_offer, Some(Color::White));
    send_cmd(&h, accept, "b").await;
    assert_eq!(
        expect_ended(&mut rw).await,
        GameResult {
            winner: None,
            reason: ResultReason::DrawAgreement
        }
    );
}

#[tokio::test(start_paused = true)]
async fn a_declined_draw_offer_is_withdrawn() {
    let (h, mut rw, mut rb) = start_both().await;
    send_cmd(&h, offer, "w").await;
    next_state(&mut rw).await;
    next_state(&mut rb).await;
    send_cmd(&h, decline, "b").await;
    assert_eq!(next_state(&mut rw).await.draw_offer, None);
    assert_eq!(next_state(&mut rb).await.draw_offer, None);
    assert!(!h.is_closed());
}

#[tokio::test(start_paused = true)]
async fn the_opponents_move_declines_an_offer_but_the_offerers_does_not() {
    let (h, mut rw, mut rb) = start_both().await;
    send_cmd(&h, offer, "w").await;
    next_state(&mut rw).await;
    next_state(&mut rb).await;
    propose(&h, "w", "e2e4").await;
    assert_eq!(next_state(&mut rw).await.draw_offer, Some(Color::White));
    next_state(&mut rb).await;
    propose(&h, "b", "e7e5").await;
    assert_eq!(next_state(&mut rw).await.draw_offer, None);
}

#[tokio::test(start_paused = true)]
async fn an_opponents_capture_declines_an_open_offer() {
    let (h, mut rw, mut rb) = start_both().await;
    play_line(&h, &mut rw, &mut rb, &["e2e4", "d7d5"]).await;
    next_state(&mut rw).await;
    next_state(&mut rb).await;
    send_cmd(&h, offer, "b").await;
    next_state(&mut rw).await;
    next_state(&mut rb).await;
    propose(&h, "w", "e4d5").await;
    let duel = next_state(&mut rw).await;
    assert!(matches!(duel.phase, PhaseView::Duel { .. }));
    assert_eq!(duel.draw_offer, None);
}

#[tokio::test(start_paused = true)]
async fn an_offer_survives_the_offerers_own_capture_and_its_duel() {
    let (h, mut rw, mut rb) = start_both().await;
    play_line(&h, &mut rw, &mut rb, &["e2e4", "d7d5"]).await;
    next_state(&mut rw).await;
    next_state(&mut rb).await;
    send_cmd(&h, offer, "w").await;
    next_state(&mut rw).await;
    next_state(&mut rb).await;
    propose(&h, "w", "e4d5").await;
    assert_eq!(next_state(&mut rw).await.draw_offer, Some(Color::White));
    next_state(&mut rb).await;
    // Answers are ignored during the duel.
    send_cmd(&h, accept, "b").await;
    win_duel(&h, "w", 1).await;
    let after = until_chess_state(&mut rw).await;
    assert_eq!(after.draw_offer, Some(Color::White));
    until_chess_state(&mut rb).await;
    send_cmd(&h, accept, "b").await;
    assert_eq!(
        expect_ended(&mut rw).await,
        GameResult {
            winner: None,
            reason: ResultReason::DrawAgreement
        }
    );
}

#[tokio::test(start_paused = true)]
async fn pointless_draw_messages_are_ignored() {
    let (h, mut rw, mut rb) = start_both().await;
    send_cmd(&h, accept, "b").await; // nothing to accept
    send_cmd(&h, decline, "w").await; // nothing to decline
    send_cmd(&h, offer, "w").await;
    next_state(&mut rw).await;
    next_state(&mut rb).await;
    send_cmd(&h, accept, "w").await; // own offer
    send_cmd(&h, offer, "w").await; // already open
    send_cmd(&h, offer, "b").await; // another offer is open
    assert_quiet(&mut rw, Duration::from_millis(100)).await;
    assert_quiet(&mut rb, Duration::from_millis(0)).await;
}

#[tokio::test(start_paused = true)]
async fn no_draw_offers_during_a_duel() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    send_cmd(&h, offer, "b").await;
    win_duel(&h, "w", 1).await;
    let after = until_chess_state(&mut rw).await;
    assert_eq!(after.draw_offer, None);
}

#[tokio::test(start_paused = true)]
async fn after_a_duel_the_side_to_move_can_still_run_out_of_time() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    win_duel(&h, "w", 1).await;
    let after = until_chess_state(&mut rw).await;
    assert_eq!(after.clocks.running, Some(Color::Black));
    until_chess_state(&mut rb).await;
    let ended = next_event_within(&mut rw, Duration::from_secs(601)).await;
    let SessionEvent::ToClient(ServerMessage::MatchEnded { result }) = ended else {
        panic!("expected MatchEnded");
    };
    assert_eq!(
        result,
        GameResult {
            winner: Some(Color::White),
            reason: ResultReason::Timeout
        }
    );
}

// ---- check and last move -------------------------------------------------

#[tokio::test(start_paused = true)]
async fn match_state_reports_the_last_move_through_a_duel() {
    let (h, mut rw, mut rb) = start_both().await;
    play_line(&h, &mut rw, &mut rb, &["e2e4"]).await;
    let after_e4 = next_state(&mut rw).await;
    assert_eq!(after_e4.last_move, Some(mv("e2e4")));
    assert_eq!(after_e4.check, None);
    // M1 (plan move-list): both seats get the list.
    assert_eq!(after_e4.moves, [listed("e4", None)]);
    let black_view = next_state(&mut rb).await;
    assert_eq!(black_view.last_move, Some(mv("e2e4")));
    assert_eq!(black_view.moves, [listed("e4", None)]);
    propose(&h, "b", "d7d5").await;
    next_state(&mut rw).await;
    next_state(&mut rb).await;
    propose(&h, "w", "e4d5").await;
    let duel = next_state(&mut rw).await;
    assert!(matches!(duel.phase, PhaseView::Duel { .. }));
    assert_eq!(duel.last_move, Some(mv("d7d5")));
    // The capture is listed once its duel is decided.
    assert_eq!(duel.moves, [listed("e4", None), listed("d5", None)]);
    win_duel(&h, "w", 1).await;
    let after = until_chess_state(&mut rw).await;
    assert_eq!(after.last_move, Some(mv("e4d5")));
    assert_eq!(
        after.moves,
        [
            listed("e4", None),
            listed("d5", None),
            listed("exd5", Some(DuelMark::Won))
        ]
    );
}

fn listed(san: &str, duel: Option<DuelMark>) -> ListedMove {
    ListedMove {
        san: san.into(),
        duel,
    }
}

#[tokio::test(start_paused = true)]
async fn match_state_reports_who_is_in_check() {
    let (h, mut rw, mut rb) = start_both().await;
    play_line(&h, &mut rw, &mut rb, &["e2e4", "e7e5", "d1h5", "b8c6"]).await;
    next_state(&mut rw).await;
    next_state(&mut rb).await;
    propose(&h, "w", "h5f7").await; // a capture: duel, then applied
    win_duel(&h, "w", 1).await;
    assert_eq!(until_chess_state(&mut rw).await.check, Some(Color::Black));
    assert_eq!(until_chess_state(&mut rb).await.check, Some(Color::Black));
}

// ---- the arena pool (plan arena-pool S1, S2) ----

#[test]
fn s1_pick_never_repeats_the_previous_arena_and_reaches_every_one() {
    use rand::SeedableRng;
    // Two arenas, so a no-repeat pick is forced (the real pool has four: plan map-pool).
    let pool = vec![shared::arena::crypt(), shared::arena::courtyard()];
    let mut rng = rand::rngs::StdRng::seed_from_u64(7);
    for _ in 0..200 {
        assert_eq!(pick(&pool, Some("crypt"), &mut rng).name, "courtyard");
        assert_eq!(pick(&pool, Some("courtyard"), &mut rng).name, "crypt");
    }
    let names: std::collections::HashSet<_> =
        (0..200).map(|_| pick(&pool, None, &mut rng).name).collect();
    assert_eq!(names.len(), 2, "a first duel can be in either arena");
    let one = vec![shared::arena::crypt()];
    assert_eq!(
        pick(&one, Some("crypt"), &mut rng).name,
        "crypt",
        "a pool of one"
    );
    let unknown: std::collections::HashSet<_> = (0..200)
        .map(|_| pick(&pool, Some("gone"), &mut rng).name)
        .collect();
    assert_eq!(
        unknown.len(),
        2,
        "an unknown previous arena excludes nothing"
    );
}

fn arena_name(state: &State) -> String {
    match &state.phase {
        PhaseView::Duel { arena, .. } => arena.name.clone(),
        PhaseView::Chess => panic!("expected the duel phase"),
    }
}

#[tokio::test(start_paused = true)]
async fn s2_consecutive_duels_change_arena_and_a_rejoin_keeps_it() {
    // White e4xd5 (a duel that times out: the defender wins, White's pawn is
    // removed), then Black d5xc4 (the second duel).
    let (white, mut rw) = seat("w", "alice");
    let (black, mut rb) = seat("b", "bob");
    let game = ChessGame::from_fen("k7/8/8/3p4/2N1P3/8/8/4K3 w - - 0 1");
    let h = Match::with_game("m1".into(), white, black, game)
        .with_pool(shared::arena::pool())
        .with_arena_seed(11)
        .spawn();
    started(&mut rw, Color::White, "bob").await;
    started(&mut rb, Color::Black, "alice").await;
    let first = white_captures(&h, &mut rw, &mut rb, "e4d5").await;
    let first = arena_name(&first);
    until_chess_state(&mut rw).await; // 60 s: a timeout
    until_chess_state(&mut rb).await;
    propose(&h, "b", "d5c4").await;
    let second = arena_name(&next_state(&mut rb).await);
    next_state(&mut rw).await;
    assert_ne!(first, second, "the second duel draws the other arena");
    h.send(leave("b")).await.unwrap();
    let mut rb2 = rejoin(&h, "token-b", "b2").await;
    let resumed = rejoined(&mut rb2, Color::Black, "alice", "token-b").await;
    assert_eq!(
        arena_name(&resumed),
        second,
        "a rejoin keeps the duel's arena"
    );
}

/// Match history snapshot (plan match-history H4): white account "neo",
/// black guest "bob".
fn neo_vs_bob() -> Match {
    let (mut white, _) = seat("w", "neo");
    white.account = Some(AccountIdentity {
        id: uuid::Uuid::from_u128(1),
        username: "neo".into(),
    });
    let (black, _) = seat("b", "bob");
    Match::new("m1".into(), white, black)
}

#[test]
fn a_finished_match_carries_names_accounts_result_and_times() {
    let before = chrono::Utc::now();
    let m = neo_vs_bob();
    let after = chrono::Utc::now();
    let mate = GameResult {
        winner: Some(Color::White),
        reason: ResultReason::Checkmate,
    };
    let t = after + chrono::Duration::minutes(5);
    let done = m.finished(mate, t);
    assert_eq!(done.names, ["neo".to_string(), "bob".to_string()]);
    assert_eq!(done.sides[0].account, Some(uuid::Uuid::from_u128(1)));
    assert_eq!(done.sides[1].account, None);
    assert_eq!((done.sides[0].score, done.sides[1].score), (1.0, 0.0));
    assert_eq!(done.result, mate);
    assert_eq!(done.finished_at, t);
    assert!(before <= done.started_at && done.started_at <= after);
}

#[test]
fn a_forfeited_seat_keeps_its_name_in_the_finished_match() {
    let mut m = neo_vs_bob();
    let Flow::End(Some(result)) = m.remove(vec![Color::Black]) else {
        panic!("removing black should end the match");
    };
    let done = m.finished(result, chrono::Utc::now());
    assert_eq!(done.names[1], "bob");
    assert_eq!(done.result.reason, ResultReason::OpponentLeft);
}

// ---- duel records (plan duel-detail G1-G3) -----------------------------

use duel::{DUEL_COUNTDOWN, DUEL_TIME_LIMIT};

/// Plays `moves` (uci) alternately, white first, at `now`.
fn play_at(m: &mut Match, moves: &[&str], now: Instant) {
    for (i, uci) in moves.iter().enumerate() {
        let session = if i % 2 == 0 { "w" } else { "b" };
        let flow = m.handle(
            MatchCommand::ProposeMove {
                session_id: session.into(),
                mv: mv(uci),
            },
            now,
        );
        assert!(matches!(flow, Flow::Continue), "{uci}");
    }
}

#[test]
fn a_finished_match_carries_its_decided_duels_in_order() {
    let (white, _rw) = seat("w", "alice");
    let (black, _rb) = seat("b", "bob");
    let mut m = Match::new("m1".into(), white, black).with_pool(arena::pool());
    let t0 = Instant::now();
    // Duel 1: white pawn takes d5; after the countdown the defender fires
    // once, then time runs out: a hit or a tie, the defender wins either way.
    play_at(&mut m, &["e2e4", "d7d5", "e4d5"], t0);
    let fight = t0 + DUEL_COUNTDOWN;
    assert!(matches!(
        m.handle(trigger("b", 1, true), fight),
        Flow::Continue
    ));
    assert!(matches!(m.on_tick(fight), Flow::Continue));
    assert!(matches!(m.before(fight + DUEL_TIME_LIMIT), Flow::Continue));
    assert!(matches!(m.phase, MatchPhase::Chess), "duel 1 over");
    assert_eq!(m.game.side_to_move(), Color::Black);
    // Duel 2: black pawn takes c3; white is gone 5 s into the fight and
    // never returns.
    let t1 = fight + DUEL_TIME_LIMIT;
    for (session, uci) in [("b", "d5d4"), ("w", "c2c3"), ("b", "d4c3")] {
        let cmd = MatchCommand::ProposeMove {
            session_id: session.into(),
            mv: mv(uci),
        };
        assert!(matches!(m.handle(cmd, t1), Flow::Continue), "{uci}");
    }
    assert!(matches!(m.phase, MatchPhase::Duel { .. }), "duel 2 running");
    let leave = MatchCommand::Leave {
        session_id: "w".into(),
    };
    let left_at = t1 + DUEL_COUNTDOWN + Duration::from_secs(5);
    let flow = m.handle(leave, left_at);
    assert!(matches!(flow, Flow::Continue));
    // Its grace runs out: it loses duel 2, the match goes on (plan reconnect D4)…
    assert!(matches!(
        m.before(left_at + Duration::from_secs(15)),
        Flow::Continue
    ));
    // …until its away budget runs out.
    let Flow::End(Some(result)) = m.before(left_at + AWAY_BUDGET) else {
        panic!("white never came back: the match should end");
    };
    let done = m.finished(result, chrono::Utc::now());
    assert_eq!(done.duels.len(), 2);

    let first = &done.duels[0];
    assert_eq!(first.mv, mv("e4d5"));
    assert_eq!(first.attacker, pawn(Color::White));
    assert_eq!(first.defender, PieceKind::Pawn);
    assert_eq!(
        (first.winner, first.reason),
        (DuelRole::Defender, DuelEndReason::Timeout)
    );
    assert_eq!(first.duration_ms, 60_000);
    assert_eq!((first.duelists[0].shots, first.duelists[1].shots), (0, 1));
    // A hit or a miss: only a hit takes health, and only from the attacker.
    let hits = first.duelists[1].hits;
    assert!(hits <= 1);
    assert_eq!(first.duelists[0].health < 100, hits == 1);
    assert_eq!(first.duelists[1].health, 100);

    let second = &done.duels[1];
    assert_eq!(second.mv, mv("d4c3"));
    assert_eq!(second.attacker, pawn(Color::Black));
    assert_eq!(
        (second.winner, second.reason),
        (DuelRole::Attacker, DuelEndReason::Abandoned)
    );
    assert_eq!(second.duration_ms, 5_000);
    let pool: Vec<String> = arena::pool().into_iter().map(|a| a.name).collect();
    assert!(pool.contains(&first.arena) && pool.contains(&second.arena));
    assert_ne!(first.arena, second.arena, "never the previous duel's arena");
}

#[test]
fn a_duel_cut_short_by_the_match_ending_is_not_recorded() {
    let (white, _rw) = seat("w", "alice");
    let (black, _rb) = seat("b", "bob");
    let mut m = Match::new("m1".into(), white, black);
    let t0 = Instant::now();
    play_at(&mut m, &["e2e4", "d7d5", "e4d5"], t0);
    assert!(matches!(m.before(t0 + DUEL_TIME_LIMIT), Flow::Continue));
    let t1 = t0 + DUEL_TIME_LIMIT;
    for (session, uci) in [("b", "d5d4"), ("w", "c2c3"), ("b", "d4c3")] {
        let cmd = MatchCommand::ProposeMove {
            session_id: session.into(),
            mv: mv(uci),
        };
        assert!(matches!(m.handle(cmd, t1), Flow::Continue), "{uci}");
    }
    let resign = MatchCommand::Resign {
        session_id: "w".into(),
    };
    let Flow::End(Some(result)) = m.handle(resign, t1 + Duration::from_secs(3)) else {
        panic!("a resignation ends the match");
    };
    let done = m.finished(result, chrono::Utc::now());
    assert_eq!(done.duels.len(), 1, "only the decided first duel");
    assert_eq!(done.duels[0].mv, mv("e4d5"));
}

#[test]
fn a_match_without_a_capture_has_no_duels() {
    let m = neo_vs_bob();
    let result = GameResult {
        winner: None,
        reason: ResultReason::DrawAgreement,
    };
    assert!(m.finished(result, chrono::Utc::now()).duels.is_empty());
}

// ---- away and the duels (plan reconnect) -----------------------------------

/// e4 d5 Nc3, then white leaves: black to move with d5xe4 available.
async fn white_away_black_can_capture(h: &MatchHandle, rw: &mut Rx, rb: &mut Rx) {
    play_line(h, rw, rb, &["e2e4", "d7d5", "b1c3"]).await;
    next_state(rw).await;
    next_state(rb).await;
    h.send(leave("w")).await.unwrap();
    assert_eq!(next_state(rb).await.opponent_away_ms, Some(60_000));
}

// S7's start, S20: a capture against an away seat starts the duel paused, waiting for it.
#[tokio::test(start_paused = true)]
async fn a_duel_against_an_away_player_starts_paused_waiting_for_it() {
    let (h, mut rw, mut rb) = start_both().await;
    white_away_black_can_capture(&h, &mut rw, &mut rb).await;
    advance(Duration::from_secs(5)).await;
    propose(&h, "b", "d5e4").await;
    let duel = next_state(&mut rb).await;
    let (waiting_for, grace_ms, _) = pause_of(&duel);
    assert_eq!(waiting_for, Some(Color::White));
    assert_eq!(grace_ms, Some(15_000));
    assert_eq!(duel.opponent_away_ms, Some(55_000));
}

// S5, S6 (away rejoin): a chess-phase rejoin takes the seat back; the budget is charged.
#[tokio::test(start_paused = true)]
async fn an_away_player_rejoins_in_the_chess_phase_and_its_budget_is_charged() {
    let (h, mut rw, mut rb) = start_both().await;
    h.send(leave("w")).await.unwrap();
    next_state(&mut rb).await;
    advance(Duration::from_secs(10)).await;
    let mut rw2 = rejoin(&h, "token-w", "w2").await;
    let back = rejoined(&mut rw2, Color::White, "bob", "token-w").await;
    assert!(matches!(back.phase, PhaseView::Chess));
    assert_eq!(back.legal_moves.len(), 20);
    assert_eq!(next_state(&mut rb).await.opponent_away_ms, None);
    // An away seat's old session is not told it was replaced: it gets nothing.
    assert!(rw.try_recv().is_err());
    // 50 s of budget left.
    h.send(leave("w2")).await.unwrap();
    assert_eq!(next_state(&mut rb).await.opponent_away_ms, Some(50_000));
    assert_quiet(&mut rb, Duration::from_millis(49_999)).await;
    advance(Duration::from_millis(1)).await;
    assert_eq!(expect_ended(&mut rb).await, left(Color::Black));
}

// S6 (takeover), S15: a chess-phase rejoin onto a seated session replaces it; its late Leave is ignored.
#[tokio::test(start_paused = true)]
async fn a_chess_phase_rejoin_takes_over_a_seated_session() {
    let (h, mut rw, mut rb) = start_both().await;
    let mut rw2 = rejoin(&h, "token-w", "w2").await;
    rejoined(&mut rw2, Color::White, "bob", "token-w").await;
    assert!(matches!(next_event(&mut rw).await, SessionEvent::Replaced));
    assert_eq!(next_state(&mut rb).await.opponent_away_ms, None);
    h.send(leave("w")).await.unwrap();
    assert_quiet(&mut rb, Duration::from_millis(100)).await;
    // The new session plays on.
    propose(&h, "w2", "e2e4").await;
    assert_eq!(next_state(&mut rb).await.side_to_move, Color::Black);
}

// S9: away time in a duel is charged to the budget too.
#[tokio::test(start_paused = true)]
async fn away_time_in_a_duel_uses_the_away_budget() {
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    h.send(leave("w")).await.unwrap();
    next_state_skipping_snapshots(&mut rb).await;
    advance(Duration::from_secs(10)).await;
    let mut rw2 = rejoin(&h, "token-w", "w2").await;
    rejoined(&mut rw2, Color::White, "bob", "token-w").await;
    next_state_skipping_snapshots(&mut rb).await;
    h.send(leave("w2")).await.unwrap();
    let paused = next_state_skipping_snapshots(&mut rb).await;
    assert_eq!(paused.opponent_away_ms, Some(50_000));
    assert_eq!(pause_of(&paused).1, Some(5_000));
}

// S16: a draw offer stands while a player is away.
#[tokio::test(start_paused = true)]
async fn a_draw_offer_stands_while_a_player_is_away() {
    let (h, mut rw, mut rb) = start_both().await;
    h.send(MatchCommand::OfferDraw {
        session_id: "w".into(),
    })
    .await
    .unwrap();
    next_state(&mut rw).await;
    next_state(&mut rb).await;
    // The receiver leaves and comes back: the offer is still there.
    h.send(leave("b")).await.unwrap();
    next_state(&mut rw).await;
    let mut rb2 = rejoin(&h, "token-b", "b2").await;
    let back = rejoined(&mut rb2, Color::Black, "alice", "token-b").await;
    assert_eq!(back.draw_offer, Some(Color::White));
    next_state(&mut rw).await;
    // The offerer leaves; the receiver may still accept.
    h.send(leave("w")).await.unwrap();
    next_state(&mut rb2).await;
    h.send(MatchCommand::AcceptDraw {
        session_id: "b2".into(),
    })
    .await
    .unwrap();
    assert_eq!(
        expect_ended(&mut rb2).await,
        GameResult {
            winner: None,
            reason: ResultReason::DrawAgreement,
        }
    );
}

// S18 (D14): a rejoin arriving as the budget runs out finds the match over.
#[tokio::test(start_paused = true)]
async fn a_rejoin_at_the_budgets_last_instant_is_too_late() {
    let (h, _rw, mut rb) = start_both().await;
    h.send(leave("w")).await.unwrap();
    next_state(&mut rb).await;
    advance(Duration::from_millis(59_999)).await;
    let mut late = rejoin(&h, "token-w", "w2").await;
    advance(Duration::from_millis(1)).await;
    assert_eq!(expect_ended(&mut rb).await, left(Color::Black));
    // Never seated: its channel closes with nothing sent.
    assert!(timeout(Duration::from_secs(1), late.recv())
        .await
        .unwrap()
        .is_none());
}

// S7: a capture against an away seat; its grace runs out: it loses the duel, the match goes on.
#[tokio::test(start_paused = true)]
async fn an_away_player_loses_the_duel_its_opponent_starts_and_stays_away() {
    let (h, mut rw, mut rb) = start_both().await;
    white_away_black_can_capture(&h, &mut rw, &mut rb).await;
    propose(&h, "b", "d5e4").await;
    next_state(&mut rb).await;
    let ended = next_message_within(&mut rb, Duration::from_secs(16)).await;
    assert!(matches!(
        ended,
        ServerMessage::DuelEnded {
            winner: DuelRole::Attacker,
            reason: DuelEndReason::Abandoned,
            ..
        }
    ));
    let after = next_state(&mut rb).await;
    assert_eq!(after.phase, PhaseView::Chess);
    assert_eq!(after.board.get(sq("e4")), Some(pawn(Color::Black)));
    assert_eq!(after.opponent_away_ms, Some(45_000));
    assert!(!h.is_closed());
}

// S14, S22: a budget smaller than the grace forfeits inside the duel, with no duel_ended.
#[tokio::test(start_paused = true)]
async fn a_budget_running_out_in_a_duel_forfeits_before_the_grace() {
    let (h, mut rw, mut rb) = start_both().await;
    white_away_black_can_capture(&h, &mut rw, &mut rb).await;
    advance(Duration::from_secs(55)).await;
    let mut rw2 = rejoin(&h, "token-w", "w2").await;
    rejoined(&mut rw2, Color::White, "bob", "token-w").await;
    next_state(&mut rb).await;
    propose(&h, "b", "d5e4").await;
    next_state(&mut rb).await;
    h.send(leave("w2")).await.unwrap();
    let paused = next_state_skipping_snapshots(&mut rb).await;
    assert_eq!(paused.opponent_away_ms, Some(5_000));
    // The duel's own field stays the plain grace (S22).
    assert_eq!(pause_of(&paused).1, Some(15_000));
    let left_at = Instant::now();
    let msg = next_message_within(&mut rb, Duration::from_secs(6)).await;
    assert_eq!(
        msg,
        ServerMessage::MatchEnded {
            result: left(Color::Black)
        }
    );
    assert_eq!(Instant::now() - left_at, Duration::from_secs(5));
}

// S14b (D11): the duel a budget forfeit cuts short is not recorded.
#[test]
fn a_duel_cut_short_by_a_budget_forfeit_is_not_recorded() {
    let (white, _rw) = seat("w", "alice");
    let (black, _rb) = seat("b", "bob");
    let mut m = Match::new("m1".into(), white, black);
    let t0 = Instant::now();
    play_at(&mut m, &["e2e4", "d7d5", "b1c3"], t0);
    assert!(matches!(m.handle(leave("w"), t0), Flow::Continue));
    let capture = MatchCommand::ProposeMove {
        session_id: "b".into(),
        mv: mv("d5e4"),
    };
    let t1 = t0 + Duration::from_secs(50);
    assert!(matches!(m.handle(capture, t1), Flow::Continue));
    let Flow::End(Some(result)) = m.before(t0 + AWAY_BUDGET) else {
        panic!("the budget ran out");
    };
    assert_eq!(result, left(Color::Black));
    assert!(m.finished(result, chrono::Utc::now()).duels.is_empty());
}

/// Only states may be queued: no `MatchEnded` was sent (plan reconnect D5).
fn no_match_ended(rx: &mut Rx) {
    while let Ok(event) = rx.try_recv() {
        assert!(
            matches!(
                event,
                SessionEvent::ToClient(
                    ServerMessage::MatchState { .. } | ServerMessage::Snapshot { .. }
                )
            ),
            "no match_ended may be sent"
        );
    }
}

// S10, S10b: both away; the first budget to run out ends the match with no result.
#[tokio::test(start_paused = true)]
async fn when_both_are_away_the_first_budget_out_ends_the_match_with_no_result() {
    let (h, mut rw, mut rb) = start_both().await;
    h.send(leave("w")).await.unwrap();
    next_state(&mut rb).await;
    advance(Duration::from_secs(50)).await;
    h.send(leave("b")).await.unwrap();
    for _ in 0..3 {
        tokio::task::yield_now().await;
    }
    advance(Duration::from_millis(9_999)).await;
    tokio::task::yield_now().await;
    assert!(!h.is_closed(), "white still has 1 ms");
    advance(Duration::from_millis(1)).await;
    expect_stopped(&h).await;
    no_match_ended(&mut rw);
    no_match_ended(&mut rb);
}

// S17: both leave at once: no result at 60 s.
#[tokio::test(start_paused = true)]
async fn when_both_leave_at_once_the_match_ends_with_no_result() {
    let (h, mut rw, mut rb) = start_both().await;
    h.send(leave("w")).await.unwrap();
    h.send(leave("b")).await.unwrap();
    for _ in 0..3 {
        tokio::task::yield_now().await;
    }
    advance(AWAY_BUDGET).await;
    expect_stopped(&h).await;
    no_match_ended(&mut rw);
    no_match_ended(&mut rb);
}

// D5 in a sync test: the result is none, so nothing is recorded.
#[test]
fn both_away_at_a_budget_expiry_is_no_result() {
    let (white, _rw) = seat("w", "alice");
    let (black, _rb) = seat("b", "bob");
    let mut m = Match::new("m1".into(), white, black);
    let t0 = Instant::now();
    assert!(matches!(m.handle(leave("w"), t0), Flow::Continue));
    assert!(matches!(
        m.handle(leave("b"), t0 + Duration::from_secs(50)),
        Flow::Continue
    ));
    assert!(matches!(m.before(t0 + AWAY_BUDGET), Flow::End(None)));
}

// S12 in a duel: a stalled duelist forfeits at once too (D7).
#[test]
fn a_stalled_duelist_forfeits_at_once() {
    // Room for the three states up to the duel, never read.
    let (tx, _stalled) = mpsc::channel(3);
    let white = Seat {
        session_id: "w".into(),
        name: "alice".into(),
        tx,
        rejoin_token: "token-w".into(),
        account: None,
        bot: None,
    };
    let (black, _rb) = seat("b", "bob");
    let mut m = Match::new("m1".into(), white, black);
    let t0 = Instant::now();
    play_at(&mut m, &["e2e4", "d7d5", "e4d5"], t0);
    assert!(matches!(m.phase, MatchPhase::Duel { .. }));
    let flow = m.seats_failed(vec![(Color::White, Failure::Full)], t0);
    assert!(matches!(flow, Flow::End(Some(r)) if r == left(Color::Black)));
}

// ---- rematch (plan rematch R1-R11) ---------------------------------------

fn offer_rematch(session_id: String) -> MatchCommand {
    MatchCommand::OfferRematch { session_id }
}
fn accept_rematch(session_id: String) -> MatchCommand {
    MatchCommand::AcceptRematch { session_id }
}
fn decline_rematch(session_id: String) -> MatchCommand {
    MatchCommand::DeclineRematch { session_id }
}
fn leave_rematch(session_id: String) -> MatchCommand {
    MatchCommand::LeaveRematch { session_id }
}

/// The next event, which must be a message for the client.
async fn next_msg(rx: &mut Rx) -> ServerMessage {
    match next_event(rx).await {
        SessionEvent::ToClient(msg) => msg,
        _ => panic!("expected a message for the client"),
    }
}

async fn expect_available(rx: &mut Rx) {
    assert!(matches!(
        next_msg(rx).await,
        ServerMessage::RematchAvailable
    ));
}

async fn expect_rematch_closed(rx: &mut Rx) {
    assert!(matches!(next_msg(rx).await, ServerMessage::RematchClosed));
}

async fn expect_offered(rx: &mut Rx) -> Color {
    match next_msg(rx).await {
        ServerMessage::RematchOffered { by } => by,
        _ => panic!("expected RematchOffered"),
    }
}

/// After game over: both seats get `RematchAvailable`, nothing until the
/// 30 s deadline, then `RematchClosed`; the task stops.
async fn expect_window_expires(h: &MatchHandle, rw: &mut Rx, rb: &mut Rx) {
    expect_available(rw).await;
    expect_available(rb).await;
    assert_quiet(rw, REMATCH_WINDOW - Duration::from_millis(1)).await;
    advance(Duration::from_millis(1)).await;
    expect_rematch_closed(rw).await;
    expect_rematch_closed(rb).await;
    expect_stopped(h).await;
}

/// The match stopped and dropped its senders: `rx` gets nothing more.
async fn expect_no_more(rx: &mut Rx) {
    assert!(timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("channel should close")
        .is_none());
}

/// "m1" ended by white resigning; both seats saw `MatchEnded` and
/// `RematchAvailable`.
async fn finished_pairing() -> (MatchHandle, Rx, Rx) {
    let (h, mut rw, mut rb) = start_both().await;
    send_cmd(&h, resign, "w").await;
    for rx in [&mut rw, &mut rb] {
        expect_ended(rx).await;
        expect_available(rx).await;
    }
    (h, rw, rb)
}

/// A seat plus a spare sender into its queue, to fill it from the test.
fn seat_with_filler(session_id: &str, name: &str) -> (Seat, Rx, mpsc::Sender<SessionEvent>) {
    let (seat, rx) = seat(session_id, name);
    let filler = seat.tx.clone();
    (seat, rx, filler)
}

/// Fill `tx`'s queue, leaving `room` free slots.
fn fill(tx: &mpsc::Sender<SessionEvent>, room: usize) {
    while tx.capacity() > room {
        tx.try_send(SessionEvent::Replaced).unwrap();
    }
}

/// Take the filler events off the front of `rx`.
fn drain_fillers(rx: &mut Rx) {
    let mut n = 0;
    while let Ok(SessionEvent::Replaced) = rx.try_recv() {
        n += 1;
    }
    assert!(n > 0, "expected filler events");
}

/// "m1" (alice white on session "w", bob black on "b") whose seat queues
/// the test can also fill.
fn start_fillable() -> (MatchHandle, Rx, Rx, [mpsc::Sender<SessionEvent>; 2]) {
    let (white, rw, fw) = seat_with_filler("w", "alice");
    let (black, rb, fb) = seat_with_filler("b", "bob");
    (
        Match::new("m1".into(), white, black).spawn(),
        rw,
        rb,
        [fw, fb],
    )
}

/// `start_fillable`, both seats past their start.
async fn start_fillable_both() -> (MatchHandle, Rx, Rx, [mpsc::Sender<SessionEvent>; 2]) {
    let (h, mut rw, mut rb, fillers) = start_fillable();
    started(&mut rw, Color::White, "bob").await;
    started(&mut rb, Color::Black, "alice").await;
    (h, rw, rb, fillers)
}

/// What a seat learns from a match start.
struct Start {
    handle: MatchHandle,
    match_id: String,
    side: Color,
    opponent: String,
    token: String,
    time_control: TimeControl,
    opponent_bot: Option<shared::protocol::Difficulty>,
    state: State,
}

/// Reads `Assigned`, `MatchStarted` and the first `MatchState`, in order.
async fn any_start(rx: &mut Rx) -> Start {
    let (handle, side) = match next_event(rx).await {
        SessionEvent::Assigned(handle, side) => (handle, side),
        _ => panic!("first event must be Assigned"),
    };
    let ServerMessage::MatchStarted {
        match_id,
        side: started_side,
        opponent_name,
        rejoin_token,
        time_control,
        opponent_bot,
    } = next_msg(rx).await
    else {
        panic!("second event must be MatchStarted");
    };
    assert_eq!(started_side, side);
    Start {
        handle,
        match_id,
        side,
        opponent: opponent_name,
        token: rejoin_token,
        time_control,
        opponent_bot,
        state: next_state(rx).await,
    }
}

/// White offers; both see it.
async fn white_offers(h: &MatchHandle, rw: &mut Rx, rb: &mut Rx) {
    send_cmd(h, offer_rematch, "w").await;
    assert_eq!(expect_offered(rw).await, Color::White);
    assert_eq!(expect_offered(rb).await, Color::White);
}

/// White offers, black accepts; returns each seat's start of the rematch.
async fn accepted_rematch(h: &MatchHandle, rw: &mut Rx, rb: &mut Rx) -> (Start, Start) {
    white_offers(h, rw, rb).await;
    send_cmd(h, accept_rematch, "b").await;
    (any_start(rw).await, any_start(rb).await)
}

// R1
#[tokio::test(start_paused = true)]
async fn game_over_keeps_connected_players_available_for_a_rematch() {
    let (h, mut rw, mut rb) = start_both().await;
    send_cmd(&h, resign, "w").await;
    let result = GameResult {
        winner: Some(Color::Black),
        reason: ResultReason::Resignation,
    };
    for rx in [&mut rw, &mut rb] {
        assert_eq!(expect_ended(rx).await, result);
        expect_available(rx).await;
    }
    assert!(!h.is_closed());
}

// R2
#[tokio::test(start_paused = true)]
async fn an_away_seat_gets_no_rematch_window() {
    let (h, _rw, mut rb) = start_both().await;
    h.send(leave("w")).await.unwrap();
    next_state(&mut rb).await;
    send_cmd(&h, resign, "b").await;
    expect_ended(&mut rb).await;
    expect_stopped(&h).await;
    expect_no_more(&mut rb).await;
}

#[tokio::test(start_paused = true)]
async fn a_seat_whose_receiver_is_gone_at_the_end_gets_no_rematch_window() {
    let (h, rw, mut rb) = start_both().await;
    drop(rw);
    send_cmd(&h, resign, "b").await;
    expect_ended(&mut rb).await;
    expect_stopped(&h).await;
    expect_no_more(&mut rb).await;
}

#[tokio::test(start_paused = true)]
async fn a_full_queue_that_misses_match_ended_gets_no_rematch_window() {
    let (h, _rw, mut rb, [fw, _]) = start_fillable_both().await;
    fill(&fw, 0);
    send_cmd(&h, resign, "b").await;
    // Bob's `MatchEnded` may wait behind alice's full queue.
    tokio::task::yield_now().await;
    advance(MATCH_ENDED_TIMEOUT).await;
    expect_ended(&mut rb).await;
    expect_stopped(&h).await;
    expect_no_more(&mut rb).await;
}

#[tokio::test(start_paused = true)]
async fn availability_that_reaches_only_one_seat_is_revoked() {
    let (h, _rw, mut rb, [fw, _]) = start_fillable_both().await;
    // Room for `MatchEnded` only.
    fill(&fw, 1);
    send_cmd(&h, resign, "b").await;
    expect_ended(&mut rb).await;
    expect_available(&mut rb).await;
    expect_rematch_closed(&mut rb).await;
    expect_stopped(&h).await;
}

// R3
#[tokio::test(start_paused = true)]
async fn one_rematch_offer_is_open_at_a_time() {
    let (h, mut rw, mut rb) = finished_pairing().await;
    white_offers(&h, &mut rw, &mut rb).await;
    send_cmd(&h, offer_rematch, "w").await;
    send_cmd(&h, offer_rematch, "b").await;
    send_cmd(&h, accept_rematch, "w").await;
    send_cmd(&h, decline_rematch, "w").await;
    send_cmd(&h, accept_rematch, "stranger").await;
    assert_quiet(&mut rw, Duration::from_millis(100)).await;
    assert_quiet(&mut rb, Duration::ZERO).await;
    assert!(!h.is_closed());
}

#[tokio::test(start_paused = true)]
async fn an_offer_that_cannot_reach_a_seat_closes_the_pairing() {
    let (h, mut rw, mut rb, [_, fb]) = start_fillable_both().await;
    send_cmd(&h, resign, "w").await;
    for rx in [&mut rw, &mut rb] {
        expect_ended(rx).await;
        expect_available(rx).await;
    }
    fill(&fb, 0);
    send_cmd(&h, offer_rematch, "w").await;
    assert_eq!(expect_offered(&mut rw).await, Color::White);
    expect_rematch_closed(&mut rw).await;
    expect_stopped(&h).await;
}

// R4
#[tokio::test(start_paused = true)]
async fn an_accepted_rematch_starts_a_fresh_match_with_sides_swapped() {
    let (h, mut rw, mut rb) = finished_pairing().await;
    let (alice, bob) = accepted_rematch(&h, &mut rw, &mut rb).await;
    assert_ne!(alice.match_id, "m1");
    assert_eq!(alice.match_id, bob.match_id);
    assert_eq!((alice.side, bob.side), (Color::Black, Color::White));
    assert_eq!(
        (alice.opponent.as_str(), bob.opponent.as_str()),
        ("bob", "alice")
    );
    assert_eq!(alice.time_control, TimeControl::DEFAULT);
    assert_eq!(bob.time_control, TimeControl::DEFAULT);
    assert_ne!(alice.token, "token-w");
    assert_ne!(bob.token, "token-b");
    assert_ne!(alice.token, bob.token);
    for state in [&alice.state, &bob.state] {
        assert_eq!(state.phase, PhaseView::Chess);
        assert_eq!(state.board, Board::standard());
        assert_eq!(state.side_to_move, Color::White);
        assert_eq!(state.clocks, FULL_CLOCKS);
        // M3 (plan move-list): a fresh list.
        assert!(state.moves.is_empty());
    }
    assert_eq!(bob.state.legal_moves.len(), 20);
    expect_stopped(&h).await;
    // The fresh match plays: bob (now white) moves.
    propose(&bob.handle, "b", "e2e4").await;
    assert_eq!(next_state(&mut rw).await.side_to_move, Color::Black);
}

#[tokio::test(start_paused = true)]
async fn a_rematch_keeps_the_time_control() {
    let (h, mut rw, mut rb) = start_timed(blitz());
    started_timed(&mut rw).await;
    started_timed(&mut rb).await;
    send_cmd(&h, resign, "w").await;
    for rx in [&mut rw, &mut rb] {
        expect_ended(rx).await;
        expect_available(rx).await;
    }
    let (alice, bob) = accepted_rematch(&h, &mut rw, &mut rb).await;
    assert_eq!(alice.time_control, blitz());
    assert_eq!(bob.state.clocks.white_ms, 180_000);
}

#[tokio::test(start_paused = true)]
async fn a_queued_start_waits_for_room_and_keeps_full_clocks() {
    let (white, mut rw, fw) = seat_with_filler("w", "alice");
    let (black, mut rb) = seat("b", "bob");
    fill(&fw, 0);
    let _h = Match::new("m1".into(), white, black).spawn();
    advance(Duration::from_secs(5)).await;
    drain_fillers(&mut rw);
    let alice = any_start(&mut rw).await;
    let bob = any_start(&mut rb).await;
    for state in [&alice.state, &bob.state] {
        assert_eq!(state.clocks, FULL_CLOCKS);
    }
}

#[tokio::test(start_paused = true)]
async fn a_rematch_start_waits_for_room_and_keeps_full_clocks() {
    let (h, mut rw, mut rb, [fw, _]) = start_fillable_both().await;
    send_cmd(&h, resign, "w").await;
    for rx in [&mut rw, &mut rb] {
        expect_ended(rx).await;
        expect_available(rx).await;
    }
    white_offers(&h, &mut rw, &mut rb).await;
    fill(&fw, 0);
    send_cmd(&h, accept_rematch, "b").await;
    advance(Duration::from_secs(5)).await;
    drain_fillers(&mut rw);
    let alice = any_start(&mut rw).await;
    let bob = any_start(&mut rb).await;
    for state in [&alice.state, &bob.state] {
        assert_eq!(state.clocks, FULL_CLOCKS);
    }
}

#[tokio::test(start_paused = true)]
async fn a_seat_gone_during_a_rematch_start_forfeits_the_fresh_match() {
    let (h, mut rw, mut rb, [fw, _]) = start_fillable_both().await;
    send_cmd(&h, resign, "w").await;
    for rx in [&mut rw, &mut rb] {
        expect_ended(rx).await;
        expect_available(rx).await;
    }
    white_offers(&h, &mut rw, &mut rb).await;
    fill(&fw, 0);
    send_cmd(&h, accept_rematch, "b").await;
    advance(Duration::from_secs(1)).await;
    drop(rw);
    // Bob (now white) gets the start and then the normal result.
    assert!(matches!(
        next_event(&mut rb).await,
        SessionEvent::Assigned(_, Color::White)
    ));
    assert!(matches!(
        next_msg(&mut rb).await,
        ServerMessage::MatchStarted { .. }
    ));
    assert_eq!(expect_ended(&mut rb).await, left(Color::White));
}

// R5
#[tokio::test(start_paused = true)]
async fn declining_a_rematch_closes_it_for_both() {
    let (h, mut rw, mut rb) = finished_pairing().await;
    // No open offer: nothing to decline.
    send_cmd(&h, decline_rematch, "b").await;
    white_offers(&h, &mut rw, &mut rb).await;
    send_cmd(&h, decline_rematch, "b").await;
    for rx in [&mut rw, &mut rb] {
        expect_rematch_closed(rx).await;
    }
    expect_stopped(&h).await;
    assert!(h.send(accept_rematch("b".into())).await.is_err());
}

// R6
#[tokio::test(start_paused = true)]
async fn leaving_the_game_over_screen_closes_rematch_for_both() {
    for who in ["w", "b"] {
        let (h, mut rw, mut rb) = finished_pairing().await;
        send_cmd(&h, leave_rematch, who).await;
        for rx in [&mut rw, &mut rb] {
            expect_rematch_closed(rx).await;
        }
        expect_stopped(&h).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_leave_after_game_over_closes_rematch_too() {
    let (h, mut rw, mut rb) = finished_pairing().await;
    h.send(leave("b")).await.unwrap();
    for rx in [&mut rw, &mut rb] {
        expect_rematch_closed(rx).await;
    }
    expect_stopped(&h).await;
}

#[tokio::test(start_paused = true)]
async fn a_dropped_receiver_closes_rematch_for_the_other() {
    let (h, rw, mut rb) = finished_pairing().await;
    drop(rw);
    expect_rematch_closed(&mut rb).await;
    expect_stopped(&h).await;
}

// R7
#[tokio::test(start_paused = true)]
async fn an_offer_does_not_move_the_rematch_deadline() {
    let (h, mut rw, mut rb) = finished_pairing().await;
    advance(Duration::from_secs(10)).await;
    white_offers(&h, &mut rw, &mut rb).await;
    assert_quiet(&mut rw, Duration::from_millis(19_999)).await;
    advance(Duration::from_millis(1)).await;
    for rx in [&mut rw, &mut rb] {
        expect_rematch_closed(rx).await;
    }
    expect_stopped(&h).await;
}

#[tokio::test(start_paused = true)]
async fn an_accept_at_the_deadline_starts_nothing() {
    let (h, mut rw, mut rb) = finished_pairing().await;
    white_offers(&h, &mut rw, &mut rb).await;
    advance(REMATCH_WINDOW).await;
    let _ = h.send(accept_rematch("b".into())).await;
    for rx in [&mut rw, &mut rb] {
        expect_rematch_closed(rx).await;
    }
    expect_stopped(&h).await;
    expect_no_more(&mut rw).await;
}

#[tokio::test(start_paused = true)]
async fn the_deadline_counts_from_the_end_not_from_slow_final_sends() {
    let (h, mut rw, mut rb, [fw, _]) = start_fillable_both().await;
    fill(&fw, 0);
    send_cmd(&h, resign, "w").await;
    advance(Duration::from_millis(500)).await;
    drain_fillers(&mut rw);
    for rx in [&mut rw, &mut rb] {
        expect_ended(rx).await;
        expect_available(rx).await;
    }
    assert_quiet(&mut rw, Duration::from_millis(29_499)).await;
    advance(Duration::from_millis(1)).await;
    for rx in [&mut rw, &mut rb] {
        expect_rematch_closed(rx).await;
    }
}

// R8
#[tokio::test(start_paused = true)]
async fn an_old_token_cannot_rejoin_a_finished_match() {
    let (h, mut rw, mut rb) = finished_pairing().await;
    let (tx, mut rx) = mpsc::channel(8);
    h.send(MatchCommand::Rejoin {
        token: "token-w".into(),
        session_id: "w2".into(),
        tx,
    })
    .await
    .unwrap();
    assert!(matches!(
        next_msg(&mut rx).await,
        ServerMessage::RejoinRejected
    ));
    assert_quiet(&mut rw, Duration::from_millis(100)).await;
    assert_quiet(&mut rb, Duration::ZERO).await;
}

#[tokio::test(start_paused = true)]
async fn chess_commands_after_game_over_do_nothing() {
    let (h, mut rw, mut rb) = finished_pairing().await;
    propose(&h, "b", "e7e5").await;
    send_cmd(&h, resign, "b").await;
    send_cmd(&h, offer, "b").await;
    send_cmd(&h, accept, "w").await;
    send_cmd(&h, decline, "w").await;
    h.send(forward(1)).await.unwrap();
    assert_quiet(&mut rw, Duration::from_millis(100)).await;
    assert_quiet(&mut rb, Duration::ZERO).await;
}

#[tokio::test(start_paused = true)]
async fn rematch_commands_during_a_match_do_nothing() {
    let (h, mut rw, mut rb) = start_both().await;
    for cmd in [
        offer_rematch,
        accept_rematch,
        decline_rematch,
        leave_rematch,
    ] {
        send_cmd(&h, cmd, "w").await;
        send_cmd(&h, cmd, "b").await;
    }
    assert_quiet(&mut rw, Duration::from_millis(100)).await;
    assert_quiet(&mut rb, Duration::ZERO).await;
    propose(&h, "w", "e2e4").await;
    assert_eq!(next_state(&mut rb).await.side_to_move, Color::Black);
}

// R9
#[tokio::test(start_paused = true)]
async fn accept_then_leave_starts_the_rematch() {
    let (h, mut rw, mut rb) = finished_pairing().await;
    white_offers(&h, &mut rw, &mut rb).await;
    h.send(accept_rematch("b".into())).await.unwrap();
    let _ = h.send(leave_rematch("w".into())).await;
    let alice = any_start(&mut rw).await;
    any_start(&mut rb).await;
    assert_ne!(alice.match_id, "m1");
    expect_stopped(&h).await;
}

#[tokio::test(start_paused = true)]
async fn leave_then_accept_closes_without_a_rematch() {
    let (h, mut rw, mut rb) = finished_pairing().await;
    white_offers(&h, &mut rw, &mut rb).await;
    h.send(leave_rematch("w".into())).await.unwrap();
    let _ = h.send(accept_rematch("b".into())).await;
    for rx in [&mut rw, &mut rb] {
        expect_rematch_closed(rx).await;
    }
    expect_stopped(&h).await;
    expect_no_more(&mut rb).await;
}

#[tokio::test(start_paused = true)]
async fn a_receiver_dropped_before_the_accept_closes_without_a_rematch() {
    let (h, mut rw, mut rb) = finished_pairing().await;
    white_offers(&h, &mut rw, &mut rb).await;
    drop(rw);
    expect_rematch_closed(&mut rb).await;
    let _ = h.send(accept_rematch("b".into())).await;
    expect_stopped(&h).await;
    expect_no_more(&mut rb).await;
}

#[tokio::test(start_paused = true)]
async fn a_receiver_dropped_after_the_accept_is_away_in_the_fresh_match() {
    let (h, mut rw, mut rb) = finished_pairing().await;
    white_offers(&h, &mut rw, &mut rb).await;
    send_cmd(&h, accept_rematch, "b").await;
    expect_stopped(&h).await;
    let bob = any_start(&mut rb).await;
    drop(rw);
    // Alice (now black) is away once a send fails, then forfeits.
    propose(&bob.handle, "b", "e2e4").await;
    next_state(&mut rb).await;
    let state = next_state(&mut rb).await;
    assert_eq!(state.opponent_away_ms, Some(60_000));
    advance(AWAY_BUDGET).await;
    assert_eq!(expect_ended(&mut rb).await, left(Color::White));
}

#[tokio::test(start_paused = true)]
async fn a_duplicate_accept_starts_one_rematch() {
    let (h, mut rw, mut rb) = finished_pairing().await;
    white_offers(&h, &mut rw, &mut rb).await;
    h.send(accept_rematch("b".into())).await.unwrap();
    let _ = h.send(accept_rematch("b".into())).await;
    // Held, as sessions hold them: with no handle left a match stops.
    let _starts = (any_start(&mut rw).await, any_start(&mut rb).await);
    assert_quiet(&mut rw, Duration::from_millis(100)).await;
    assert_quiet(&mut rb, Duration::ZERO).await;
}

// R10
#[tokio::test(start_paused = true)]
async fn rematches_repeat_and_swap_sides_back() {
    let (h, mut rw, mut rb) = finished_pairing().await;
    let (alice, bob) = accepted_rematch(&h, &mut rw, &mut rb).await;
    let second = alice.handle;
    send_cmd(&second, resign, "w").await;
    for rx in [&mut rw, &mut rb] {
        expect_ended(rx).await;
        expect_available(rx).await;
    }
    // Alice is black now, so bob (white) offers this time.
    send_cmd(&second, offer_rematch, "b").await;
    assert_eq!(expect_offered(&mut rw).await, Color::White);
    assert_eq!(expect_offered(&mut rb).await, Color::White);
    send_cmd(&second, accept_rematch, "w").await;
    let (alice2, bob2) = (any_start(&mut rw).await, any_start(&mut rb).await);
    assert_eq!((alice2.side, bob2.side), (Color::White, Color::Black));
    assert_ne!(alice2.match_id, alice.match_id);
    assert_ne!(alice2.match_id, "m1");
    assert_ne!(alice2.token, alice.token);
    assert_ne!(bob2.token, bob.token);
    assert_eq!(alice2.time_control, TimeControl::DEFAULT);
    expect_stopped(&second).await;
}

// R11
#[tokio::test]
async fn into_rematch_swaps_seats_and_keeps_identities_and_recording() {
    let db = sqlx::PgPool::connect_lazy("postgres://nobody@localhost/none").unwrap();
    let before = chrono::Utc::now();
    let m = neo_vs_bob().timed(blitz()).recording_to(Some(db));
    let next = m.into_rematch();
    assert_ne!(next.match_id, "m1");
    assert!(next.db.is_some());
    assert_eq!(next.names, ["bob".to_string(), "neo".to_string()]);
    assert_eq!(
        next.accounts.get(&Color::Black).map(|a| a.id),
        Some(uuid::Uuid::from_u128(1))
    );
    assert!(!next.accounts.contains_key(&Color::White));
    assert_eq!(next.clients[&Color::White].session_id, "b");
    assert_eq!(next.clients[&Color::Black].session_id, "w");
    for client in next.clients.values() {
        assert!(!client.rejoin_token.starts_with("token-"));
    }
    let result = GameResult {
        winner: Some(Color::Black),
        reason: ResultReason::Resignation,
    };
    let done = next.finished(result, chrono::Utc::now());
    assert!(done.started_at >= before);
    assert!(done.duels.is_empty());
    assert_eq!(done.time_control, blitz());
    assert_eq!(done.sides[1].account, Some(uuid::Uuid::from_u128(1)));
}

#[test]
fn the_captured_square_is_the_target_or_beside_it_en_passant() {
    // Plan duel-board-animations D7: the duel intro tips over the piece being taken.
    let sq = |file, rank| Square { file, rank };
    let mut b = Board::empty();
    b.set(sq(4, 4), Some(pawn(Color::White)));
    b.set(sq(3, 4), Some(pawn(Color::Black)));
    let en_passant = ChessMove {
        from: sq(4, 4),
        to: sq(3, 5),
        promotion: None,
    };
    assert_eq!(super::captured_square(&b, en_passant), sq(3, 4));
    b.set(sq(3, 5), Some(pawn(Color::Black)));
    assert_eq!(super::captured_square(&b, en_passant), sq(3, 5));
}

// ---- bot seats (plan bot T7, D1) -------------------------------------------

// T7: the opponent of a bot seat is told its level, in the match and in its
// rematch; the bot seat itself and human pairings are told nothing.
#[tokio::test(start_paused = true)]
async fn match_started_names_a_bot_opponents_difficulty_through_a_rematch() {
    use shared::protocol::Difficulty;
    let (white, mut rw) = seat("w", "alice");
    let (mut black, mut rb) = seat("b", "Bot");
    black.bot = Some(Difficulty::Hard);
    let h = Match::new("m1".into(), white, black).spawn();
    let (w, b) = (any_start(&mut rw).await, any_start(&mut rb).await);
    assert_eq!(w.opponent_bot, Some(Difficulty::Hard));
    assert_eq!(b.opponent_bot, None);
    send_cmd(&h, resign, "b").await;
    for rx in [&mut rw, &mut rb] {
        expect_ended(rx).await;
        expect_available(rx).await;
    }
    let (w2, b2) = accepted_rematch(&h, &mut rw, &mut rb).await;
    // Sides swapped: alice is black now, still facing the bot.
    assert_eq!(w2.side, Color::Black);
    assert_eq!(w2.opponent_bot, Some(Difficulty::Hard));
    assert_eq!(b2.opponent_bot, None);
}

#[tokio::test(start_paused = true)]
async fn a_human_pairing_names_no_bot() {
    let (h, mut rw, mut rb) = start();
    assert_eq!(any_start(&mut rw).await.opponent_bot, None);
    assert_eq!(any_start(&mut rb).await.opponent_bot, None);
    drop(h);
}

// ---- metrics (plan observability G1, G4, G5) -------------------------------

mod metered {
    use super::*;
    use crate::metrics::{Metrics, Opponent::Human};

    fn metered_start(m: &Metrics) -> (MatchHandle, Rx, Rx) {
        let (white, rw) = seat("w", "alice");
        let (black, rb) = seat("b", "bob");
        (
            Match::new("m1".into(), white, black)
                .metered(m.clone())
                .spawn(),
            rw,
            rb,
        )
    }

    async fn settle() {
        for _ in 0..5 {
            tokio::task::yield_now().await;
        }
    }

    // G1, G5
    #[tokio::test(start_paused = true)]
    async fn a_match_is_live_until_its_result_and_a_rematch_counts_again() {
        let m = Metrics::default();
        let (h, mut rw, mut rb) = metered_start(&m);
        any_start(&mut rw).await;
        any_start(&mut rb).await;
        assert_eq!((m.matches_live(Human), m.matches_finished(Human)), (1, 0));
        send_cmd(&h, resign, "w").await;
        for rx in [&mut rw, &mut rb] {
            expect_ended(rx).await;
            expect_available(rx).await;
        }
        // The rematch window is open; the match is no longer live.
        assert_eq!((m.matches_live(Human), m.matches_finished(Human)), (0, 1));
        let (again, _) = accepted_rematch(&h, &mut rw, &mut rb).await;
        assert_eq!(m.matches_live(Human), 1);
        send_cmd(&again.handle, resign, "b").await;
        for rx in [&mut rw, &mut rb] {
            expect_ended(rx).await;
        }
        settle().await;
        assert_eq!((m.matches_live(Human), m.matches_finished(Human)), (0, 2));
    }

    // G4
    #[tokio::test(start_paused = true)]
    async fn a_match_with_no_result_is_not_finished() {
        let m = Metrics::default();
        let (h, mut rw, mut rb) = metered_start(&m);
        any_start(&mut rw).await;
        any_start(&mut rb).await;
        h.send(leave("w")).await.unwrap();
        h.send(leave("b")).await.unwrap();
        settle().await;
        advance(AWAY_BUDGET).await;
        expect_stopped(&h).await;
        assert_eq!((m.matches_live(Human), m.matches_finished(Human)), (0, 0));
    }

    async fn metered_duel(m: &Metrics) -> (MatchHandle, Rx, Rx) {
        let (h, mut rw, mut rb) = metered_start(m);
        started(&mut rw, Color::White, "bob").await;
        started(&mut rb, Color::Black, "alice").await;
        to_duel(&h, &mut rw, &mut rb).await;
        (h, rw, rb)
    }

    // G3: a duel is live until decided, and counted by its reason.
    #[tokio::test(start_paused = true)]
    async fn duels_are_live_until_decided_and_counted_by_reason() {
        use crate::metrics::Reason;
        let m = Metrics::default();
        let (h, mut rw, _rb) = metered_duel(&m).await;
        assert_eq!(m.duels_live(), 1);
        win_duel(&h, "w", 1).await;
        expect_duel_ended(&mut rw).await;
        assert_eq!(
            (m.duels_live(), m.duels_decided(Reason::Eliminated)),
            (0, 1)
        );

        let t = Metrics::default();
        let (_h, mut rw, _rb) = metered_duel(&t).await;
        expect_duel_ended(&mut rw).await;
        assert_eq!((t.duels_live(), t.duels_decided(Reason::Timeout)), (0, 1));
    }

    // G3: a match that ends mid-duel releases the duel before its rematch window.
    #[tokio::test(start_paused = true)]
    async fn a_match_ended_mid_duel_has_no_live_duel() {
        let m = Metrics::default();
        let (h, mut rw, mut rb) = metered_duel(&m).await;
        send_cmd(&h, resign, "b").await;
        for rx in [&mut rw, &mut rb] {
            expect_ended(rx).await;
            expect_available(rx).await;
        }
        assert!(!h.is_closed(), "the rematch window is open");
        assert_eq!(m.duels_live(), 0);
    }

    // G8: a result that cannot be written counts as a record failure and a
    // PostgreSQL error.
    #[tokio::test]
    async fn pg_a_failed_record_is_counted() {
        use crate::{services::auth::AccountIdentity, storage::test_db::TestDb};
        let Some(db) = TestDb::fresh().await else {
            return;
        };
        let neo = db.account("neo").await;
        let pool = db.pool.clone();
        let m = Metrics::default();
        let (mut white, mut rw) = seat("w", "neo");
        white.account = Some(AccountIdentity {
            id: neo,
            username: "neo".into(),
        });
        let (black, mut rb) = seat("b", "bob");
        let h = Match::new("m1".into(), white, black)
            .recording_to(Some(pool.clone()))
            .metered(m.clone())
            .spawn();
        any_start(&mut rw).await;
        any_start(&mut rb).await;
        pool.close().await;
        send_cmd(&h, resign, "w").await;
        expect_ended(&mut rb).await;
        let counted = async {
            while m.record_failures() == 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        timeout(Duration::from_secs(5), counted)
            .await
            .expect("a record failure");
        assert_eq!((m.record_failures(), m.postgres_errors()), (1, 1));
        db.close().await;
    }
}

// ---- Duel time limit setting (plan e2e-smoke) ----

/// As `start_both`, with every duel limited to `limit`.
async fn start_both_limited(limit: Duration) -> (MatchHandle, Rx, Rx) {
    let (white, mut rw) = seat("w", "alice");
    let (black, mut rb) = seat("b", "bob");
    let h = Match::new("m1".into(), white, black)
        .duel_limit(limit)
        .spawn();
    started(&mut rw, Color::White, "bob").await;
    started(&mut rb, Color::Black, "alice").await;
    (h, rw, rb)
}

/// The next `DuelEnded` on `rx` and how long it took from now.
async fn duel_ended_after(rx: &mut Rx) -> (ServerMessage, Duration) {
    let from = Instant::now();
    let msg = next_message_within(rx, Duration::from_secs(70)).await;
    (msg, Instant::now() - from)
}

fn timed_out(msg: &ServerMessage) -> bool {
    matches!(
        msg,
        ServerMessage::DuelEnded {
            winner: DuelRole::Defender,
            reason: DuelEndReason::Timeout,
            ..
        }
    )
}

// S4
#[tokio::test(start_paused = true)]
async fn a_match_with_a_duel_limit_times_its_duels_out_at_that_limit() {
    let (h, mut rw, mut rb) = start_both_limited(Duration::from_secs(3)).await;
    to_duel(&h, &mut rw, &mut rb).await;
    let (msg, after) = duel_ended_after(&mut rb).await;
    assert!(timed_out(&msg), "{msg:?}");
    assert_eq!(after, Duration::from_secs(3));
    // Without the setting, the game's 60 s.
    let (h, mut rw, mut rb) = start_both().await;
    to_duel(&h, &mut rw, &mut rb).await;
    let (msg, after) = duel_ended_after(&mut rb).await;
    assert!(timed_out(&msg), "{msg:?}");
    assert_eq!(after, duel::DUEL_TIME_LIMIT);
}

// S5
#[tokio::test(start_paused = true)]
async fn a_rematch_keeps_the_duel_limit() {
    let (h, mut rw, mut rb) = start_both_limited(Duration::from_secs(3)).await;
    send_cmd(&h, resign, "w").await;
    for rx in [&mut rw, &mut rb] {
        expect_ended(rx).await;
        expect_available(rx).await;
    }
    let (_alice, bob) = accepted_rematch(&h, &mut rw, &mut rb).await;
    // Bob ("b") is White now.
    let h2 = bob.handle;
    for (who, uci) in [("b", "e2e4"), ("w", "d7d5")] {
        propose(&h2, who, uci).await;
        next_state(&mut rw).await;
        next_state(&mut rb).await;
    }
    propose(&h2, "b", "e4d5").await;
    next_state(&mut rw).await;
    next_state(&mut rb).await;
    past_countdown(&mut rw, &mut rb).await;
    let (msg, after) = duel_ended_after(&mut rw).await;
    assert!(timed_out(&msg), "{msg:?}");
    assert_eq!(after, Duration::from_secs(3));
}

// ---- server restart (plan server-restart) ---------------------------------

const GRACE: Duration = Duration::from_secs(300);

/// `start_both` under `shutdown`, counted in `metrics`.
async fn start_restartable(
    shutdown: &crate::shutdown::Shutdown,
    metrics: &Metrics,
) -> (MatchHandle, Rx, Rx) {
    let (white, mut rw) = seat("w", "alice");
    let (black, mut rb) = seat("b", "bob");
    let h = Match::new("m1".into(), white, black)
        .shutdown(shutdown.clone())
        .metered(metrics.clone())
        .spawn();
    started(&mut rw, Color::White, "bob").await;
    started(&mut rb, Color::Black, "alice").await;
    (h, rw, rb)
}

/// The next message that is not a state or snapshot.
async fn next_notice(rx: &mut Rx) -> ServerMessage {
    loop {
        match next_msg(rx).await {
            ServerMessage::MatchState { .. } | ServerMessage::Snapshot { .. } => continue,
            msg => return msg,
        }
    }
}

/// `drained()` has not resolved (it is given 1 s of paused time).
async fn not_drained(shutdown: &crate::shutdown::Shutdown) -> bool {
    timeout(Duration::from_secs(1), shutdown.drained())
        .await
        .is_err()
}

// M1, M4b, M5
#[tokio::test(start_paused = true)]
async fn a_match_ending_inside_the_grace_ends_as_usual_without_a_rematch() {
    let shutdown = crate::shutdown::Shutdown::default();
    let (h, mut rw, mut rb) = start_restartable(&shutdown, &Metrics::default()).await;
    shutdown.begin(GRACE);
    assert!(not_drained(&shutdown).await, "the match holds the restart");
    // Play goes on.
    propose(&h, "w", "e2e4").await;
    assert_eq!(next_state(&mut rw).await.side_to_move, Color::Black);
    assert_eq!(next_state(&mut rb).await.side_to_move, Color::Black);
    send_cmd(&h, resign, "w").await;
    assert_eq!(
        expect_ended(&mut rw).await.reason,
        ResultReason::Resignation
    );
    assert_eq!(
        expect_ended(&mut rb).await.reason,
        ResultReason::Resignation
    );
    expect_no_more(&mut rw).await;
    expect_no_more(&mut rb).await;
    timeout(Duration::from_secs(1), shutdown.drained())
        .await
        .expect("drained once the match ended");
}

// M2
#[tokio::test(start_paused = true)]
async fn a_match_still_running_at_the_grace_end_has_no_result() {
    let shutdown = crate::shutdown::Shutdown::default();
    let metrics = Metrics::default();
    let (h, mut rw, mut rb) = start_restartable(&shutdown, &metrics).await;
    shutdown.begin(Duration::from_secs(10));
    assert_quiet(&mut rw, Duration::from_secs(9)).await;
    advance(Duration::from_secs(1)).await;
    assert!(matches!(
        next_notice(&mut rw).await,
        ServerMessage::MatchAborted
    ));
    assert!(matches!(
        next_notice(&mut rb).await,
        ServerMessage::MatchAborted
    ));
    expect_stopped(&h).await;
    expect_no_more(&mut rw).await;
    assert_eq!(metrics.matches_aborted(), 1);
    timeout(Duration::from_secs(1), shutdown.drained())
        .await
        .expect("drained once aborted");
}

// M3
#[tokio::test(start_paused = true)]
async fn a_bot_match_ends_when_the_restart_begins() {
    let shutdown = crate::shutdown::Shutdown::default();
    let metrics = Metrics::default();
    let (white, mut rw) = seat("w", "alice");
    let (mut black, _rb) = seat("b", "bot");
    black.bot = Some(shared::protocol::Difficulty::Easy);
    let h = Match::new("m1".into(), white, black)
        .shutdown(shutdown.clone())
        .metered(metrics.clone())
        .spawn();
    started(&mut rw, Color::White, "bot").await;
    shutdown.begin(GRACE);
    assert!(matches!(
        next_notice(&mut rw).await,
        ServerMessage::MatchAborted
    ));
    expect_stopped(&h).await;
    assert_eq!(metrics.matches_aborted(), 0);
}

// M4
#[tokio::test(start_paused = true)]
async fn the_rematch_window_closes_when_the_restart_begins() {
    let shutdown = crate::shutdown::Shutdown::default();
    let (h, mut rw, mut rb) = start_restartable(&shutdown, &Metrics::default()).await;
    send_cmd(&h, resign, "w").await;
    expect_ended(&mut rw).await;
    expect_ended(&mut rb).await;
    expect_available(&mut rw).await;
    expect_available(&mut rb).await;
    shutdown.begin(GRACE);
    expect_rematch_closed(&mut rw).await;
    expect_rematch_closed(&mut rb).await;
    expect_stopped(&h).await;
}

// M6
#[tokio::test(start_paused = true)]
async fn an_accepted_rematch_holds_the_restart_without_a_gap() {
    let shutdown = crate::shutdown::Shutdown::default();
    let (h, mut rw, mut rb) = start_restartable(&shutdown, &Metrics::default()).await;
    send_cmd(&h, resign, "w").await;
    expect_ended(&mut rw).await;
    expect_ended(&mut rb).await;
    expect_available(&mut rw).await;
    expect_available(&mut rb).await;
    // Kept, as the sessions keep theirs.
    let (_white, _black) = accepted_rematch(&h, &mut rw, &mut rb).await;
    shutdown.begin(GRACE);
    assert!(
        not_drained(&shutdown).await,
        "the rematch holds the restart"
    );
}

// M7
#[tokio::test(start_paused = true)]
async fn a_match_holds_the_restart_from_its_spawn() {
    let shutdown = crate::shutdown::Shutdown::default();
    let (white, _rw) = seat("w", "alice");
    let (black, _rb) = seat("b", "bob");
    let _h = Match::new("m1".into(), white, black)
        .shutdown(shutdown.clone())
        .spawn();
    shutdown.begin(GRACE);
    assert!(not_drained(&shutdown).await);
}

/// A match between account "neo" (white) and guest bob, recorded to `db`,
/// under `shutdown`; its handle and both seats, past their start.
async fn recorded_restartable(
    db: &crate::storage::test_db::TestDb,
    shutdown: &crate::shutdown::Shutdown,
) -> (MatchHandle, Rx, Rx, uuid::Uuid) {
    use crate::services::auth::AccountIdentity;
    let neo = db.account("neo").await;
    let (mut white, mut rw) = seat("w", "neo");
    white.account = Some(AccountIdentity {
        id: neo,
        username: "neo".into(),
    });
    let (black, mut rb) = seat("b", "bob");
    let h = Match::new("m1".into(), white, black)
        .recording_to(Some(db.pool.clone()))
        .shutdown(shutdown.clone())
        .spawn();
    any_start(&mut rw).await;
    any_start(&mut rb).await;
    (h, rw, rb, neo)
}

async fn match_rows(pool: &sqlx::PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM matches")
        .fetch_one(pool)
        .await
        .unwrap()
}

// R1: an aborted match writes nothing and changes no rating.
#[tokio::test]
async fn pg_an_aborted_match_is_not_recorded() {
    let Some(db) = crate::storage::test_db::TestDb::fresh().await else {
        return;
    };
    let shutdown = crate::shutdown::Shutdown::default();
    let (_h, mut rw, _rb, neo) = recorded_restartable(&db, &shutdown).await;
    shutdown.begin(Duration::from_millis(50));
    assert!(matches!(
        next_notice(&mut rw).await,
        ServerMessage::MatchAborted
    ));
    timeout(Duration::from_secs(5), shutdown.drained())
        .await
        .expect("drained");
    assert_eq!(match_rows(&db.pool).await, 0);
    let played: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM progress WHERE account_id = $1 AND matches_played > 0",
    )
    .bind(neo)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(played, 0);
    db.close().await;
}

// R2: a match resigned during the grace is written before the restart drains.
#[tokio::test]
async fn pg_a_match_finished_in_the_grace_is_written_before_the_exit() {
    let Some(db) = crate::storage::test_db::TestDb::fresh().await else {
        return;
    };
    let shutdown = crate::shutdown::Shutdown::default();
    let (h, mut rw, _rb, _) = recorded_restartable(&db, &shutdown).await;
    shutdown.begin(GRACE);
    send_cmd(&h, resign, "w").await;
    expect_ended(&mut rw).await;
    timeout(Duration::from_secs(5), shutdown.drained())
        .await
        .expect("drained");
    assert_eq!(match_rows(&db.pool).await, 1);
    db.close().await;
}
