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
    /// The two **Spawn**s' feet positions, [White's, Black's] (plan map-pool D5).
    pub spawns: [[f32; 3]; 2],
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
        spawns: [[0.0, 0.0, -20.0], [0.0, 0.0, 20.0]],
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

/// The open arena (plan arena-pool D3): the crypt's room and perimeter
/// with a sparse interior and long sightlines. Generated like the crypt.
pub fn courtyard() -> Arena {
    serde_json::from_str(include_str!("../arenas/courtyard.json"))
        .expect("shared/arenas/courtyard.json is a valid arena")
}

/// Crucible (plan map-pool): 36 × 36 m, corner spawns, a corridor along
/// each spawn's side, a platform on each flank. Generated like the crypt.
pub fn crucible() -> Arena {
    serde_json::from_str(include_str!("../arenas/crucible.json"))
        .expect("shared/arenas/crucible.json is a valid arena")
}

/// Crossroads (plan map-pool): 36 × 36 m, north and south spawns behind a
/// divider with three doors, three lanes, an open centre band.
pub fn crossroads() -> Arena {
    serde_json::from_str(include_str!("../arenas/crossroads.json"))
        .expect("shared/arenas/crossroads.json is a valid arena")
}

/// Monolith (plan map-pool): 36 × 36 m, west and east spawn alcoves, a
/// central platform crowned by a statue with a ramp north and south.
pub fn monolith() -> Arena {
    serde_json::from_str(include_str!("../arenas/monolith.json"))
        .expect("shared/arenas/monolith.json is a valid arena")
}

/// Split (plan map-pool): 36 × 36 m, diagonal corner spawns, a raised
/// L-shaped deck with one ramp on each side, a walled core.
pub fn split() -> Arena {
    serde_json::from_str(include_str!("../arenas/split.json"))
        .expect("shared/arenas/split.json is a valid arena")
}

/// The arena pool (plans arena-pool D4, map-pool D1): the arenas a duel may
/// be fought in; the match draws one per duel. The crypt and the courtyard
/// are retired from it.
pub fn pool() -> Vec<Arena> {
    vec![crucible(), crossroads(), monolith(), split()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s1_the_pool_is_the_list_of_shipped_arenas() {
        // The client ships and prefetches the arenas in this list (plan
        // render-performance D5); it must be the pool the server picks from.
        let listed: Vec<String> =
            serde_json::from_str(include_str!("../../client/assets-src/arenas/pool.json")).unwrap();
        let pool: Vec<String> = pool().into_iter().map(|a| a.name).collect();
        assert_eq!(pool, listed);
    }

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

    const SPAWNS: &str = r#""spawns":[[0.0,0.0,-20.0],[0.0,0.0,20.0]]"#;

    #[test]
    fn an_arena_without_ramps_parses_and_ramps_round_trip() {
        let a: Arena =
            serde_json::from_str(&format!(r#"{{"name":"a",{SPAWNS},"boxes":[]}}"#)).unwrap();
        assert!(a.ramps.is_empty());
        let with = Arena {
            name: "b".into(),
            spawns: [[0.0, 0.0, -20.0], [0.0, 0.0, 20.0]],
            boxes: vec![],
            ramps: vec![test_ramp()],
        };
        let json = serde_json::to_string(&with).unwrap();
        assert!(json.contains(r#""rise":"neg_z""#), "{json}");
        assert_eq!(serde_json::from_str::<Arena>(&json).unwrap(), with);
    }

    // ---- spawns (plan map-pool D5, A3, A5) ----

    #[test]
    fn an_arena_without_spawns_does_not_parse() {
        assert!(serde_json::from_str::<Arena>(r#"{"name":"a","boxes":[]}"#).is_err());
        let a: Arena =
            serde_json::from_str(&format!(r#"{{"name":"a",{SPAWNS},"boxes":[]}}"#)).unwrap();
        assert_eq!(a.spawns, [[0.0, 0.0, -20.0], [0.0, 0.0, 20.0]]);
    }

    #[test]
    fn the_crypt_courtyard_and_placeholder_keep_their_spawns_at_z_minus_and_plus_20() {
        for arena in [crypt(), courtyard(), placeholder()] {
            assert_eq!(
                arena.spawns,
                [[0.0, 0.0, -20.0], [0.0, 0.0, 20.0]],
                "{}",
                arena.name
            );
        }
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

    /// Every arena built from the kit: the pool and the retired crypt and
    /// courtyard (plan map-pool D7).
    fn kit_arenas() -> Vec<Arena> {
        let mut all = pool();
        all.extend([crypt(), courtyard()]);
        all
    }

    /// The four maps of the map pool (plan map-pool).
    fn small_maps() -> Vec<Arena> {
        pool()
    }

    #[test]
    fn a4_each_new_map_is_a_36_by_36_m_room() {
        for arena in small_maps() {
            let r = room(&arena);
            assert_eq!(
                (r.west, r.east, r.south, r.north),
                (-18.0, 18.0, -18.0, 18.0),
                "{}",
                arena.name
            );
        }
    }

    /// The room inside an arena's invisible 30 m bounds (their inner faces).
    #[derive(Debug, Clone, Copy)]
    struct Room {
        west: f32,
        east: f32,
        south: f32,
        north: f32,
    }

    fn room(arena: &Arena) -> Room {
        let tall: Vec<_> = arena.boxes.iter().filter(|b| b.max[1] >= 30.0).collect();
        let most = |f: fn(&Aabb) -> f32| tall.iter().map(|b| f(b)).fold(f32::MIN, f32::max);
        let least = |f: fn(&Aabb) -> f32| tall.iter().map(|b| f(b)).fold(f32::MAX, f32::min);
        Room {
            west: least(|b| b.max[0]),
            east: most(|b| b.min[0]),
            south: least(|b| b.max[2]),
            north: most(|b| b.min[2]),
        }
    }

    /// A duelist's body standing at `feet`.
    fn body_at(feet: [f32; 3]) -> Aabb {
        Aabb::centred(
            [feet[0], feet[1] + BODY_HEIGHT / 2.0, feet[2]],
            [2.0 * BODY_HALF, BODY_HEIGHT, 2.0 * BODY_HALF],
        )
    }

    fn overlaps(a: &Aabb, b: &Aabb) -> bool {
        (0..3).all(|i| a.max[i] > b.min[i] && a.min[i] < b.max[i])
    }

    #[test]
    fn the_room_is_read_from_the_bounds() {
        let r = room(&crypt());
        assert_eq!(
            (r.west, r.east, r.south, r.north),
            (-20.0, 20.0, -28.0, 28.0)
        );
    }

    #[test]
    fn every_kit_arena_is_point_symmetric() {
        for arena in kit_arenas() {
            let near = |a: &Aabb, b: &Aabb| {
                (0..3).all(|i| {
                    (a.min[i] - b.min[i]).abs() < 1e-3 && (a.max[i] - b.max[i]).abs() < 1e-3
                })
            };
            for b in &arena.boxes {
                let mirrored = Aabb {
                    min: [-b.max[0], b.min[1], -b.max[2]],
                    max: [-b.min[0], b.max[1], -b.min[2]],
                };
                assert!(
                    arena.boxes.iter().any(|o| near(o, &mirrored)),
                    "{}: {b:?} has no mirror",
                    arena.name
                );
            }
        }
    }

    #[test]
    fn l1_the_crypt_has_two_ramps_and_two_platforms() {
        // Their flush joins, mirrors and clearance are checked for every
        // kit arena (every_ramp_of_a_kit_arena_…).
        let arena = crypt();
        assert_eq!(arena.ramps.len(), 2);
        assert_eq!(platforms(&arena).len(), 2);
    }

    #[test]
    fn every_ramp_of_a_kit_arena_meets_a_platform_flush_and_has_a_mirror() {
        for arena in kit_arenas() {
            let platforms = platforms(&arena);
            for r in &arena.ramps {
                // The high end's face meets a platform's near face flush, at
                // its top height: a ramp ending inside the platform leaves a
                // lip the body cannot step over (plan tick-60).
                let meets = platforms.iter().any(|p| {
                    let face = match r.rise {
                        Rise::PosX => (r.max[0] - p.min[0]).abs(),
                        Rise::NegX => (r.min[0] - p.max[0]).abs(),
                        Rise::PosZ => (r.max[2] - p.min[2]).abs(),
                        Rise::NegZ => (r.min[2] - p.max[2]).abs(),
                    };
                    face < 1e-3 && (r.max[1] - p.max[1]).abs() < 1e-3
                });
                assert!(meets, "{}: {r:?} leads onto no platform", arena.name);
                // No other box intrudes on the ramp by more than 5 cm.
                for b in arena.boxes.iter().filter(|b| !platforms.contains(b)) {
                    let mut depth = (0..3)
                        .step_by(2)
                        .map(|i| r.max[i].min(b.max[i]) - r.min[i].max(b.min[i]));
                    assert!(
                        depth.any(|d| d <= 0.05),
                        "{}: {b:?} intrudes on {r:?}",
                        arena.name
                    );
                }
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
                assert!(mirrored, "{}: {r:?} has no mirror", arena.name);
            }
        }
    }

    #[test]
    fn every_kit_arena_is_enclosed_higher_than_any_jump() {
        for arena in kit_arenas() {
            let r = room(&arena);
            let walls: Vec<_> = arena
                .boxes
                .iter()
                .filter(|b| b.min[1] <= 0.0 && b.max[1] >= 30.0)
                .collect();
            let spans_x = |b: &&&Aabb| b.min[0] <= r.west && b.max[0] >= r.east;
            let spans_z = |b: &&&Aabb| b.min[2] <= r.south && b.max[2] >= r.north;
            let n = &arena.name;
            assert!(
                walls.iter().filter(spans_x).any(|b| b.min[2] == r.north),
                "{n}"
            );
            assert!(
                walls.iter().filter(spans_x).any(|b| b.max[2] == r.south),
                "{n}"
            );
            assert!(
                walls.iter().filter(spans_z).any(|b| b.min[0] == r.east),
                "{n}"
            );
            assert!(
                walls.iter().filter(spans_z).any(|b| b.max[0] == r.west),
                "{n}"
            );
        }
    }

    #[test]
    fn every_kit_arenas_spawns_are_clear_mirrored_and_at_least_8_m_apart() {
        for arena in kit_arenas() {
            let [a, b] = arena.spawns;
            let n = &arena.name;
            assert_eq!([a[0], a[1], a[2]], [-b[0] + 0.0, b[1], -b[2] + 0.0], "{n}");
            assert!(
                ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt() >= 8.0,
                "{n}"
            );
            for s in arena.spawns {
                assert_eq!(s[1], 0.0, "{n}: a spawn stands on the floor");
                let body = body_at(s);
                for bx in &arena.boxes {
                    assert!(!overlaps(&body, bx), "{n}: {bx:?} covers the spawn {s:?}");
                }
            }
        }
    }

    #[test]
    fn the_crypts_and_the_courtyards_spawns_see_each_other() {
        for arena in [crypt(), courtyard()] {
            let [a, b] = arena.spawns;
            let eye = |p: [f32; 3]| [p[0], 1.7, p[2]];
            assert!(arena
                .boxes
                .iter()
                .all(|bx| !segment_hits(eye(a), eye(b), bx)));
        }
    }

    // ---- the designed layout (plan crypt-layout L2-L5) ----

    /// An arena's raised platforms: 0.9 m tall, at least 3.9 m square.
    fn platforms(arena: &Arena) -> Vec<Aabb> {
        arena
            .boxes
            .iter()
            .filter(|b| {
                (b.max[1] - 0.9).abs() < 1e-3
                    && b.max[0] - b.min[0] > 3.9
                    && b.max[2] - b.min[2] > 3.9
            })
            .copied()
            .collect()
    }

    /// Interior boxes: not the invisible bounds, not the perimeter (touching the room edge within 0.5 m).
    /// Limit: an interior piece reaching within 0.5 m of the room edge would count as perimeter.
    fn interior(arena: &Arena) -> Vec<Aabb> {
        interior_at_least(arena, 15)
    }

    /// As `interior`, with a sanity floor on how many pieces the layout holds.
    fn interior_at_least(arena: &Arena, floor: usize) -> Vec<Aabb> {
        let r = room(arena);
        let inner: Vec<_> = arena
            .boxes
            .iter()
            .filter(|b| b.max[1] < 30.0 && !perimeter(r, b))
            .copied()
            .collect();
        assert!(
            inner.len() >= floor,
            "the interior should hold the layout's pieces"
        );
        inner
    }

    fn perimeter(r: Room, b: &Aabb) -> bool {
        b.max[0] >= r.east - 0.5
            || b.min[0] <= r.west + 0.5
            || b.max[2] >= r.north - 0.5
            || b.min[2] <= r.south + 0.5
    }

    #[test]
    fn l2_fence_walls_split_the_lanes_with_the_centre_and_spawn_ends_open() {
        let boxes = interior(&crypt());
        for x in [7.5, -7.5_f32] {
            let walls: Vec<_> = boxes
                .iter()
                .filter(|b| {
                    let cx = (b.min[0] + b.max[0]) / 2.0;
                    (cx - x).abs() <= 0.3 && b.max[1] >= 3.0
                })
                .collect();
            for half in [1.0_f32, -1.0] {
                // One continuous wall per half, from |z| 8.5 to 17.2.
                let mut side: Vec<_> = walls.iter().filter(|b| b.min[2] * half > 0.0).collect();
                side.sort_by(|a, b| a.min[2].total_cmp(&b.min[2]));
                assert_eq!(side.len(), 2, "x {x}, half {half}");
                assert!(
                    side[1].min[2] <= side[0].max[2] + 0.05,
                    "a gap in the wall at x {x}"
                );
                let (near, far) = if half > 0.0 {
                    (side[0].min[2], side[1].max[2])
                } else {
                    (-side[1].max[2], -side[0].min[2])
                };
                assert!((8.0..9.0).contains(&near), "centre opening edge {near}");
                assert!((16.5..17.5).contains(&far), "spawn-end opening edge {far}");
            }
        }
    }

    #[test]
    fn l3_a_small_court_of_tall_cover_holds_the_centre() {
        let court = interior(&crypt())
            .iter()
            .filter(|b| {
                let (cx, cz) = ((b.min[0] + b.max[0]) / 2.0, (b.min[2] + b.max[2]) / 2.0);
                cx.abs() <= 5.0 && cz.abs() <= 5.0 && b.max[1] >= 2.3
            })
            .count();
        assert_eq!(court, 4, "two rook statues and two pillars");
    }

    #[test]
    fn the_interior_stays_simple() {
        let n = interior(&crypt()).len() + crypt().ramps.len();
        assert!(n <= 30, "{n} interior pieces: keep the crypt uncluttered");
    }

    #[test]
    fn l4_each_long_wall_keeps_a_clear_run_for_the_rook() {
        for b in interior(&crypt()) {
            for (x0, x1) in [(16.5, 19.5), (-19.5, -16.5)] {
                let intrudes =
                    b.max[0] > x0 && b.min[0] < x1 && b.max[2] > -24.0 && b.min[2] < 24.0;
                assert!(!intrudes, "{b:?} blocks the run x {x0}..{x1}");
            }
        }
    }

    #[test]
    fn every_open_floor_cell_of_a_kit_arena_is_reachable_from_both_spawns() {
        for arena in kit_arenas() {
            let boxes = &arena.boxes;
            let r = room(&arena);
            const STEP: f32 = 0.25;
            // The room, sampled every STEP including both edges.
            let (nx, nz) = (
                ((r.east - r.west) / STEP).round() as usize + 1,
                ((r.north - r.south) / STEP).round() as usize + 1,
            );
            let at =
                |i: usize, j: usize| [r.west + i as f32 * STEP, 0.0, r.south + j as f32 * STEP];
            let free = |p: [f32; 3]| {
                let body = Aabb::centred(
                    [p[0], BODY_HEIGHT / 2.0, p[2]],
                    [2.0 * BODY_HALF, BODY_HEIGHT, 2.0 * BODY_HALF],
                );
                boxes
                    .iter()
                    .all(|b| (0..3).any(|k| body.max[k] <= b.min[k] || body.min[k] >= b.max[k]))
            };
            let open: Vec<Vec<bool>> = (0..nx)
                .map(|i| (0..nz).map(|j| free(at(i, j))).collect())
                .collect();
            let cell = |x: f32, z: f32| {
                (
                    ((x - r.west) / STEP).round() as usize,
                    ((z - r.south) / STEP).round() as usize,
                )
            };
            let [white, black] = arena.spawns;
            let (si, sj) = cell(white[0], white[2]);
            assert!(
                open[si][sj],
                "{}: White's spawn cell is blocked",
                arena.name
            );
            let mut seen = vec![vec![false; nz]; nx];
            let mut stack = vec![(si, sj)];
            seen[si][sj] = true;
            while let Some((i, j)) = stack.pop() {
                for (di, dj) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                    let (a, b) = (i as i32 + di, j as i32 + dj);
                    if a < 0 || b < 0 || a >= nx as i32 || b >= nz as i32 {
                        continue;
                    }
                    let (a, b) = (a as usize, b as usize);
                    if open[a][b] && !seen[a][b] {
                        seen[a][b] = true;
                        stack.push((a, b));
                    }
                }
            }
            let (bi, bj) = cell(black[0], black[2]);
            assert!(
                seen[bi][bj],
                "{}: Black's spawn is unreachable from White's",
                arena.name
            );
            for i in 0..nx {
                for j in 0..nz {
                    assert!(
                        !open[i][j] || seen[i][j],
                        "{}: a sealed pocket at {:?}",
                        arena.name,
                        at(i, j)
                    );
                }
            }
        }
    }

    #[test]
    fn no_kit_arena_has_slivers_between_pieces() {
        for arena in kit_arenas() {
            let r = room(&arena);
            let boxes: Vec<_> = arena
                .boxes
                .into_iter()
                .filter(|b| b.max[1] < 30.0)
                .collect();
            for (n, a) in boxes.iter().enumerate() {
                for b in &boxes[n + 1..] {
                    if perimeter(r, a) && perimeter(r, b) {
                        continue;
                    }
                    for (along, across) in [(0, 2), (2, 0)] {
                        let overlap =
                            a.max[across].min(b.max[across]) - a.min[across].max(b.min[across]);
                        if overlap <= 0.0 {
                            continue;
                        }
                        let gap = (b.min[along] - a.max[along]).max(a.min[along] - b.max[along]);
                        if !(gap > 0.05 && gap < 0.8) {
                            continue;
                        }
                        // The slot between them, on the floor plan. A third box filling it (the middle piece of
                        // an overlapping run of kit pieces, plan map-pool) leaves no sliver.
                        let (lo, hi) = if b.min[along] >= a.max[along] {
                            (a.max[along], b.min[along])
                        } else {
                            (b.max[along], a.min[along])
                        };
                        let (c0, c1) = (
                            a.min[across].max(b.min[across]),
                            a.max[across].min(b.max[across]),
                        );
                        let filled = boxes.iter().any(|o| {
                            o != a
                                && o != b
                                && o.min[1] <= 0.0
                                && o.min[along] <= lo
                                && o.max[along] >= hi
                                && o.min[across] <= c0
                                && o.max[across] >= c1
                        });
                        assert!(
                            filled,
                            "{}: a {gap} m sliver between {a:?} and {b:?}",
                            arena.name
                        );
                    }
                }
            }
        }
    }

    // ---- the pool (plan map-pool A1) and the courtyard (plan arena-pool C1-C3) ----

    #[test]
    fn a1_the_pool_holds_the_four_new_maps() {
        let names: Vec<_> = pool().into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["crucible", "crossroads", "monolith", "split"]);
    }

    #[test]
    fn c1_the_courtyard_stays_open() {
        let arena = courtyard();
        let n = interior_at_least(&arena, 10).len() + arena.ramps.len();
        assert!(
            n <= 20,
            "{n} interior pieces: the courtyard is the open map"
        );
    }

    #[test]
    fn c2_the_courtyard_keeps_two_48_m_sightlines() {
        let boxes = courtyard().boxes;
        for x in [9.0_f32, -9.0] {
            for dx in [-0.1, 0.0, 0.1] {
                let (a, b) = ([x + dx, 1.7, -24.0], [x + dx, 1.7, 24.0]);
                for bx in &boxes {
                    assert!(!segment_hits(a, b, bx), "{bx:?} blocks the lane x {x}");
                }
            }
        }
    }

    #[test]
    fn c3_the_courtyard_has_two_ramps_onto_two_platforms() {
        let arena = courtyard();
        assert_eq!(arena.ramps.len(), 2);
        assert_eq!(platforms(&arena).len(), 2);
    }
}
