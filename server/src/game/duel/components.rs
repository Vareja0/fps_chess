//! ECS components of the duel's world. Plain data; behaviour lives in the
//! duel module.

use shared::{chess::Piece, movement::MotionState, protocol::DuelRole};

/// Network-visible id, stable for the entity's lifetime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetId(pub u64);

/// Where a duelist is, how it moves, and where it looks.
#[derive(Debug, Clone, Copy)]
pub struct Transform {
    pub motion: MotionState,
    pub yaw: f32,
}

/// A duelist's body, driven by its player's inputs and tagged with the
/// piece it is playing.
#[derive(Debug, Clone)]
pub struct Player {
    pub name: String,
    pub role: DuelRole,
    #[allow(dead_code)] // read once weapons depend on the piece (#8)
    pub piece: Piece,
}
