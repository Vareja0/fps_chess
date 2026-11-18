//! The duel arena (glossary: **Arena**, **Cover**): axis-aligned boxes for
//! walls and cover, shared by the server (collision, hitscan) and sent to the
//! client in the duel phase, so the layout is never mirrored by hand.
//! Plan: docs/plans/arena.md.

use serde::{Deserialize, Serialize};

/// A duelist's collision body: half-width on x and z, and height from the
/// feet. Hitboxes (`hitbox`) reach the same height; their radii follow the
/// piece.
pub const BODY_HALF: f32 = 0.4;
pub const BODY_HEIGHT: f32 = 1.8;

/// An axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aabb {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Aabb {
    /// The box with this centre and size.
    pub fn centred(centre: [f32; 3], size: [f32; 3]) -> Self {
        Self {
            min: [0, 1, 2].map(|i| centre[i] - size[i] / 2.0),
            max: [0, 1, 2].map(|i| centre[i] + size[i] / 2.0),
        }
    }
}

/// Which way a ramp's surface goes up (plan ramps D1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rise {
    PosX,
    NegX,
    PosZ,
    NegZ,
}

/// A ramp (glossary: **Ramp**): the part of its box below a plane that is
/// at `min.y` along the low end and `max.y` along the high end; the high
/// end is the `max` side of the rise axis for `Pos*`, the `min` side for
/// `Neg*` (plan ramps D1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ramp {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub rise: Rise,
}

impl Ramp {
    /// How far up the slope (x, z) is: 0 at the low end, 1 at the high end, unclamped.
    pub fn slope_fraction(&self, x: f32, z: f32) -> f32 {
        let (axis, v) = match self.rise {
            Rise::PosX | Rise::NegX => (0, x),
            Rise::PosZ | Rise::NegZ => (2, z),
        };
        let len = self.max[axis] - self.min[axis];
        match self.rise {
            Rise::PosX | Rise::PosZ => (v - self.min[axis]) / len,
            Rise::NegX | Rise::NegZ => (self.max[axis] - v) / len,
        }
    }

    /// The surface height at (x, z), clamped to the ramp's length.
    pub fn surface(&self, x: f32, z: f32) -> f32 {
        let t = self.slope_fraction(x, z).clamp(0.0, 1.0);
        self.min[1] + (self.max[1] - self.min[1]) * t
    }
}

/// A duel's map: walls and cover, and ramps; the floor is the plane y = 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Arena {
    pub name: String,
    pub boxes: Vec<Aabb>,
    #[serde(default)]
    pub ramps: Vec<Ramp>,
}

/// The only arena for now (plan D1): a 40 × 56 m walled room with
/// point-symmetric cover.
pub fn placeholder() -> Arena {
    let b = Aabb::centred;
    let mut boxes = vec![
        // Walls, 4 m high, around x in [-20, 20], z in [-28, 28].
        b([0.0, 2.0, 28.5], [42.0, 4.0, 1.0]),
        b([0.0, 2.0, -28.5], [42.0, 4.0, 1.0]),
        b([20.5, 2.0, 0.0], [1.0, 4.0, 56.0]),
        b([-20.5, 2.0, 0.0], [1.0, 4.0, 56.0]),
        // Pillars (full cover).
        b([-6.0, 2.0, 8.0], [2.0, 4.0, 2.0]),
        b([6.0, 2.0, -8.0], [2.0, 4.0, 2.0]),
        // Mid walls (tall cover).
        b([4.0, 1.25, 3.0], [6.0, 2.5, 1.0]),
        b([-4.0, 1.25, -3.0], [6.0, 2.5, 1.0]),
    ];
    // Low covers: hide a duelist up to the chest; too high to jump onto.
    for (x, z) in [(12.0, 16.0), (-12.0, 16.0), (12.0, -16.0), (-12.0, -16.0)] {
        boxes.push(b([x, 0.6, z], [2.0, 1.2, 2.0]));
    }
    Arena {
        name: "placeholder".into(),
        boxes,
        ramps: Vec::new(),
    }
}

/// The duel arena (plan crypt-arena D1-D5): the kit courtyard. Its boxes are
/// generated from the layout by `client/scripts/compose-arena.mjs` (one per
/// placed piece, then the invisible bounds), never typed by hand.
pub fn crypt() -> Arena {
    serde_json::from_str(include_str!("../arenas/crypt.json"))
        .expect("shared/arenas/crypt.json is a valid arena")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The plan's test ramp: x -1..1, z -2..2, rising to 0.9 at z = -2.
    fn test_ramp() -> Ramp {
        Ramp {
            min: [-1.0, 0.0, -2.0],
            max: [1.0, 0.9, 2.0],
            rise: Rise::NegZ,
        }
    }

    #[test]
    fn a_ramp_surface_rises_linearly_from_its_low_end() {
        let r = test_ramp();
        assert!((r.surface(0.0, 2.0) - 0.0).abs() < 1e-6);
        assert!((r.surface(0.0, -2.0) - 0.9).abs() < 1e-6);
        assert!((r.surface(0.0, 0.0) - 0.45).abs() < 1e-6);
        assert!((r.surface(0.0, 9.0) - 0.0).abs() < 1e-6, "clamped low");
        assert!((r.surface(0.0, -9.0) - 0.9).abs() < 1e-6, "clamped high");
        let x = Ramp {
            min: [0.0, 0.0, 0.0],
            max: [4.0, 1.0, 2.0],
            rise: Rise::PosX,
        };
        assert!((x.surface(1.0, 1.0) - 0.25).abs() < 1e-6);
    }

    #[test]
    fn an_arena_without_ramps_parses_and_ramps_round_trip() {
        let a: Arena = serde_json::from_str(r#"{"name":"a","boxes":[]}"#).unwrap();
        assert!(a.ramps.is_empty());
        let with = Arena {
            name: "b".into(),
            boxes: vec![],
            ramps: vec![test_ramp()],
        };
        let json = serde_json::to_string(&with).unwrap();
        assert!(json.contains(r#""rise":"neg_z""#), "{json}");
        assert_eq!(serde_json::from_str::<Arena>(&json).unwrap(), with);
    }

    /// Does the segment from `a` to `b` pass through `bx`?
    fn segment_hits(a: [f32; 3], b: [f32; 3], bx: &Aabb) -> bool {
        let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
        for i in 0..3 {
            let d = b[i] - a[i];
            if d.abs() < 1e-9 {
                if a[i] < bx.min[i] || a[i] > bx.max[i] {
                    return false;
                }
            } else {
                let (t0, t1) = ((bx.min[i] - a[i]) / d, (bx.max[i] - a[i]) / d);
                lo = lo.max(t0.min(t1));
                hi = hi.min(t0.max(t1));
            }
        }
        lo <= hi
    }

    /// The placeholder layout as JSON, for the arena model generator and its
    /// client-side checks (plan arena-model D3).
    const PLACEHOLDER_FIXTURE: &str = include_str!("../arenas/placeholder.json");

    #[test]
    fn the_placeholder_fixture_is_the_placeholder_layout() {
        let fixture: Arena = serde_json::from_str(PLACEHOLDER_FIXTURE).unwrap();
        assert_eq!(fixture, placeholder());
    }

    /// Rewrites the fixture after a layout change:
    /// `cargo test -p shared write_placeholder_fixture -- --ignored`.
    #[test]
    #[ignore]
    fn write_placeholder_fixture() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/arenas/placeholder.json");
        let json = serde_json::to_string_pretty(&placeholder()).unwrap();
        std::fs::write(path, json + "\n").unwrap();
    }

    #[test]
    fn the_placeholder_has_four_walls_and_eight_cover_blocks_point_symmetric() {
        let arena = placeholder();
        assert_eq!(arena.name, "placeholder");
        assert_eq!(arena.boxes.len(), 12);
        for b in &arena.boxes {
            let mirrored = Aabb {
                min: [-b.max[0], b.min[1], -b.max[2]],
                max: [-b.min[0], b.max[1], -b.min[2]],
            };
            assert!(arena.boxes.contains(&mirrored), "{b:?} has no mirror");
        }
    }

    #[test]
    fn the_walls_enclose_a_40_by_56_room() {
        let boxes = placeholder().boxes;
        let walls: Vec<_> = boxes
            .iter()
            .filter(|b| {
                b.max[1] == 4.0 && (b.max[0] - b.min[0] > 40.0 || b.max[2] - b.min[2] > 50.0)
            })
            .collect();
        assert_eq!(walls.len(), 4);
        assert!(walls.iter().any(|b| b.min[2] == 28.0));
        assert!(walls.iter().any(|b| b.max[2] == -28.0));
        assert!(walls.iter().any(|b| b.min[0] == 20.0));
        assert!(walls.iter().any(|b| b.max[0] == -20.0));
    }

    #[test]
    fn spawns_are_clear_and_see_each_other() {
        let boxes = placeholder().boxes;
        let body = |z: f32| {
            Aabb::centred(
                [0.0, BODY_HEIGHT / 2.0, z],
                [2.0 * BODY_HALF, BODY_HEIGHT, 2.0 * BODY_HALF],
            )
        };
        for z in [-20.0, 20.0] {
            let b = body(z);
            assert!(boxes
                .iter()
                .all(|bx| (0..3).any(|i| b.max[i] <= bx.min[i] || b.min[i] >= bx.max[i])));
        }
        assert!(boxes
            .iter()
            .all(|bx| !segment_hits([0.0, 1.7, -20.0], [0.0, 1.7, 20.0], bx)));
    }

    #[test]
    fn the_crypt_is_point_symmetric() {
        let arena = crypt();
        assert_eq!(arena.name, "crypt");
        let near = |a: &Aabb, b: &Aabb| {
            (0..3).all(|i| (a.min[i] - b.min[i]).abs() < 1e-3 && (a.max[i] - b.max[i]).abs() < 1e-3)
        };
        for b in &arena.boxes {
            let mirrored = Aabb {
                min: [-b.max[0], b.min[1], -b.max[2]],
                max: [-b.min[0], b.max[1], -b.min[2]],
            };
            assert!(
                arena.boxes.iter().any(|o| near(o, &mirrored)),
                "{b:?} has no mirror"
            );
        }
    }

    #[test]
    fn the_crypt_has_four_ramps_each_leading_onto_a_platform() {
        let arena = crypt();
        assert_eq!(arena.ramps.len(), 4);
        let platforms: Vec<_> = arena
            .boxes
            .iter()
            .filter(|b| {
                (b.max[1] - 0.9).abs() < 1e-3
                    && b.max[0] - b.min[0] > 3.9
                    && b.max[2] - b.min[2] > 3.9
            })
            .collect();
        assert_eq!(platforms.len(), 4);
        for r in &arena.ramps {
            // The high end's face meets a platform's near face at its top height.
            let meets = platforms.iter().any(|p| {
                let face = match r.rise {
                    Rise::PosX => (r.max[0] - p.min[0]).abs(),
                    Rise::NegX => (r.min[0] - p.max[0]).abs(),
                    Rise::PosZ => (r.max[2] - p.min[2]).abs(),
                    Rise::NegZ => (r.min[2] - p.max[2]).abs(),
                };
                face < 0.05 && (r.max[1] - p.max[1]).abs() < 1e-3
            });
            assert!(meets, "{r:?} leads onto no platform");
            // No other box intrudes on the ramp by more than 5 cm.
            for b in &arena.boxes {
                if platforms.contains(&b) {
                    continue;
                }
                let depth = (0..3)
                    .step_by(2)
                    .map(|i| r.max[i].min(b.max[i]) - r.min[i].max(b.min[i]));
                assert!(
                    depth.into_iter().any(|d| d <= 0.05),
                    "{b:?} intrudes on {r:?}"
                );
            }
        }
        // Point-symmetric: each ramp has a mirror with the opposite rise.
        for r in &arena.ramps {
            let flipped = match r.rise {
                Rise::PosX => Rise::NegX,
                Rise::NegX => Rise::PosX,
                Rise::PosZ => Rise::NegZ,
                Rise::NegZ => Rise::PosZ,
            };
            let mirrored = arena.ramps.iter().any(|o| {
                o.rise == flipped
                    && (o.min[0] + r.max[0]).abs() < 1e-3
                    && (o.min[2] + r.max[2]).abs() < 1e-3
                    && (o.max[1] - r.max[1]).abs() < 1e-3
            });
            assert!(mirrored, "{r:?} has no mirror");
        }
    }

    #[test]
    fn the_crypt_is_enclosed_higher_than_any_jump() {
        let boxes = crypt().boxes;
        let tall = |b: &&Aabb| b.min[1] <= 0.0 && b.max[1] >= 30.0;
        let walls: Vec<_> = boxes.iter().filter(tall).collect();
        assert!(walls
            .iter()
            .any(|b| b.min[2] == 28.0 && b.min[0] <= -20.0 && b.max[0] >= 20.0));
        assert!(walls
            .iter()
            .any(|b| b.max[2] == -28.0 && b.min[0] <= -20.0 && b.max[0] >= 20.0));
        assert!(walls
            .iter()
            .any(|b| b.min[0] == 20.0 && b.min[2] <= -28.0 && b.max[2] >= 28.0));
        assert!(walls
            .iter()
            .any(|b| b.max[0] == -20.0 && b.min[2] <= -28.0 && b.max[2] >= 28.0));
    }

    #[test]
    fn crypt_spawns_are_clear_and_see_each_other() {
        let boxes = crypt().boxes;
        for z in [-20.0, 20.0] {
            let b = Aabb::centred(
                [0.0, BODY_HEIGHT / 2.0, z],
                [2.0 * BODY_HALF, BODY_HEIGHT, 2.0 * BODY_HALF],
            );
            assert!(boxes
                .iter()
                .all(|bx| (0..3).any(|i| b.max[i] <= bx.min[i] || b.min[i] >= bx.max[i])));
        }
        assert!(boxes
            .iter()
            .all(|bx| !segment_hits([0.0, 1.7, -20.0], [0.0, 1.7, 20.0], bx)));
    }
}
