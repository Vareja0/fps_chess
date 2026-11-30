//! What each **Difficulty** means (plan bot D4, D5, D8): one table, so
//! tuning (D12) changes numbers in one place.

use std::time::Duration;

use shared::protocol::Difficulty;

/// A level's chess (plan bot D4, D5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChessLevel {
    /// Search depth in plies.
    pub depth: u8,
    /// Each root move's score moves by up to this many centipawns, at random.
    pub noise_cp: i32,
    /// Longest it thinks about one move.
    pub cap: Duration,
    /// Captures may fail (**Duel odds**); `false` assumes they always win.
    pub odds: bool,
    /// The odds follow the duels already fought in the match.
    pub learns: bool,
}

pub fn chess(level: Difficulty) -> ChessLevel {
    match level {
        Difficulty::Easy => ChessLevel {
            depth: 1,
            noise_cp: 150,
            cap: Duration::from_millis(300),
            odds: false,
            learns: false,
        },
        Difficulty::Normal => ChessLevel {
            depth: 3,
            noise_cp: 30,
            cap: Duration::from_secs(1),
            odds: false,
            learns: false,
        },
        Difficulty::Hard => ChessLevel {
            depth: 5,
            noise_cp: 0,
            cap: Duration::from_secs(3),
            odds: true,
            learns: true,
        },
    }
}
