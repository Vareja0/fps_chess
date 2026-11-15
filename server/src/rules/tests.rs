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
