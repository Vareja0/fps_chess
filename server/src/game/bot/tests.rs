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

// ---- the task driven directly (review: rejections, stale and repeated
// states, seq across duels) -----------------------------------------------

mod direct {
    use super::*;
    use crate::rules::ChessGame;
    use shared::{
        arena::Arena,
        chess::{Board, Piece},
        protocol::{Clocks, PhaseView, RejectReason, WeaponView},
        weapons::WeaponKind,
    };

    /// A bot playing White, its commands arriving on the returned receiver.
    async fn bot_on_a_fake_match() -> (mpsc::Sender<SessionEvent>, mpsc::Receiver<MatchCommand>) {
        let (seat, _task) = spawn(Difficulty::Normal, 11);
        let (cmd_tx, cmd_rx) = mpsc::channel(256);
        let events = seat.tx.clone();
        events
            .send(SessionEvent::Assigned(
                MatchHandle { tx: cmd_tx },
                Color::White,
            ))
            .await
            .unwrap();
        (events, cmd_rx)
    }

    fn chess_state(game: &ChessGame) -> ServerMessage {
        ServerMessage::MatchState {
            phase: PhaseView::Chess,
            board: game.board(),
            side_to_move: game.side_to_move(),
            clocks: Clocks {
                white_ms: 600_000,
                black_ms: 600_000,
                running: Some(game.side_to_move()),
            },
            legal_moves: if game.side_to_move() == Color::White {
                game.legal_moves()
            } else {
                Vec::new()
            },
            draw_offer: None,
            check: None,
            last_move: game.last_move(),
            opponent_away_ms: None,
            moves: vec![],
        }
    }

    async fn tell(events: &mpsc::Sender<SessionEvent>, msg: ServerMessage) {
        events.send(SessionEvent::ToClient(msg)).await.unwrap();
    }

    /// The next command within `secs` (paused time), if any.
    async fn command_within(
        rx: &mut mpsc::Receiver<MatchCommand>,
        secs: u64,
    ) -> Option<MatchCommand> {
        timeout(Duration::from_secs(secs), rx.recv())
            .await
            .ok()
            .flatten()
    }

    fn proposed(cmd: Option<MatchCommand>) -> Option<ChessMove> {
        match cmd {
            Some(MatchCommand::ProposeMove { mv, .. }) => Some(mv),
            _ => None,
        }
    }

    // A rejected move is searched again after its pace, never at once; the
    // third rejection in a row plays the first legal move; then it waits
    // for a new state.
    #[tokio::test(start_paused = true)]
    async fn rejections_search_again_then_fall_back_then_stop() {
        let (events, mut rx) = bot_on_a_fake_match().await;
        let game = ChessGame::new();
        tell(&events, chess_state(&game)).await;
        let legal = game.legal_moves();
        assert!(legal.contains(&proposed(command_within(&mut rx, 5).await).unwrap()));
        let reject = || ServerMessage::MoveRejected {
            reason: RejectReason::Illegal,
        };
        tell(&events, reject()).await;
        // Not a hot loop: nothing within the shortest pace.
        assert!(command_within(&mut rx, 0).await.is_none());
        tokio::time::sleep(Duration::from_millis(350)).await;
        assert!(
            rx.try_recv().is_err(),
            "answered a rejection before its pace"
        );
        assert!(legal.contains(&proposed(command_within(&mut rx, 5).await).unwrap()));
        tell(&events, reject()).await;
        assert!(proposed(command_within(&mut rx, 5).await).is_some());
        tell(&events, reject()).await;
        assert_eq!(proposed(command_within(&mut rx, 5).await), Some(legal[0]));
        tell(&events, reject()).await;
        assert!(
            command_within(&mut rx, 10).await.is_none(),
            "kept proposing"
        );
        // A new position starts over.
        let mut next = game.clone();
        next.play(&legal[0], None).unwrap();
        let reply = next.legal_moves()[0];
        next.play(&reply, None).unwrap();
        tell(&events, chess_state(&next)).await;
        assert!(proposed(command_within(&mut rx, 5).await).is_some());
    }

    // A state resent for the same position (a draw offer, a rejoin) starts
    // no second search: one move only.
    #[tokio::test(start_paused = true)]
    async fn a_resent_state_is_answered_once() {
        let (events, mut rx) = bot_on_a_fake_match().await;
        let game = ChessGame::new();
        tell(&events, chess_state(&game)).await;
        tell(&events, chess_state(&game)).await;
        assert!(proposed(command_within(&mut rx, 5).await).is_some());
        tell(&events, chess_state(&game)).await;
        assert!(command_within(&mut rx, 10).await.is_none());
    }

    // A search overtaken by a new position (not the bot's turn any more:
    // the match moved on) is dropped.
    #[tokio::test(start_paused = true)]
    async fn a_stale_search_is_dropped() {
        let (events, mut rx) = bot_on_a_fake_match().await;
        let game = ChessGame::new();
        tell(&events, chess_state(&game)).await;
        let mut moved = game.clone();
        moved.play(&game.legal_moves()[0], None).unwrap();
        tell(&events, chess_state(&moved)).await; // Black to move now
        assert!(command_within(&mut rx, 10).await.is_none());
    }

    // A new position while the bot is still to move (the first search
    // overtaken): exactly one move, legal in the new position.
    #[tokio::test(start_paused = true)]
    async fn an_overtaken_search_answers_only_the_new_position() {
        let (events, mut rx) = bot_on_a_fake_match().await;
        let first = ChessGame::new();
        tell(&events, chess_state(&first)).await;
        let mut second = first.clone();
        for uci in ["e2e4", "e7e5"] {
            let m = second.legal_moves().into_iter().find(|m| {
                let b = uci.as_bytes();
                m.from == Square::new(b[0] - b'a', b[1] - b'1').unwrap()
                    && m.to == Square::new(b[2] - b'a', b[3] - b'1').unwrap()
            });
            second.play(&m.unwrap(), None).unwrap();
        }
        tell(&events, chess_state(&second)).await;
        let mv = proposed(command_within(&mut rx, 5).await).expect("a move");
        assert!(second.legal_moves().contains(&mv));
        assert!(
            command_within(&mut rx, 10).await.is_none(),
            "answered twice"
        );
    }

    fn duel_state(entity_id: u64) -> ServerMessage {
        let view = |k: WeaponKind| WeaponView::of(k);
        ServerMessage::MatchState {
            phase: PhaseView::Duel {
                attacker: Piece {
                    color: Color::White,
                    kind: PieceKind::Rook,
                },
                defender: Piece {
                    color: Color::Black,
                    kind: PieceKind::Pawn,
                },
                arena: Arena {
                    name: "open".into(),
                    spawns: [[0.0, 0.0, -10.0], [0.0, 0.0, 10.0]],
                    boxes: vec![],
                    ramps: vec![],
                },
                entity_id,
                spawn_pos: [0.0, 0.0, -10.0],
                spawn_yaw: std::f32::consts::PI,
                time_left_ms: 60_000,
                countdown_ms: 0,
                waiting_for: None,
                grace_ms: None,
                weapon: view(WeaponKind::AssaultRifle),
                enemy_weapon: view(WeaponKind::Pistol),
                capture_square: None,
            },
            board: Board::standard(),
            side_to_move: Color::White,
            clocks: Clocks {
                white_ms: 1,
                black_ms: 1,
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

    fn snapshot(tick: u64) -> ServerMessage {
        ServerMessage::Snapshot {
            tick,
            ack_input_seq: 0,
            entities: Vec::new(),
            shots: Vec::new(),
        }
    }

    // B10: input seqs keep counting up across two duels.
    #[tokio::test(start_paused = true)]
    async fn input_seqs_increase_across_duels() {
        let (events, mut rx) = bot_on_a_fake_match().await;
        let mut seqs = Vec::new();
        for duel in 0..2 {
            if duel == 1 {
                // A rematch: a new match on the same channel.
                let (cmd_tx, rest) = mpsc::channel(256);
                while let Some(cmd) = command_within(&mut rx, 1).await {
                    if let MatchCommand::Input { frame, .. } = cmd {
                        seqs.push(frame.seq);
                    }
                }
                rx = rest;
                events
                    .send(SessionEvent::Assigned(
                        MatchHandle { tx: cmd_tx },
                        Color::White,
                    ))
                    .await
                    .unwrap();
            }
            tell(&events, duel_state(1)).await;
            for t in 0..5 {
                tell(&events, snapshot(duel * 10 + t)).await;
            }
            tell(
                &events,
                ServerMessage::DuelEnded {
                    winner: shared::protocol::DuelRole::Attacker,
                    reason: shared::protocol::DuelEndReason::Eliminated,
                    attacker_health: 100,
                    defender_health: 0,
                },
            )
            .await;
        }
        while let Some(cmd) = command_within(&mut rx, 1).await {
            if let MatchCommand::Input { frame, .. } = cmd {
                seqs.push(frame.seq);
            }
        }
        assert_eq!(seqs.len(), 10);
        assert!(
            seqs.windows(2).all(|w| w[1] > w[0]),
            "{seqs:?} (across a rematch too)"
        );
    }
}
