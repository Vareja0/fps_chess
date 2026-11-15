//! Chess rules for the server, wrapping `cozy-chess` (ADR-0005), plus our
//! additions: every capture is a duel, failed captures, exposed kings.
//! Rules: docs/game-design.md; plan: docs/plans/chess-rules.md.

use cozy_chess as cc;
use shared::chess::{Board, ChessMove, Color, GameResult, Piece, PieceKind, Square};

/// What a legal move is, decided before it is played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveKind {
    /// No capture (includes castling and non-capturing promotion).
    Quiet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveError {
    /// The game already has a result.
    GameOver,
    /// Not one of `legal_moves()`.
    Illegal,
}

/// One chess game, from the standard start to its result.
pub struct ChessGame {
    board: cc::Board,
}

impl ChessGame {
    /// Standard starting position, white to move.
    pub fn new() -> Self {
        Self {
            board: cc::Board::default(),
        }
    }

    pub fn side_to_move(&self) -> Color {
        color_from(self.board.side_to_move())
    }

    /// Current piece placement.
    pub fn board(&self) -> Board {
        let mut out = Board::empty();
        for sq in self.board.occupied() {
            let (Some(kind), Some(color)) = (self.board.piece_on(sq), self.board.color_on(sq))
            else {
                continue;
            };
            out.set(
                square_from(sq),
                Some(Piece {
                    color: color_from(color),
                    kind: kind_from(kind),
                }),
            );
        }
        out
    }

    /// Every legal move for the side to move.
    pub fn legal_moves(&self) -> Vec<ChessMove> {
        self.legal().into_iter().map(|(m, _)| m).collect()
    }

    /// Classify a move without playing it.
    pub fn check_move(&self, mv: &ChessMove) -> Result<MoveKind, MoveError> {
        self.find(mv).map(|_| MoveKind::Quiet)
    }

    /// Play a move. On error nothing changes.
    pub fn play(&mut self, mv: &ChessMove, _duel: Option<()>) -> Result<(), MoveError> {
        let engine_move = self.find(mv)?;
        self.board.play(engine_move);
        Ok(())
    }

    pub fn result(&self) -> Option<GameResult> {
        None
    }

    fn find(&self, mv: &ChessMove) -> Result<cc::Move, MoveError> {
        self.legal()
            .into_iter()
            .find(|(m, _)| m == mv)
            .map(|(_, e)| e)
            .ok_or(MoveError::Illegal)
    }

    /// Legal moves paired with their engine form.
    fn legal(&self) -> Vec<(ChessMove, cc::Move)> {
        let mut out = Vec::new();
        self.board.generate_moves(|moves| {
            for m in moves {
                out.push((move_from(m), m));
            }
            false
        });
        out
    }
}

fn color_from(c: cc::Color) -> Color {
    match c {
        cc::Color::White => Color::White,
        cc::Color::Black => Color::Black,
    }
}

fn kind_from(p: cc::Piece) -> PieceKind {
    match p {
        cc::Piece::Pawn => PieceKind::Pawn,
        cc::Piece::Knight => PieceKind::Knight,
        cc::Piece::Bishop => PieceKind::Bishop,
        cc::Piece::Rook => PieceKind::Rook,
        cc::Piece::Queen => PieceKind::Queen,
        cc::Piece::King => PieceKind::King,
    }
}

fn square_from(s: cc::Square) -> Square {
    Square::new(s.file() as u8, s.rank() as u8).expect("cozy squares are on the board")
}

fn move_from(m: cc::Move) -> ChessMove {
    ChessMove {
        from: square_from(m.from),
        to: square_from(m.to),
        promotion: m.promotion.map(kind_from),
    }
}

#[cfg(test)]
mod tests;
