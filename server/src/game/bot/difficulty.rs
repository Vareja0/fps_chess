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

/// Which traits a level uses (plan bot D8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraitUse {
    Never,
    /// Rook sprint while seeking far, pawn charge to close in, knight double
    /// jump on a strafe change.
    Travel,
    /// Travel, plus dashes and blink into cover when hurt.
    Tactical,
}

/// A level's duelling (plan bot D8, D8b).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DuelLevel {
    /// From first sight to the first shot or turn.
    pub reaction_ms: u32,
    /// Aim error on first sight, and once settled (1 s of sight), degrees.
    pub aim_start_deg: f32,
    pub aim_end_deg: f32,
    /// Fastest turn, degrees per second.
    pub turn_deg_s: f32,
    /// Flanks an unseen enemy, takes cover when hurt and reloads there.
    pub tactics: bool,
    pub traits: TraitUse,
    /// How long it strafes one way before switching, ms.
    pub strafe_ms: (u32, u32),
}

pub fn duel(level: Difficulty) -> DuelLevel {
    match level {
        Difficulty::Easy => DuelLevel {
            reaction_ms: 450,
            aim_start_deg: 9.0,
            aim_end_deg: 4.0,
            turn_deg_s: 180.0,
            tactics: false,
            traits: TraitUse::Never,
            strafe_ms: (1500, 2500),
        },
        Difficulty::Normal => DuelLevel {
            reaction_ms: 300,
            aim_start_deg: 6.0,
            aim_end_deg: 2.0,
            turn_deg_s: 360.0,
            tactics: true,
            traits: TraitUse::Travel,
            strafe_ms: (500, 1200),
        },
        Difficulty::Hard => DuelLevel {
            reaction_ms: 180,
            aim_start_deg: 4.0,
            aim_end_deg: 0.8,
            turn_deg_s: 720.0,
            tactics: true,
            traits: TraitUse::Tactical,
            strafe_ms: (500, 1200),
        },
    }
}
