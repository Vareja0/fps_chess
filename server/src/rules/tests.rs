use super::*;
use shared::chess::{Board, Color, PieceKind, Square};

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
