//! ECS components. Plain data; behaviour lives in `systems`.

use shared::chess::{Piece, Square};

/// Network-visible id, stable for the entity's lifetime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetId(pub u64);

#[derive(Debug, Clone, Copy)]
pub struct Transform {
    pub pos: [f32; 3],
    pub yaw: f32,
}

/// Entity driven by a connected player's inputs.
#[derive(Debug, Clone)]
pub struct Player {
    pub name: String,
    #[allow(dead_code)] // used once matches track reconnects
    pub session_id: String,
}

/// A chess piece standing in the arena.
#[derive(Debug, Clone, Copy)]
pub struct ChessPiece {
    pub piece: Piece,
    #[allow(dead_code)] // used once chess moves are simulated
    pub square: Square,
}
