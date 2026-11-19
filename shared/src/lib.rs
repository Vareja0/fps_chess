//! Types shared by every part of the game: the chess model, the wire
//! protocol and the deterministic movement step.
//!
//! The browser client mirrors these by hand in `client/src/net/protocol.ts`
//! and `client/src/game/movement.ts`. Change both sides together.

pub mod arena;
pub mod chess;
pub mod hitbox;
pub mod movement;
pub mod protocol;
pub mod weapons;
pub mod wire;

/// Server simulation rate. Client sends one input frame per tick.
pub const TICK_RATE_HZ: u32 = 30;

/// Seconds simulated by one tick.
pub const TICK_DT: f32 = 1.0 / TICK_RATE_HZ as f32;

/// Every duelist's health at the start of a duel.
pub const DUEL_HEALTH: u32 = 100;
