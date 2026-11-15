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
