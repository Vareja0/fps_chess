//! Chess model: pieces, squares and the board, plus how a square maps to
//! world space in the 3D arena.

use serde::{Deserialize, Serialize};

/// World-space edge length of one square.
pub const SQUARE_SIZE: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    White,
    Black,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PieceKind {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Piece {
    pub color: Color,
    pub kind: PieceKind,
}

/// A board square. `file` 0..8 is a..h, `rank` 0..8 is 1..8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Square {
    pub file: u8,
    pub rank: u8,
}

impl Square {
    pub fn new(file: u8, rank: u8) -> Option<Self> {
        (file < 8 && rank < 8).then_some(Self { file, rank })
    }

    /// Centre of the square in world space as `[x, z]`.
    /// The board is centred on the origin; white sits on -z.
    pub fn world_center(self) -> [f32; 2] {
        let half = 4.0 * SQUARE_SIZE;
        [
            self.file as f32 * SQUARE_SIZE - half + SQUARE_SIZE / 2.0,
            self.rank as f32 * SQUARE_SIZE - half + SQUARE_SIZE / 2.0,
        ]
    }
}

/// 8x8 board, indexed `[rank][file]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    squares: [[Option<Piece>; 8]; 8],
}

impl Board {
    pub fn empty() -> Self {
        Self {
            squares: [[None; 8]; 8],
        }
    }

    /// Standard chess starting position.
    pub fn standard() -> Self {
        use PieceKind::*;
        let back = [Rook, Knight, Bishop, Queen, King, Bishop, Knight, Rook];
        let mut board = Self::empty();
        for (file, kind) in back.into_iter().enumerate() {
            board.squares[0][file] = Some(Piece {
                color: Color::White,
                kind,
            });
            board.squares[1][file] = Some(Piece {
                color: Color::White,
                kind: Pawn,
            });
            board.squares[6][file] = Some(Piece {
                color: Color::Black,
                kind: Pawn,
            });
            board.squares[7][file] = Some(Piece {
                color: Color::Black,
                kind,
            });
        }
        board
    }

    pub fn get(&self, sq: Square) -> Option<Piece> {
        self.squares[sq.rank as usize][sq.file as usize]
    }

    pub fn set(&mut self, sq: Square, piece: Option<Piece>) {
        self.squares[sq.rank as usize][sq.file as usize] = piece;
    }

    /// Every occupied square with its piece.
    pub fn pieces(&self) -> impl Iterator<Item = (Square, Piece)> + '_ {
        (0..8u8).flat_map(move |rank| {
            (0..8u8).filter_map(move |file| {
                let sq = Square { file, rank };
                self.get(sq).map(|p| (sq, p))
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_board_has_32_pieces() {
        assert_eq!(Board::standard().pieces().count(), 32);
    }

    #[test]
    fn kings_start_on_e_file() {
        let b = Board::standard();
        let e1 = Square::new(4, 0).unwrap();
        let e8 = Square::new(4, 7).unwrap();
        assert_eq!(
            b.get(e1),
            Some(Piece {
                color: Color::White,
                kind: PieceKind::King
            })
        );
        assert_eq!(
            b.get(e8),
            Some(Piece {
                color: Color::Black,
                kind: PieceKind::King
            })
        );
    }

    #[test]
    fn square_out_of_range_is_none() {
        assert!(Square::new(8, 0).is_none());
        assert!(Square::new(0, 8).is_none());
    }

    #[test]
    fn board_is_centred_on_origin() {
        let a1 = Square::new(0, 0).unwrap().world_center();
        let h8 = Square::new(7, 7).unwrap().world_center();
        assert_eq!(a1[0], -h8[0]);
        assert_eq!(a1[1], -h8[1]);
    }
}
