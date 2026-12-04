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

impl Color {
    pub fn opposite(self) -> Color {
        match self {
            Color::White => Color::Black,
            Color::Black => Color::White,
        }
    }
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
    /// The board is centred on the origin; white sits on -z looking towards
    /// +z, so the a-file is on +x (White's left).
    pub fn world_center(self) -> [f32; 2] {
        let half = 4.0 * SQUARE_SIZE;
        [
            half - self.file as f32 * SQUARE_SIZE - SQUARE_SIZE / 2.0,
            self.rank as f32 * SQUARE_SIZE - half + SQUARE_SIZE / 2.0,
        ]
    }
}

/// A chess move as players send it. Castling is the king moving two squares
/// (e1g1, e1c1, e8g8, e8c8). `promotion` is required exactly when a pawn
/// reaches the last rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ChessMove {
    pub from: Square,
    pub to: Square,
    pub promotion: Option<PieceKind>,
}

/// One entry of the **Move list** (plan move-list D4): the move in short
/// algebraic notation with English piece letters, and its **Duel mark** if
/// a duel decided it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListedMove {
    pub san: String,
    pub duel: Option<DuelMark>,
}

/// How a capture's duel went, from the attacker's side: `Won`, the capture
/// stands; `Lost`, a **Failed capture**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DuelMark {
    Won,
    Lost,
}

/// How a chess game ended. `winner: None` is a draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameResult {
    pub winner: Option<Color>,
    pub reason: ResultReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultReason {
    Checkmate,
    /// An exposed king was taken.
    KingCapture,
    /// A king attacked, lost the duel and was removed.
    KingLostDuel,
    Stalemate,
    ThreefoldRepetition,
    FiftyMoveRule,
    /// Only the two kings are left.
    BareKings,
    /// The opponent left the match (forfeit).
    OpponentLeft,
    Resignation,
    /// A chess clock ran out.
    Timeout,
    DrawAgreement,
}

/// 8x8 board, indexed `[rank][file]`. Serialises as the bare 8x8 array.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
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

    #[test]
    fn a1_is_on_whites_left() {
        // White sits on -z looking towards +z, so its left is +x.
        let a1 = Square::new(0, 0).unwrap().world_center();
        let h1 = Square::new(7, 0).unwrap().world_center();
        assert!(a1[0] > h1[0], "file a must be on +x");
        assert!(a1[1] < 0.0, "rank 1 on White's side (-z)");
    }

    fn json(s: &str) -> serde_json::Value {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn chess_move_json_shape() {
        let e2e4 = ChessMove {
            from: Square::new(4, 1).unwrap(),
            to: Square::new(4, 3).unwrap(),
            promotion: None,
        };
        assert_eq!(
            serde_json::to_value(e2e4).unwrap(),
            json(r#"{"from":{"file":4,"rank":1},"to":{"file":4,"rank":3},"promotion":null}"#)
        );
        let e7e8q = ChessMove {
            from: Square::new(4, 6).unwrap(),
            to: Square::new(4, 7).unwrap(),
            promotion: Some(PieceKind::Queen),
        };
        assert_eq!(serde_json::to_value(e7e8q).unwrap()["promotion"], "queen");
    }

    #[test]
    fn game_result_json_shape() {
        let win = GameResult {
            winner: Some(Color::Black),
            reason: ResultReason::KingLostDuel,
        };
        assert_eq!(
            serde_json::to_value(win).unwrap(),
            json(r#"{"winner":"black","reason":"king_lost_duel"}"#)
        );
        let draw = GameResult {
            winner: None,
            reason: ResultReason::Stalemate,
        };
        assert_eq!(
            serde_json::to_value(draw).unwrap(),
            json(r#"{"winner":null,"reason":"stalemate"}"#)
        );
    }
}
