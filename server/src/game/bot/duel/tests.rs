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

/// Ticks until the first `fire`, feeding a still enemy at `them`; the
/// brain starts facing `yaw`.
fn first_shot(level: Difficulty, yaw: f32, them: [f32; 3], limit: u32) -> Option<u32> {
    let mut s = setup(open_arena(vec![]), PieceKind::Rook, 0);
    s.spawn_yaw = yaw;
    let mut brain = DuelBrain::new(s, level, 4);
    (0..limit).find(|_| {
        let f = brain.on_snapshot(
            &[
                body(ME, [0.0, 0.0, -10.0], 100, 30),
                body(ENEMY, them, 100, 0),
            ],
            &[],
        );
        f.fire
    })
}

// B4: no shot before the reaction time; Hard fires within a second.
#[test]
fn it_fires_only_after_its_reaction_time() {
    let ahead = [0.0, 0.0, 0.0]; // 10 m in front (yaw PI looks down +z)
    let easy = first_shot(Difficulty::Easy, std::f32::consts::PI, ahead, 600).expect("Easy fires");
    assert!(easy >= ticks(450), "Easy fired at {easy}");
    let hard = first_shot(Difficulty::Hard, std::f32::consts::PI, ahead, 60)
        .expect("Hard fires within 1 s");
    assert!(hard >= ticks(180), "Hard fired at {hard}");
}

// B5: turning is limited: Easy 180°/s, 3° per tick.
#[test]
fn turning_is_limited_by_the_level() {
    let mut s = setup(open_arena(vec![]), PieceKind::Rook, 0);
    s.spawn_yaw = 0.0; // looks down -z, away from the enemy
    let mut brain = DuelBrain::new(s, Difficulty::Easy, 5);
    let mut yaw = 0.0_f32;
    for _ in 0..120 {
        let f = brain.on_snapshot(
            &[
                body(ME, [0.0, 0.0, -10.0], 100, 30),
                body(ENEMY, [0.0, 0.0, 10.0], 100, 0),
            ],
            &[],
        );
        let step = (f.yaw - yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        assert!(
            step.abs().to_degrees() <= 3.0 + 1e-3,
            "turned {}°",
            step.to_degrees()
        );
        yaw = f.yaw;
    }
    // ...but it does come round.
    assert!((yaw.abs() - std::f32::consts::PI).abs() < 0.3, "{yaw}");
}

/// Whether a reload press comes within `ticks_` snapshots.
fn reloads(level: Difficulty, ammo: u32, seen: bool, ticks_: u32) -> bool {
    let wall = Aabb::centred([0.0, 2.0, 0.0], [30.0, 4.0, 0.5]);
    let arena = open_arena(if seen { vec![] } else { vec![wall] });
    let mut brain = DuelBrain::new(setup(arena, PieceKind::Rook, 0), level, 6);
    (0..ticks_).any(|_| {
        brain
            .on_snapshot(
                &[
                    body(ME, [0.0, 0.0, -10.0], 100, ammo),
                    body(ENEMY, [0.0, 0.0, 10.0], 100, 0),
                ],
                &[],
            )
            .reload
    })
}

// B7: an empty magazine reloads; Normal also tops up out of sight, Easy does not.
#[test]
fn it_reloads_empty_and_tops_up_out_of_sight() {
    let magazine = shared::weapons::stats(WeaponKind::AssaultRifle).magazine;
    let fifth = magazine / 5;
    for level in [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard] {
        assert!(reloads(level, 0, true, 12), "{level:?} empty");
    }
    assert!(reloads(Difficulty::Normal, fifth, false, 12));
    assert!(!reloads(Difficulty::Easy, fifth, false, 120));
    assert!(
        !reloads(Difficulty::Normal, fifth, true, 120),
        "not while it sees the enemy"
    );
}

// B8: Normal, hurt and seen, heads for a cover cell within 8 m.
#[test]
fn a_hurt_bot_takes_cover_nearby() {
    let arena = shared::arena::crucible();
    let start = arena.spawns[0];
    let mut s = setup(arena.clone(), PieceKind::Rook, 0);
    s.spawn_pos = start;
    let mut brain = DuelBrain::new(s, Difficulty::Normal, 7);
    // An enemy it sees: try the centre, else straight out from the spawn.
    let enemy = [
        [0.0, 0.0, 0.0],
        [start[0], 0.0, start[2] - 6.0],
        [start[0] + 6.0, 0.0, start[2]],
    ]
    .into_iter()
    .find(|e| sight::sees(&arena, start, *e))
    .expect("some visible spot");
    for _ in 0..13 {
        brain.on_snapshot(&[body(ME, start, 30, 20), body(ENEMY, enemy, 100, 0)], &[]);
    }
    let goal = brain.destination().expect("a path to cover");
    assert!(
        !sight::sees(&arena, goal, enemy),
        "{goal:?} is in sight of {enemy:?}"
    );
    let d = ((goal[0] - start[0]).powi(2) + (goal[2] - start[2]).powi(2)).sqrt();
    assert!(d <= 8.0 + 0.5, "cover {d} m away");
}

// It moves: unseen, it walks a path round the wall toward the enemy's spawn.
#[test]
fn an_unseen_enemy_is_sought() {
    // Outer walls, and a wall across the middle with a gap at x > 6.
    let walls = vec![
        Aabb::centred([0.0, 2.0, -15.0], [20.0, 4.0, 1.0]),
        Aabb::centred([0.0, 2.0, 15.0], [20.0, 4.0, 1.0]),
        Aabb::centred([-10.0, 2.0, 0.0], [1.0, 4.0, 30.0]),
        Aabb::centred([10.0, 2.0, 0.0], [1.0, 4.0, 30.0]),
        Aabb::centred([-2.0, 2.0, 0.0], [16.0, 4.0, 0.5]),
    ];
    let arena = open_arena(walls);
    let [mine, theirs] = arena.spawns;
    let mut brain = DuelBrain::new(setup(arena, PieceKind::Rook, 0), Difficulty::Normal, 8);
    let mut moved = false;
    for _ in 0..30 {
        let f = brain.on_snapshot(&[body(ME, mine, 100, 30), body(ENEMY, theirs, 100, 0)], &[]);
        moved |= f.move_x != 0.0 || f.move_z != 0.0;
    }
    assert!(!brain.sees_enemy());
    assert!(moved);
    let goal = brain.destination().expect("a path");
    assert!(
        (goal[0] - theirs[0]).abs() < 0.5 && (goal[2] - theirs[2]).abs() < 0.5,
        "{goal:?}"
    );
}

/// Whether `level` playing `piece`, hurt and in sight of a close enemy,
/// presses its trait within `n` snapshots.
fn uses_trait(level: Difficulty, piece: PieceKind, n: u32) -> bool {
    let mut brain = DuelBrain::new(setup(open_arena(vec![]), piece, 0), level, 9);
    (0..n).any(|_| {
        brain
            .on_snapshot(
                &[
                    body(ME, [0.0, 0.0, -10.0], 30, 20),
                    body(ENEMY, [0.0, 0.0, 0.0], 100, 0),
                ],
                &[],
            )
            .ability
    })
}

// B9
#[test]
fn traits_follow_the_level() {
    for piece in [
        PieceKind::Pawn,
        PieceKind::Knight,
        PieceKind::Bishop,
        PieceKind::Rook,
        PieceKind::Queen,
        PieceKind::King,
    ] {
        assert!(
            !uses_trait(Difficulty::Easy, piece, 300),
            "Easy used {piece:?}'s trait"
        );
    }
    assert!(uses_trait(Difficulty::Hard, PieceKind::Queen, 12));
}
