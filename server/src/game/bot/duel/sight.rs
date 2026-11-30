//! What the bot may know of its enemy (plan bot D7): only what it could see
//! along clear lines from its eye, or hear from the enemy's shots.

use shared::arena::Arena;

use crate::game::duel::{obstacle_distance, EYE_HEIGHT};

/// Heights above the feet the bot looks for: chest and head.
const LOOK_AT: [f32; 2] = [1.2, 1.6];

/// A clear line from the eye of a body at `from` (feet) to the chest or
/// head of a body at `to` (feet).
pub fn sees(arena: &Arena, from: [f32; 3], to: [f32; 3]) -> bool {
    let eye = [from[0], from[1] + EYE_HEIGHT, from[2]];
    LOOK_AT.iter().any(|h| {
        let target = [to[0], to[1] + h, to[2]];
        clear(arena, eye, target)
    })
}

/// Nothing in the arena between two points.
pub fn clear(arena: &Arena, a: [f32; 3], b: [f32; 3]) -> bool {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if len < 1e-4 {
        return true;
    }
    let dir = d.map(|v| v / len);
    obstacle_distance(a, dir, &arena.boxes, &arena.ramps).is_none_or(|hit| hit >= len)
}

/// Feet position of a shooter whose eye was at `origin`.
pub fn feet_of_eye(origin: [f32; 3]) -> [f32; 3] {
    [origin[0], origin[1] - EYE_HEIGHT, origin[2]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::arena::{Aabb, Ramp, Rise};

    fn arena(boxes: Vec<Aabb>, ramps: Vec<Ramp>) -> Arena {
        Arena {
            name: "test".into(),
            spawns: [[0.0, 0.0, -10.0], [0.0, 0.0, 10.0]],
            boxes,
            ramps,
        }
    }

    // B2
    #[test]
    fn walls_and_ramps_block_sight_clear_air_does_not() {
        let a = [0.0, 0.0, -10.0];
        let b = [0.0, 0.0, 10.0];
        assert!(sees(&arena(vec![], vec![]), a, b));
        let wall = Aabb::centred([0.0, 1.5, 0.0], [4.0, 3.0, 0.5]);
        assert!(!sees(&arena(vec![wall], vec![]), a, b));
        // A low box hides the chest but not the head... it is under both rays here.
        let low = Aabb::centred([0.0, 0.4, 0.0], [4.0, 0.8, 0.5]);
        assert!(sees(&arena(vec![low], vec![]), a, b));
        let ramp = Ramp {
            min: [-2.0, 0.0, -1.0],
            max: [2.0, 3.0, 1.0],
            rise: Rise::PosZ,
        };
        assert!(!sees(&arena(vec![], vec![ramp]), a, b));
    }
}
