//! Types shared by every part of the game: the chess model, the wire
//! protocol and the deterministic movement step.
//!
//! The browser client mirrors these by hand in `client/src/net/protocol.ts`
//! and `client/src/game/movement.ts`. Change both sides together.

pub mod arena;
pub mod chess;
pub mod hitbox;
pub mod movement;
pub mod pose;
pub mod protocol;
pub mod time_control;
pub mod weapons;
pub mod wire;

/// Server simulation rate. Client sends one input frame per tick.
pub const TICK_RATE_HZ: u32 = 60;

/// Seconds simulated by one tick.
pub const TICK_DT: f32 = 1.0 / TICK_RATE_HZ as f32;

/// `ms` as a whole number of ticks at `hz`, rounded to the nearest (not
/// clamped: 0 ms is 0 ticks). Mirror: `ticksAt` in `client/src/net/protocol.ts`
/// (plan tick-60 D1).
pub const fn ticks_at(ms: u32, hz: u32) -> u32 {
    (ms * hz + 500) / 1000
}

/// `ms` as ticks at `TICK_RATE_HZ`: every tick-counted duration is written
/// through this, so changing the rate keeps durations in real time.
pub const fn ticks(ms: u32) -> u32 {
    ticks_at(ms, TICK_RATE_HZ)
}

/// Every duelist's health at the start of a duel.
pub const DUEL_HEALTH: u32 = 100;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn k1_ticks_round_a_duration_to_the_nearest_tick_at_any_rate() {
        let table = [
            (400, 12, 24),
            (133, 4, 8),
            (267, 8, 16),
            (1067, 32, 64),
            (2133, 64, 128),
            (10_000, 300, 600),
            (0, 0, 0),
        ];
        for (ms, at30, at60) in table {
            assert_eq!(ticks_at(ms, 30), at30, "{ms} ms at 30 Hz");
            assert_eq!(ticks_at(ms, 60), at60, "{ms} ms at 60 Hz");
        }
        assert_eq!(ticks(1000), TICK_RATE_HZ);
    }
}
