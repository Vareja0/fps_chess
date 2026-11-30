//! The duel brain through its seam: setups and snapshots in, frames out
//! (plan bot B3, B6, B10).

use super::*;
use shared::{
    arena::Aabb,
    movement::AbilityState,
    pose::Pose,
    protocol::{EntityKind, EntityState, ShotEvent, WeaponView},
    weapons::WeaponKind,
};

pub const ME: NetId = 1;
pub const ENEMY: NetId = 2;

pub fn open_arena(boxes: Vec<Aabb>) -> Arena {
    Arena {
        name: "test".into(),
        spawns: [[0.0, 0.0, -10.0], [0.0, 0.0, 10.0]],
        boxes,
        ramps: vec![],
    }
}

pub fn setup(arena: Arena, piece: PieceKind, countdown_ms: u64) -> DuelSetup {
    let weapon = shared::weapons::weapon_for(piece);
    let stats = shared::weapons::stats(weapon);
    DuelSetup {
        spawn_pos: arena.spawns[0],
        spawn_yaw: std::f32::consts::PI,
        arena,
        me: ME,
        piece,
        weapon: WeaponView {
            kind: weapon,
            interval_ticks: stats.interval_ticks,
            magazine: stats.magazine,
            reload_ticks: stats.reload_ticks,
        },
        countdown_ms,
    }
}

pub fn body(id: NetId, pos: [f32; 3], health: u32, ammo: u32) -> EntityState {
    EntityState {
        id,
        kind: EntityKind::Player {
            name: format!("p{id}"),
            health,
            ammo,
            reloading: false,
        },
        pos,
        vel: [0.0; 3],
        on_ground: true,
        ability: AbilityState::default(),
        yaw: 0.0,
        pose: Pose::default(),
    }
}

pub fn shot_from(shooter: NetId, feet: [f32; 3]) -> ShotEvent {
    ShotEvent {
        shooter,
        origin: [feet[0], feet[1] + 1.7, feet[2]],
        dir: [0.0, 0.0, -1.0],
        hit: None,
        damage: 0,
        length: 5.0,
    }
}

// B3: unseen, the enemy's shot tells where they are; its own shots do not.
#[test]
fn an_unseen_enemys_shot_is_heard() {
    let wall = Aabb::centred([0.0, 2.0, 0.0], [30.0, 4.0, 0.5]);
    let mut brain = DuelBrain::new(
        setup(open_arena(vec![wall]), PieceKind::Rook, 0),
        Difficulty::Normal,
        1,
    );
    let me = body(ME, [0.0, 0.0, -10.0], 100, 30);
    let them = body(ENEMY, [5.0, 0.0, 10.0], 100, 0);
    brain.on_snapshot(&[me.clone(), them.clone()], &[]);
    assert!(!brain.sees_enemy());
    assert_eq!(brain.last_known(), None);
    brain.on_snapshot(
        &[me.clone(), them.clone()],
        &[shot_from(ME, [0.0, 0.0, -10.0])],
    );
    assert_eq!(brain.last_known(), None);
    brain.on_snapshot(&[me, them], &[shot_from(ENEMY, [5.0, 0.0, 10.0])]);
    let heard = brain.last_known().unwrap();
    assert!(
        (heard[0] - 5.0).abs() < 1e-4 && heard[1].abs() < 1e-4 && (heard[2] - 10.0).abs() < 1e-4
    );
}

// B6: during the countdown it only aims.
#[test]
fn the_countdown_only_aims() {
    for level in [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard] {
        let mut brain = DuelBrain::new(setup(open_arena(vec![]), PieceKind::Queen, 3000), level, 2);
        let me = body(ME, [0.0, 0.0, -10.0], 100, 30);
        let them = body(ENEMY, [0.0, 0.0, 10.0], 100, 0);
        for _ in 0..ticks(3000) {
            let f = brain.on_snapshot(&[me.clone(), them.clone()], &[]);
            assert_eq!(
                (f.move_x, f.move_z, f.fire, f.jump, f.ability),
                (0.0, 0.0, false, false, false),
                "{level:?}"
            );
        }
    }
}

// B10 (press frames): reload and jump are never held two frames in a row.
#[test]
fn presses_last_one_frame() {
    for level in [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard] {
        let mut brain = DuelBrain::new(setup(open_arena(vec![]), PieceKind::Knight, 0), level, 3);
        let mut last = InputFrame::neutral(0, 0.0, 0.0);
        for i in 0..600 {
            let ammo = if i % 120 < 60 { 0 } else { 5 };
            let me = body(ME, [0.0, 0.0, -10.0], 100, ammo);
            let them = body(ENEMY, [(i as f32 * 0.05).sin() * 6.0, 0.0, 6.0], 100, 0);
            let f = brain.on_snapshot(&[me, them], &[]);
            assert!(!(f.reload && last.reload), "{level:?} reload held at {i}");
            assert!(!(f.jump && last.jump), "{level:?} jump held at {i}");
            last = f;
        }
    }
}
