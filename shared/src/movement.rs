//! Deterministic player movement. Server runs it authoritatively; client
//! runs the same step for prediction (mirror in `client/src/game/movement.ts`).

use crate::protocol::InputFrame;

/// Player ground speed, world units per second.
pub const PLAYER_SPEED: f32 = 8.0;

/// Placeholder arena bound: players stay within ±this on x and z.
pub const ARENA_HALF_SIZE: f32 = 30.0;

/// Advance `pos` by one input frame over `dt` seconds.
///
/// Yaw 0 looks down -Z (Three.js camera convention). `move_z` +1 is
/// forward, `move_x` +1 is strafe right. Diagonal input is normalised.
pub fn step(pos: [f32; 3], input: &InputFrame, dt: f32) -> [f32; 3] {
    let (sin, cos) = input.yaw.sin_cos();
    let fwd = [-sin, -cos];
    let right = [cos, -sin];

    let mx = input.move_x.clamp(-1.0, 1.0);
    let mz = input.move_z.clamp(-1.0, 1.0);
    let mut dx = right[0] * mx + fwd[0] * mz;
    let mut dz = right[1] * mx + fwd[1] * mz;

    let len = (dx * dx + dz * dz).sqrt();
    if len > 1.0 {
        dx /= len;
        dz /= len;
    }

    let bound = |v: f32| v.clamp(-ARENA_HALF_SIZE, ARENA_HALF_SIZE);
    [
        bound(pos[0] + dx * PLAYER_SPEED * dt),
        pos[1],
        bound(pos[2] + dz * PLAYER_SPEED * dt),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(move_x: f32, move_z: f32, yaw: f32) -> InputFrame {
        InputFrame {
            seq: 0,
            move_x,
            move_z,
            yaw,
            pitch: 0.0,
            fire: false,
            reload: false,
        }
    }

    #[test]
    fn forward_at_zero_yaw_moves_negative_z() {
        let p = step([0.0; 3], &input(0.0, 1.0, 0.0), 1.0);
        assert!(p[0].abs() < 1e-5);
        assert!((p[2] + PLAYER_SPEED).abs() < 1e-5);
    }

    #[test]
    fn diagonal_is_not_faster() {
        let p = step([0.0; 3], &input(1.0, 1.0, 0.0), 1.0);
        let dist = (p[0] * p[0] + p[2] * p[2]).sqrt();
        assert!((dist - PLAYER_SPEED).abs() < 1e-4);
    }

    #[test]
    fn players_cannot_leave_the_arena() {
        let p = step([29.9, 0.0, 0.0], &input(1.0, 0.0, 0.0), 1.0);
        assert_eq!(p[0], ARENA_HALF_SIZE);
        let p = step([0.0, 0.0, -29.9], &input(0.0, 1.0, 0.0), 1.0);
        assert_eq!(p[2], -ARENA_HALF_SIZE);
    }

    #[test]
    fn oversized_input_is_clamped() {
        let p = step([0.0; 3], &input(0.0, 50.0, 0.0), 1.0);
        assert!((p[2] + PLAYER_SPEED).abs() < 1e-5);
    }
}
