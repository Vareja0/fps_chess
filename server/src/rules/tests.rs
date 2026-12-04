use super::*;
use shared::chess::{Board, ResultReason, Square};

/// "e2" → Square.
fn sq(name: &str) -> Square {
    let b = name.as_bytes();
    Square::new(b[0] - b'a', b[1] - b'1').expect("square")
}

/// "e2e4" / "e7e8q" → ChessMove.
fn mv(uci: &str) -> ChessMove {
    let promotion = uci.chars().nth(4).map(|c| match c {
        'q' => PieceKind::Queen,
        'r' => PieceKind::Rook,
        'b' => PieceKind::Bishop,
        'n' => PieceKind::Knight,
        _ => panic!("bad promotion {c}"),
    });
    ChessMove {
        from: sq(&uci[0..2]),
        to: sq(&uci[2..4]),
        promotion,
    }
}

fn piece(color: Color, kind: PieceKind) -> Option<Piece> {
    Some(Piece { color, kind })
}

#[test]
fn a_new_game_starts_with_white_to_move_and_twenty_moves() {
    let game = ChessGame::new();
    assert_eq!(game.side_to_move(), Color::White);
    assert_eq!(game.legal_moves().len(), 20);
    assert_eq!(game.result(), None);
}

#[test]
fn an_illegal_move_is_rejected_and_changes_nothing() {
    let mut game = ChessGame::new();
    assert_eq!(game.check_move(&mv("e2e5")), Err(MoveError::Illegal));
    assert_eq!(game.play(&mv("e2e5"), None), Err(MoveError::Illegal));
    assert_eq!(game.side_to_move(), Color::White);
    assert_eq!(game.board(), Board::standard());
}

#[test]
fn a_quiet_move_is_applied_and_passes_the_turn() {
    let mut game = ChessGame::new();
    assert_eq!(game.check_move(&mv("e2e4")), Ok(MoveKind::Quiet));
    assert_eq!(game.play(&mv("e2e4"), None), Ok(()));
    assert_eq!(game.side_to_move(), Color::Black);
    let board = game.board();
    assert_eq!(board.get(sq("e4")), piece(Color::White, PieceKind::Pawn));
    assert_eq!(board.get(sq("e2")), None);
}

const CASTLING: &str = "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1";

#[test]
fn castling_is_a_two_square_king_move() {
    let mut game = ChessGame::from_fen(CASTLING);
    let legal = game.legal_moves();
    assert!(legal.contains(&mv("e1g1")));
    assert!(legal.contains(&mv("e1c1")));
    assert_eq!(game.check_move(&mv("e1g1")), Ok(MoveKind::Quiet));
    assert_eq!(game.check_move(&mv("e1h1")), Err(MoveError::Illegal));
    assert_eq!(game.check_move(&mv("e1a1")), Err(MoveError::Illegal));

    game.play(&mv("e1g1"), None).unwrap();
    let board = game.board();
    assert_eq!(board.get(sq("g1")), piece(Color::White, PieceKind::King));
    assert_eq!(board.get(sq("f1")), piece(Color::White, PieceKind::Rook));
    assert_eq!(board.get(sq("h1")), None);
}

#[test]
fn a_one_square_king_step_toward_the_rook_is_not_castling() {
    let mut game = ChessGame::from_fen(CASTLING);
    assert_eq!(game.check_move(&mv("e1f1")), Ok(MoveKind::Quiet));
    game.play(&mv("e1f1"), None).unwrap();
    let board = game.board();
    assert_eq!(board.get(sq("f1")), piece(Color::White, PieceKind::King));
    assert_eq!(board.get(sq("h1")), piece(Color::White, PieceKind::Rook));
}

const PROMOTION: &str = "8/4P3/8/8/8/8/k7/4K3 w - - 0 1";

#[test]
fn a_pawn_reaching_the_last_rank_must_choose_its_promotion() {
    let game = ChessGame::from_fen(PROMOTION);
    assert_eq!(game.check_move(&mv("e7e8")), Err(MoveError::Illegal));

    let mut queen = ChessGame::from_fen(PROMOTION);
    assert_eq!(queen.check_move(&mv("e7e8q")), Ok(MoveKind::Quiet));
    queen.play(&mv("e7e8q"), None).unwrap();
    assert_eq!(
        queen.board().get(sq("e8")),
        piece(Color::White, PieceKind::Queen)
    );

    let mut knight = ChessGame::from_fen(PROMOTION);
    knight.play(&mv("e7e8n"), None).unwrap();
    assert_eq!(
        knight.board().get(sq("e8")),
        piece(Color::White, PieceKind::Knight)
    );
}

#[test]
fn a_promotion_piece_on_an_ordinary_move_is_illegal() {
    let game = ChessGame::new();
    assert_eq!(game.check_move(&mv("e2e4q")), Err(MoveError::Illegal));
}

const PAWN_TAKES_PAWN: &str = "rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq d6 0 2";

fn capture(attacker: (Color, PieceKind), defender: (Color, PieceKind)) -> MoveKind {
    MoveKind::Capture {
        attacker: Piece {
            color: attacker.0,
            kind: attacker.1,
        },
        defender: Piece {
            color: defender.0,
            kind: defender.1,
        },
    }
}

const WHITE_PAWN: (Color, PieceKind) = (Color::White, PieceKind::Pawn);
const BLACK_PAWN: (Color, PieceKind) = (Color::Black, PieceKind::Pawn);

#[test]
fn a_capture_is_detected_without_being_played() {
    let game = ChessGame::from_fen(PAWN_TAKES_PAWN);
    let before = game.board();
    assert_eq!(
        game.check_move(&mv("e4d5")),
        Ok(capture(WHITE_PAWN, BLACK_PAWN))
    );
    assert_eq!(game.board(), before);
    assert_eq!(game.side_to_move(), Color::White);
}

#[test]
fn when_the_attacker_wins_the_capture_happens() {
    let mut game = ChessGame::from_fen(PAWN_TAKES_PAWN);
    game.play(&mv("e4d5"), Some(DuelWinner::Attacker)).unwrap();
    let board = game.board();
    assert_eq!(board.get(sq("d5")), piece(Color::White, PieceKind::Pawn));
    assert_eq!(board.get(sq("e4")), None);
    assert_eq!(board.pieces().count(), 31);
    assert_eq!(game.side_to_move(), Color::Black);
}

#[test]
fn when_the_defender_wins_the_attacker_is_removed() {
    let mut game = ChessGame::from_fen(PAWN_TAKES_PAWN);
    game.play(&mv("e4d5"), Some(DuelWinner::Defender)).unwrap();
    let board = game.board();
    assert_eq!(board.get(sq("e4")), None);
    assert_eq!(board.get(sq("d5")), piece(Color::Black, PieceKind::Pawn));
    assert_eq!(game.side_to_move(), Color::Black);
}

const EN_PASSANT: &str = "rnbqkbnr/ppp1p1pp/8/3pPp2/8/8/PPPP1PPP/RNBQKBNR w KQkq f6 0 3";

#[test]
fn en_passant_is_a_capture_of_the_passing_pawn() {
    let game = ChessGame::from_fen(EN_PASSANT);
    assert_eq!(
        game.check_move(&mv("e5f6")),
        Ok(capture(WHITE_PAWN, BLACK_PAWN))
    );

    let mut won = ChessGame::from_fen(EN_PASSANT);
    won.play(&mv("e5f6"), Some(DuelWinner::Attacker)).unwrap();
    assert_eq!(
        won.board().get(sq("f6")),
        piece(Color::White, PieceKind::Pawn)
    );
    assert_eq!(won.board().get(sq("f5")), None);

    let mut lost = ChessGame::from_fen(EN_PASSANT);
    lost.play(&mv("e5f6"), Some(DuelWinner::Defender)).unwrap();
    assert_eq!(lost.board().get(sq("e5")), None);
    assert_eq!(
        lost.board().get(sq("f5")),
        piece(Color::Black, PieceKind::Pawn)
    );
    assert_eq!(lost.board().get(sq("f6")), None);
}

#[test]
fn a_rook_lost_in_a_failed_capture_takes_its_castling_right_with_it() {
    let mut game = ChessGame::from_fen(CASTLING);
    game.play(&mv("h1h8"), Some(DuelWinner::Defender)).unwrap();
    assert_eq!(game.board().get(sq("h1")), None);
    game.play(&mv("e8d8"), None).unwrap();
    assert!(!game.legal_moves().contains(&mv("e1g1")));
    assert!(game.legal_moves().contains(&mv("e1c1")));
}

#[test]
fn a_black_rook_lost_on_a8_takes_the_queenside_right() {
    let mut game = ChessGame::from_fen("r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1");
    game.play(&mv("a8a1"), Some(DuelWinner::Defender)).unwrap();
    assert_eq!(game.board().get(sq("a8")), None);
    assert_eq!(
        game.board().get(sq("a1")),
        piece(Color::White, PieceKind::Rook)
    );
    assert_eq!(game.side_to_move(), Color::White);
    game.play(&mv("h1h2"), None).unwrap();
    assert!(!game.legal_moves().contains(&mv("e8c8")));
    assert!(game.legal_moves().contains(&mv("e8g8")));
}

#[test]
fn a_promoting_capture_that_fails_promotes_nothing() {
    let mut game = ChessGame::from_fen("3r4/4P3/8/8/8/8/k7/4K3 w - - 0 1");
    assert_eq!(
        game.check_move(&mv("e7d8q")),
        Ok(capture(WHITE_PAWN, (Color::Black, PieceKind::Rook)))
    );
    game.play(&mv("e7d8q"), Some(DuelWinner::Defender)).unwrap();
    assert_eq!(game.board().get(sq("e7")), None);
    assert_eq!(
        game.board().get(sq("d8")),
        piece(Color::Black, PieceKind::Rook)
    );
}

#[test]
fn duel_results_must_match_the_kind_of_move() {
    let mut game = ChessGame::from_fen(PAWN_TAKES_PAWN);
    let before = game.board();
    assert_eq!(
        game.play(&mv("e4d5"), None),
        Err(MoveError::DuelResultMissing)
    );
    assert_eq!(
        game.play(&mv("a2a3"), Some(DuelWinner::Attacker)),
        Err(MoveError::UnexpectedDuelResult)
    );
    assert_eq!(
        game.play(&mv("e4e6"), Some(DuelWinner::Attacker)),
        Err(MoveError::Illegal)
    );
    assert_eq!(game.board(), before);
    assert_eq!(game.side_to_move(), Color::White);
}

fn play_all(game: &mut ChessGame, moves: &[&str]) {
    for m in moves {
        game.play(&mv(m), None)
            .unwrap_or_else(|e| panic!("{m}: {e:?}"));
    }
}

fn win(winner: Color, reason: ResultReason) -> Option<GameResult> {
    Some(GameResult {
        winner: Some(winner),
        reason,
    })
}

fn draw(reason: ResultReason) -> Option<GameResult> {
    Some(GameResult {
        winner: None,
        reason,
    })
}

#[test]
fn checkmate_ends_the_game() {
    let mut game = ChessGame::new();
    play_all(&mut game, &["f2f3", "e7e5", "g2g4", "d8h4"]);
    assert_eq!(game.result(), win(Color::Black, ResultReason::Checkmate));
    assert!(game.legal_moves().is_empty());
    assert_eq!(game.play(&mv("a2a3"), None), Err(MoveError::GameOver));
    assert_eq!(game.check_move(&mv("a2a3")), Err(MoveError::GameOver));
}

#[test]
fn stalemate_is_a_draw() {
    let mut game = ChessGame::from_fen("7k/8/6K1/5Q2/8/8/8/8 w - - 0 1");
    game.play(&mv("f5f7"), None).unwrap();
    assert_eq!(game.result(), draw(ResultReason::Stalemate));
}

#[test]
fn results_are_evaluated_on_load() {
    let game = ChessGame::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1");
    assert_eq!(game.result(), draw(ResultReason::Stalemate));
}

#[test]
fn the_third_repetition_is_a_draw() {
    let mut game = ChessGame::new();
    let shuffle = ["g1f3", "g8f6", "f3g1", "f6g8"];
    play_all(&mut game, &shuffle);
    play_all(&mut game, &shuffle[..3]);
    assert_eq!(game.result(), None);
    play_all(&mut game, &shuffle[3..]);
    assert_eq!(game.result(), draw(ResultReason::ThreefoldRepetition));
}

#[test]
fn fifty_moves_without_capture_or_pawn_move_is_a_draw() {
    let mut game = ChessGame::from_fen("7k/8/8/8/8/8/8/R6K w - - 98 80");
    game.play(&mv("a1a2"), None).unwrap();
    assert_eq!(game.result(), None);
    game.play(&mv("h8g8"), None).unwrap();
    assert_eq!(game.result(), draw(ResultReason::FiftyMoveRule));
}

#[test]
fn mate_on_the_hundredth_half_move_is_still_mate() {
    let mut game = ChessGame::from_fen("7k/8/6K1/8/8/8/8/R7 w - - 99 80");
    game.play(&mv("a1a8"), None).unwrap();
    assert_eq!(game.result(), win(Color::White, ResultReason::Checkmate));
}

#[test]
fn only_two_kings_left_is_a_draw() {
    let mut game = ChessGame::from_fen("7k/8/8/8/8/8/6p1/7K w - - 0 1");
    game.play(&mv("h1g2"), Some(DuelWinner::Attacker)).unwrap();
    assert_eq!(game.result(), draw(ResultReason::BareKings));
}

#[test]
fn a_failed_capture_resets_the_fifty_move_count() {
    let mut game = ChessGame::from_fen("7k/8/8/8/8/R5p1/8/7K w - - 98 80");
    game.play(&mv("a3g3"), Some(DuelWinner::Defender)).unwrap();
    assert_eq!(game.board().get(sq("a3")), None);
    play_all(&mut game, &["h8g8", "h1g1"]);
    assert_eq!(game.result(), None);
}

#[test]
fn positions_differing_only_by_an_unusable_en_passant_square_repeat() {
    // After 1.e4 the e3 square is not capturable, so it does not make the
    // position different: knights out and back twice = threefold.
    let mut game = ChessGame::new();
    play_all(&mut game, &["e2e4", "g8f6", "g1f3", "f6g8", "f3g1"]);
    assert_eq!(game.result(), None); // position after 1.e4 seen twice
    play_all(&mut game, &["g8f6", "g1f3", "f6g8", "f3g1"]);
    assert_eq!(game.result(), draw(ResultReason::ThreefoldRepetition));
}

#[test]
fn a_halfmove_clock_of_one_hundred_loads() {
    let game = ChessGame::from_fen("7k/8/8/8/8/8/8/R6K w - - 100 80");
    assert_eq!(game.result(), draw(ResultReason::FiftyMoveRule));
}

#[test]
fn a_king_that_attacks_and_loses_its_duel_loses_the_game() {
    let mut game = ChessGame::from_fen("k7/8/8/8/8/8/6p1/7K w - - 0 1");
    game.play(&mv("h1g2"), Some(DuelWinner::Defender)).unwrap();
    assert_eq!(game.result(), win(Color::Black, ResultReason::KingLostDuel));
    assert_eq!(game.board().get(sq("h1")), None);
    assert!(game.legal_moves().is_empty());
    assert_eq!(game.play(&mv("a8b8"), None), Err(MoveError::GameOver));
}

const PINNED_ROOK: &str = "4r2k/8/8/8/8/8/4R3/4K3 w - - 0 1";

#[test]
fn an_exposed_king_can_only_be_captured_and_that_wins() {
    let mut game = ChessGame::from_fen(PINNED_ROOK);
    game.play(&mv("e2e8"), Some(DuelWinner::Defender)).unwrap();
    assert_eq!(game.result(), None);
    assert_eq!(game.side_to_move(), Color::Black);
    assert_eq!(game.legal_moves(), vec![mv("e8e1")]);
    assert_eq!(game.check_move(&mv("e8e1")), Ok(MoveKind::KingCapture));
    assert_eq!(game.check_move(&mv("h8h7")), Err(MoveError::Illegal));

    game.play(&mv("e8e1"), None).unwrap();
    assert_eq!(game.result(), win(Color::Black, ResultReason::KingCapture));
    assert_eq!(
        game.board().get(sq("e1")),
        piece(Color::Black, PieceKind::Rook)
    );
    assert_eq!(game.board().get(sq("e8")), None);
}

#[test]
fn a_king_capture_needs_no_duel() {
    let mut game = ChessGame::from_fen(PINNED_ROOK);
    game.play(&mv("e2e8"), Some(DuelWinner::Defender)).unwrap();
    let before = game.board();
    assert_eq!(
        game.play(&mv("e8e1"), Some(DuelWinner::Attacker)),
        Err(MoveError::UnexpectedDuelResult)
    );
    assert_eq!(game.board(), before);
    assert_eq!(game.result(), None);
}

#[test]
fn a_king_that_fails_to_capture_its_checker_loses() {
    let mut game = ChessGame::from_fen("4k3/8/8/8/8/8/3q4/4K3 w - - 0 1");
    game.play(&mv("e1d2"), Some(DuelWinner::Defender)).unwrap();
    assert_eq!(game.result(), win(Color::Black, ResultReason::KingLostDuel));
}

#[test]
fn failing_to_capture_the_checker_exposes_the_king() {
    let mut game = ChessGame::from_fen("4k3/8/8/8/8/8/3q4/2B1K3 w - - 0 1");
    game.play(&mv("c1d2"), Some(DuelWinner::Defender)).unwrap();
    assert_eq!(game.board().get(sq("c1")), None);
    assert_eq!(game.legal_moves(), vec![mv("d2e1")]);
    game.play(&mv("d2e1"), None).unwrap();
    assert_eq!(game.result(), win(Color::Black, ResultReason::KingCapture));
}

#[test]
fn a_knight_can_take_an_exposed_king() {
    let mut game = ChessGame::from_fen("4k3/8/8/8/8/3n4/8/3RK3 w - - 0 1");
    game.play(&mv("d1d3"), Some(DuelWinner::Defender)).unwrap();
    assert_eq!(game.legal_moves(), vec![mv("d3e1")]);
}

#[test]
fn a_pawn_takes_an_exposed_king_without_promoting() {
    let mut game = ChessGame::from_fen("4k3/8/8/8/8/8/3p4/3RK3 w - - 0 1");
    game.play(&mv("d1d2"), Some(DuelWinner::Defender)).unwrap();
    assert_eq!(game.legal_moves(), vec![mv("d2e1")]);
    assert_eq!(game.check_move(&mv("d2e1q")), Err(MoveError::Illegal));
}

#[test]
fn queenside_castling_moves_the_rook_to_d() {
    let mut white = ChessGame::from_fen(CASTLING);
    white.play(&mv("e1c1"), None).unwrap();
    let board = white.board();
    assert_eq!(board.get(sq("c1")), piece(Color::White, PieceKind::King));
    assert_eq!(board.get(sq("d1")), piece(Color::White, PieceKind::Rook));
    assert_eq!(board.get(sq("a1")), None);

    let mut black = ChessGame::from_fen("r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1");
    black.play(&mv("e8c8"), None).unwrap();
    let board = black.board();
    assert_eq!(board.get(sq("c8")), piece(Color::Black, PieceKind::King));
    assert_eq!(board.get(sq("d8")), piece(Color::Black, PieceKind::Rook));
}

#[test]
fn a_promoting_capture_that_wins_promotes() {
    let mut game = ChessGame::from_fen("3r4/4P3/8/8/8/8/k7/4K3 w - - 0 1");
    game.play(&mv("e7d8q"), Some(DuelWinner::Attacker)).unwrap();
    assert_eq!(
        game.board().get(sq("d8")),
        piece(Color::White, PieceKind::Queen)
    );
    assert_eq!(game.board().get(sq("e7")), None);
}

#[test]
fn after_a_king_lost_its_duel_the_board_and_turn_are_final() {
    let mut game = ChessGame::from_fen("k7/8/8/8/8/8/6p1/7K w - - 0 1");
    game.play(&mv("h1g2"), Some(DuelWinner::Defender)).unwrap();
    assert_eq!(game.side_to_move(), Color::Black);
    let board = game.board();
    assert_eq!(board.get(sq("g2")), piece(Color::Black, PieceKind::Pawn));
    assert_eq!(board.get(sq("a8")), piece(Color::Black, PieceKind::King));
    assert_eq!(board.pieces().count(), 2);
}

#[test]
fn any_other_move_while_a_king_is_exposed_is_rejected() {
    let mut game = ChessGame::from_fen(PINNED_ROOK);
    game.play(&mv("e2e8"), Some(DuelWinner::Defender)).unwrap();
    let before = game.board();
    assert_eq!(game.play(&mv("h8h7"), None), Err(MoveError::Illegal));
    assert_eq!(game.board(), before);
    assert_eq!(game.side_to_move(), Color::Black);
}

#[test]
fn in_check_reports_the_side_to_move_when_attacked() {
    let mut game = ChessGame::new();
    assert_eq!(game.in_check(), None);
    play_all(&mut game, &["e2e4", "e7e5", "d1h5", "b8c6"]);
    game.play(&mv("h5f7"), Some(DuelWinner::Attacker)).unwrap();
    assert_eq!(game.in_check(), Some(Color::Black));

    let mut mated = ChessGame::new();
    play_all(&mut mated, &["f2f3", "e7e5", "g2g4", "d8h4"]);
    assert_eq!(mated.in_check(), Some(Color::White));
}

#[test]
fn an_exposed_king_is_not_reported_as_in_check() {
    let mut game = ChessGame::from_fen(PINNED_ROOK);
    game.play(&mv("e2e8"), Some(DuelWinner::Defender)).unwrap();
    assert_eq!(game.in_check(), None);
}

#[test]
fn last_move_is_the_last_move_applied() {
    let mut game = ChessGame::new();
    assert_eq!(game.last_move(), None);
    game.play(&mv("e2e4"), None).unwrap();
    assert_eq!(game.last_move(), Some(mv("e2e4")));

    let mut capture = ChessGame::from_fen(PAWN_TAKES_PAWN);
    capture
        .play(&mv("e4d5"), Some(DuelWinner::Attacker))
        .unwrap();
    assert_eq!(capture.last_move(), Some(mv("e4d5")));

    let mut castle = ChessGame::from_fen(CASTLING);
    castle.play(&mv("e1g1"), None).unwrap();
    assert_eq!(castle.last_move(), Some(mv("e1g1")));
}

// ---- Move list (plan move-list) ----

use shared::chess::{DuelMark, ListedMove};

/// Play `uci` moves; a trailing `+` means the attacker wins its duel, `-`
/// that it loses.
fn play_line(game: &mut ChessGame, line: &[&str]) {
    for m in line {
        let (uci, duel) = match m.strip_suffix('+') {
            Some(u) => (u, Some(DuelWinner::Attacker)),
            None => match m.strip_suffix('-') {
                Some(u) => (u, Some(DuelWinner::Defender)),
                None => (*m, None),
            },
        };
        game.play(&mv(uci), duel)
            .unwrap_or_else(|e| panic!("{uci}: {e:?}"));
    }
}

fn listed(san: &str, duel: Option<DuelMark>) -> ListedMove {
    ListedMove {
        san: san.into(),
        duel,
    }
}

fn sans(game: &ChessGame) -> Vec<&str> {
    game.moves().iter().map(|m| m.san.as_str()).collect()
}

// R1
#[test]
fn quiet_moves_are_listed_in_short_notation() {
    let mut game = ChessGame::new();
    play_line(&mut game, &["e2e4", "e7e5", "g1f3"]);
    assert_eq!(
        game.moves(),
        &[listed("e4", None), listed("e5", None), listed("Nf3", None)]
    );
}

// R2
#[test]
fn a_capture_is_listed_with_its_duel_mark() {
    let mut won = ChessGame::new();
    play_line(&mut won, &["e2e4", "d7d5", "e4d5+"]);
    assert_eq!(won.moves()[2], listed("exd5", Some(DuelMark::Won)));
    let mut lost = ChessGame::new();
    play_line(&mut lost, &["e2e4", "d7d5", "e4d5-"]);
    assert_eq!(lost.moves()[2], listed("exd5", Some(DuelMark::Lost)));
}

// R3
#[test]
fn en_passant_is_a_pawn_capture() {
    let mut game = ChessGame::new();
    play_line(&mut game, &["e2e4", "a7a6", "e4e5", "d7d5", "e5d6+"]);
    assert_eq!(game.moves()[4], listed("exd6", Some(DuelMark::Won)));
}

// R4
#[test]
fn promotions_name_the_new_piece_even_when_the_capture_fails() {
    let fen = "3r4/4P3/k7/8/8/8/8/4K3 w - - 0 1";
    let mut quiet = ChessGame::from_fen(fen);
    play_line(&mut quiet, &["e7e8q"]);
    assert_eq!(sans(&quiet), ["e8=Q"]);
    let mut won = ChessGame::from_fen(fen);
    play_line(&mut won, &["e7d8q+"]);
    assert_eq!(won.moves(), &[listed("exd8=Q", Some(DuelMark::Won))]);
    let mut lost = ChessGame::from_fen(fen);
    play_line(&mut lost, &["e7d8q-"]);
    assert_eq!(lost.moves(), &[listed("exd8=Q", Some(DuelMark::Lost))]);
}

// R5
#[test]
fn castling_is_listed_as_o_o_and_o_o_o() {
    let mut game = ChessGame::from_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
    play_line(&mut game, &["e1g1", "e8c8"]);
    assert_eq!(sans(&game), ["O-O", "O-O-O"]);
}

// R11
#[test]
fn a_move_that_is_not_played_is_not_listed() {
    let mut game = ChessGame::new();
    assert_eq!(game.play(&mv("e2e5"), None), Err(MoveError::Illegal));
    play_line(&mut game, &["e2e4", "d7d5"]);
    assert_eq!(
        game.play(&mv("e4d5"), None),
        Err(MoveError::DuelResultMissing)
    );
    assert_eq!(sans(&game), ["e4", "d5"]);
}

// R6
#[test]
fn a_piece_is_told_apart_from_its_twins_by_file_then_rank_then_both() {
    for (fen, uci, want) in [
        ("4k3/8/8/8/8/8/8/1N3N1K w - - 0 1", "b1d2", "Nbd2"),
        ("k7/8/8/8/8/4R3/8/4R2K w - - 0 1", "e1e2", "R1e2"),
        ("4k3/8/8/8/8/Q7/8/Q1Q1K3 w - - 0 1", "a1b2", "Qa1b2"),
        // The e2 knight is pinned: its c3 move is illegal, so no twin.
        ("k3r3/8/8/8/8/8/4N3/1N2K3 w - - 0 1", "b1c3", "Nc3"),
    ] {
        let mut game = ChessGame::from_fen(fen);
        play_line(&mut game, &[uci]);
        assert_eq!(sans(&game), [want], "{fen} {uci}");
    }
}

// R7
#[test]
fn check_and_checkmate_are_marked() {
    let mut check = ChessGame::new();
    play_line(&mut check, &["e2e4", "d7d6", "f1b5"]);
    assert_eq!(sans(&check)[2], "Bb5+");
    let mut mate = ChessGame::new();
    play_line(&mut mate, &["f2f3", "e7e5", "g2g4", "d8h4"]);
    assert_eq!(sans(&mate)[3], "Qh4#");
}

// R8
#[test]
fn a_failed_capture_exposing_the_king_and_the_king_capture() {
    let mut game = ChessGame::from_fen("k3r3/8/8/8/8/8/4R3/4K3 w - - 0 1");
    play_line(&mut game, &["e2e8-", "e8e1"]);
    assert_eq!(
        game.moves(),
        &[listed("Rxe8+", Some(DuelMark::Lost)), listed("Rxe1#", None)]
    );
}

// R9
#[test]
fn a_king_losing_its_own_duel_has_no_suffix() {
    let mut game = ChessGame::from_fen("4k3/8/8/8/8/8/3p4/4K3 w - - 0 1");
    play_line(&mut game, &["e1d2-"]);
    assert_eq!(game.moves(), &[listed("Kxd2", Some(DuelMark::Lost))]);
    assert_eq!(
        game.result().map(|r| r.reason),
        Some(ResultReason::KingLostDuel)
    );
}

// R10
#[test]
fn a_failed_capture_that_uncovers_check_is_marked() {
    let mut game = ChessGame::from_fen("4k3/8/3p4/8/4N3/8/8/4R1K1 w - - 0 1");
    play_line(&mut game, &["e4d6-"]);
    assert_eq!(game.moves(), &[listed("Nxd6+", Some(DuelMark::Lost))]);
}

#[test]
fn stalemate_has_no_suffix() {
    // Qg6 leaves the h8 king with no move and not in check.
    let mut game = ChessGame::from_fen("7k/8/5K2/8/8/8/8/6Q1 w - - 0 1");
    play_line(&mut game, &["g1g6"]);
    assert_eq!(
        game.result().map(|r| r.reason),
        Some(ResultReason::Stalemate)
    );
    assert_eq!(sans(&game), ["Qg6"]);
}
