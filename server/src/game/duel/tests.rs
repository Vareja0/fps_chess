//! The duel through its interface, synchronously: time is passed in, no
//! tokio task, no channels.

use super::*;
use shared::{chess::PieceKind, protocol::DuelEndReason};
use std::f32::consts::PI;

fn piece(color: Color, kind: PieceKind) -> Piece {
    Piece { color, kind }
}

/// White pawn takes black pawn; white = alice (net id 1, ack 0), black = bob (2, 0).
fn start(now: Instant) -> Duel {
    start_with(now, PieceKind::Pawn, [0, 0])
}

fn start_with(now: Instant, attacker: PieceKind, acks: [u32; 2]) -> Duel {
    Duel::start(
        piece(Color::White, attacker),
        piece(Color::Black, PieceKind::Pawn),
        [
            Entrant {
                side: Color::White,
                name: "alice".into(),
                net_id: 1,
                ack: acks[0],
            },
            Entrant {
                side: Color::Black,
                name: "bob".into(),
                net_id: 2,
                ack: acks[1],
            },
        ],
        now,
    )
}

fn frame(seq: u32, move_z: f32, yaw: f32, fire: bool) -> InputFrame {
    InputFrame {
        seq,
        move_x: 0.0,
        move_z,
        yaw,
        pitch: -(0.7_f32 / 40.0).atan(), // at the other spawn's chest
        fire,
        reload: false,
        jump: false,
        ability: false,
        view_tick: 0,
    }
}

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

fn snapshot(t: Tick) -> (Vec<EntityState>, Vec<ShotEvent>) {
    match t {
        Tick::Snapshot { entities, shots } => (entities, shots),
        Tick::Over(o) => panic!("duel ended: {o:?}"),
    }
}

fn pos_of(entities: &[EntityState], id: u64) -> [f32; 3] {
    entities.iter().find(|e| e.id == id).expect("entity").pos
}

#[test]
fn a_duel_starts_running_with_each_side_at_its_spawn() {
    let t0 = Instant::now();
    let duel = start(t0);
    assert!(duel.ticking());
    assert_eq!(duel.deadline(), Some(t0 + DUEL_TIME_LIMIT));
    let white = duel.view(Color::White, t0);
    assert_eq!(white.attacker, piece(Color::White, PieceKind::Pawn));
    assert_eq!(white.entity_id, 1);
    assert_eq!((white.spawn_pos, white.spawn_yaw), ([0.0, 0.0, -20.0], PI));
    assert_eq!(white.time_left, DUEL_TIME_LIMIT);
    assert_eq!(white.waiting, None);
    let black = duel.view(Color::Black, t0);
    assert_eq!((black.entity_id, black.spawn_pos), (2, [0.0, 0.0, 20.0]));
}

#[test]
fn nothing_is_due_before_the_time_limit_and_a_timeout_goes_to_the_defender() {
    let t0 = Instant::now();
    let duel = start(t0);
    assert_eq!(duel.due(t0 + secs(59)), None);
    match duel.due(t0 + DUEL_TIME_LIMIT) {
        Some(Due::Over(o)) => {
            assert_eq!(
                (o.winner, o.reason),
                (DuelRole::Defender, DuelEndReason::Timeout)
            )
        }
        other => panic!("expected a timeout, got {other:?}"),
    }
}

#[test]
fn a_duelist_who_goes_away_pauses_the_duel() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    assert!(duel.away(Color::White, t0 + secs(10)));
    assert!(!duel.away(Color::White, t0 + secs(11)), "already away");
    assert!(duel.is_away(Color::White));
    assert!(!duel.ticking());
    let view = duel.view(Color::Black, t0 + secs(12));
    assert_eq!(view.time_left, secs(50), "frozen");
    assert_eq!(view.waiting, Some((Color::White, secs(13))));
    assert_eq!(duel.deadline(), Some(t0 + secs(25)), "white's grace");
}

#[test]
fn a_duelist_who_does_not_return_abandons_the_duel() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    duel.away(Color::White, t0 + secs(10));
    assert_eq!(duel.due(t0 + secs(24)), None);
    match duel.due(t0 + secs(25)) {
        Some(Due::Abandoned { side, outcome }) => {
            assert_eq!(side, Color::White);
            assert_eq!(
                (outcome.winner, outcome.reason),
                (DuelRole::Defender, DuelEndReason::Abandoned)
            );
        }
        other => panic!("expected abandoned, got {other:?}"),
    }
}

#[test]
fn coming_back_resumes_the_time_limit_where_it_stopped() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    duel.away(Color::White, t0 + secs(10));
    duel.back(Color::White, t0 + secs(15));
    assert!(duel.ticking());
    assert_eq!(duel.deadline(), Some(t0 + secs(65)));
    assert!(matches!(duel.due(t0 + secs(65)), Some(Due::Over(_))));
}

#[test]
fn the_grace_period_is_a_budget_for_the_whole_duel() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    duel.away(Color::White, t0);
    duel.back(Color::White, t0 + secs(10));
    duel.away(Color::White, t0 + secs(20));
    assert_eq!(
        duel.view(Color::Black, t0 + secs(20)).waiting,
        Some((Color::White, secs(5)))
    );
    assert_eq!(duel.deadline(), Some(t0 + secs(25)));
}

#[test]
fn taking_over_a_present_seat_uses_no_grace() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    duel.back(Color::White, t0 + secs(5)); // new session, old one still seated
    assert!(duel.ticking());
    duel.away(Color::White, t0 + secs(6));
    assert_eq!(
        duel.view(Color::Black, t0 + secs(6)).waiting,
        Some((Color::White, GRACE_PERIOD))
    );
}

#[test]
fn when_both_are_away_the_first_expiry_deserts_the_duel() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    duel.away(Color::White, t0);
    duel.away(Color::Black, t0 + secs(10));
    assert_eq!(duel.deadline(), Some(t0 + GRACE_PERIOD));
    assert_eq!(duel.due(t0 + GRACE_PERIOD), Some(Due::Deserted));
}

#[test]
fn while_a_duelist_is_away_only_its_grace_can_run_out() {
    // The time limit is frozen during a pause, so it can never race a grace
    // expiry: at the instant the old time limit would have ended, the
    // absent duelist abandons.
    let t0 = Instant::now();
    let mut duel = start(t0);
    duel.away(Color::White, t0);
    duel.back(Color::White, t0); // no grace used, time limit untouched
    duel.away(Color::White, t0 + secs(45)); // time left 15 s, grace 15 s
    duel.back(Color::Black, t0 + secs(45)); // black takes over: still paused by white
    match duel.due(t0 + secs(60)) {
        Some(Due::Abandoned { side, .. }) => assert_eq!(side, Color::White),
        other => panic!("expected white to abandon, got {other:?}"),
    }
}

#[test]
fn at_most_32_inputs_wait_and_the_budget_applies_8_then_one_per_tick() {
    // Plan input-budget B1: seqs 33..=40 are dropped by the queue cap at once.
    let t0 = Instant::now();
    let mut duel = start(t0);
    for seq in 1..=40 {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    snapshot(duel.tick(1));
    assert_eq!(duel.ack(Color::White), 8, "a full budget applies 8");
    snapshot(duel.tick(2));
    assert_eq!(duel.ack(Color::White), 9, "then one per tick");
    for tick in 3..=25 {
        snapshot(duel.tick(tick));
    }
    assert_eq!(duel.ack(Color::White), 32);
    snapshot(duel.tick(26));
    assert_eq!(duel.ack(Color::White), 32, "later inputs were dropped");
}

#[test]
fn each_empty_tick_banks_one_frame_up_to_8() {
    // B4: spend the budget, idle 3 ticks: the next tick applies 4 (3 banked + its own).
    let mut duel = start(Instant::now());
    for seq in 1..=8 {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    snapshot(duel.tick(1));
    for tick in 2..=4 {
        snapshot(duel.tick(tick));
    }
    for seq in 9..=20 {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    snapshot(duel.tick(5));
    assert_eq!(duel.ack(Color::White), 12, "3 banked + 1");
    // After 10 empty ticks the bank is capped: 8 apply at once, a 9th waits.
    let mut duel = start(Instant::now());
    for tick in 1..=10 {
        snapshot(duel.tick(tick));
    }
    for seq in 1..=9 {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    snapshot(duel.tick(11));
    assert_eq!(duel.ack(Color::White), 8);
    snapshot(duel.tick(12));
    assert_eq!(duel.ack(Color::White), 9);
}

#[test]
fn a_takeover_of_a_present_seat_refills_its_budget() {
    // Plan D3: `back` on a present seat (a takeover) refills it too.
    let t0 = Instant::now();
    let mut duel = start(t0);
    for seq in 1..=8 {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    snapshot(duel.tick(1));
    duel.back(Color::White, t0);
    for seq in 1..=8 {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    snapshot(duel.tick(2));
    assert_eq!(duel.ack(Color::White), 8);
}

#[test]
fn a_non_finite_frame_spends_the_budget_like_any_frame() {
    // Plan D2: 8 broken frames use the whole bank; the 9th waits a tick.
    let mut duel = start(Instant::now());
    for seq in 1..=9 {
        duel.input(Color::White, frame(seq, f32::NAN, PI, false));
    }
    snapshot(duel.tick(1));
    assert_eq!(duel.ack(Color::White), 8);
}

#[test]
fn frames_over_the_budget_are_applied_on_later_ticks() {
    // B5: 12 queued, 8 on tick 1, then 9, 10, 11, 12.
    let mut duel = start(Instant::now());
    for seq in 1..=12 {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    snapshot(duel.tick(1));
    assert_eq!(duel.ack(Color::White), 8);
    for tick in 2..=5u32 {
        snapshot(duel.tick(u64::from(tick)));
        assert_eq!(duel.ack(Color::White), 7 + tick);
    }
}

/// White's z after `ticks` ticks of `per_tick` forward frames each.
fn z_after_flooding(per_tick: u32, ticks: u32) -> f32 {
    let mut duel = start(Instant::now());
    let mut seq = 0;
    let mut z = -20.0;
    for tick in 1..=ticks {
        for _ in 0..per_tick {
            seq += 1;
            duel.input(Color::White, frame(seq, 1.0, PI, false));
        }
        let (entities, _) = snapshot(duel.tick(u64::from(tick)));
        z = pos_of(&entities, 1)[2];
    }
    z
}

#[test]
fn flooding_frames_does_not_move_a_duelist_faster_than_the_tick_rate() {
    // B2: 4 frames per tick for 30 ticks apply at most 8 + 29 = 37 steps.
    let flooded = z_after_flooding(4, 30);
    assert!(
        flooded <= z_after_flooding(1, 37) + 1e-4,
        "flooded z {flooded}"
    );
    assert!(
        flooded >= z_after_flooding(1, 30) - 1e-4,
        "flooded z {flooded}"
    );
}

#[test]
fn flooding_frames_does_not_recharge_a_trait_faster() {
    // B3: a queen sending 4 frames per tick, Shift on during odd ticks, for 120
    // ticks gets at most 127 steps, so at most 2 dashes (90-step cooldown).
    // The lower bound stays 1: which frames survive the queue cap decides
    // whether the second press lands.
    let mut duel = start_with(Instant::now(), PieceKind::Queen, [0, 0]);
    let mut seq = 0;
    let mut before = 0;
    let mut starts = 0;
    for tick in 1..=120u32 {
        for _ in 0..4 {
            seq += 1;
            duel.input(Color::White, press(seq, tick % 2 == 1));
        }
        let (entities, _) = snapshot(duel.tick(u64::from(tick)));
        let cooldown = body(&entities, 1).ability.cooldown;
        if cooldown > before {
            starts += 1;
        }
        before = cooldown;
    }
    assert!((1..=2).contains(&starts), "dash starts: {starts}");
}

#[test]
fn a_returning_seat_gets_a_full_budget_and_the_other_keeps_its_own() {
    // B6.
    let t0 = Instant::now();
    let mut duel = start(t0);
    for seq in 1..=8 {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
        duel.input(Color::Black, frame(seq, 0.0, 0.0, false));
    }
    snapshot(duel.tick(1));
    assert_eq!(duel.ack(Color::Black), 8);
    duel.away(Color::White, t0);
    duel.back(Color::White, t0 + secs(1));
    for seq in 1..=8 {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    duel.input(Color::Black, frame(9, 0.0, 0.0, false));
    duel.input(Color::Black, frame(10, 0.0, 0.0, false));
    snapshot(duel.tick(2));
    assert_eq!(
        duel.ack(Color::White),
        8,
        "the returning seat's budget is full"
    );
    assert_eq!(
        duel.ack(Color::Black),
        9,
        "the other seat's budget grew by one"
    );
}

#[test]
fn a_fire_on_an_earlier_frame_of_a_tick_still_fires() {
    // Plan per-frame-fire C7: 8 frames apply on tick 1, only frame 3 fires.
    let mut duel = start(Instant::now());
    for seq in 1..=8 {
        duel.input(Color::White, frame(seq, 0.0, PI, seq == 3));
    }
    let (_, shots) = snapshot(duel.tick(1));
    assert_eq!(shots.len(), 1);
    assert_eq!(shots[0].shooter, 1);
    assert_eq!(shots[0].origin, [0.0, 1.7, -20.0]);
}

#[test]
fn a_non_finite_frame_never_fires_but_still_steps_the_weapon() {
    // Pistol, interval 12: frame 1 pulls; frames 2..=12 are broken (NaN yaw)
    // with fire held; frame 13 pulls only if the broken frames counted.
    let mut duel = start(Instant::now());
    let mut pulls = Vec::new();
    for seq in 1..=13u32 {
        let mut f = frame(seq, 0.0, PI, true);
        if (2..=12).contains(&seq) {
            f.yaw = f32::NAN;
        }
        duel.input(Color::White, f);
        let (_, shots) = snapshot(duel.tick(u64::from(seq)));
        if !shots.is_empty() {
            pulls.push(seq);
        }
    }
    assert_eq!(pulls, vec![1, 13]);
}

#[test]
fn a_pull_starts_where_its_frame_left_the_shooter() {
    // White walks on frames 1 and 2 (one tick) and fires on frame 1: the
    // shot starts over its feet after frame 1, not after frame 2.
    let after = |frames: u32| {
        let mut duel = start(Instant::now());
        for seq in 1..=frames {
            duel.input(Color::White, frame(seq, 1.0, PI, seq == 1));
        }
        snapshot(duel.tick(1))
    };
    let (one, _) = after(1);
    let (two, shots) = after(2);
    let (z1, z2) = (pos_of(&one, 1)[2], pos_of(&two, 1)[2]);
    assert!(z2 > z1, "frame 2 moved on");
    assert_eq!(shots.len(), 1);
    assert!(
        (shots[0].origin[2] - z1).abs() < 1e-6,
        "{:?}",
        shots[0].origin
    );
}

#[test]
fn a_fire_frame_over_the_budget_fires_on_a_later_tick() {
    // B7: frame 9 is applied, and fires, on tick 2.
    let mut duel = start(Instant::now());
    for seq in 1..=8 {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    duel.input(
        Color::White,
        InputFrame {
            view_tick: 2,
            ..frame(9, 0.0, PI, true)
        },
    );
    let (_, shots) = snapshot(duel.tick(1));
    assert!(shots.is_empty(), "frame 9 waits");
    let (_, shots) = snapshot(duel.tick(2));
    assert_eq!(shots.len(), 1);
    assert_eq!(shots[0].shooter, 1);
}

#[test]
fn inputs_move_their_duelist_and_are_acknowledged() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    duel.input(Color::White, frame(1, 1.0, PI, false));
    let (entities, _) = snapshot(duel.tick(1));
    assert!(pos_of(&entities, 1)[2] > -20.0, "white moved towards +z");
    assert_eq!(pos_of(&entities, 2), [0.0, 0.0, 20.0]);
    assert_eq!(duel.ack(Color::White), 1);
}

#[test]
fn stale_inputs_and_inputs_while_paused_are_dropped() {
    let t0 = Instant::now();
    let mut duel = start_with(t0, PieceKind::Pawn, [5, 0]);
    duel.input(Color::White, frame(3, 1.0, PI, false)); // already acked
    let (entities, _) = snapshot(duel.tick(1));
    assert_eq!(pos_of(&entities, 1), [0.0, 0.0, -20.0]);
    duel.away(Color::Black, t0);
    duel.input(Color::White, frame(6, 1.0, PI, false)); // paused
    duel.back(Color::Black, t0 + secs(1));
    let (entities, _) = snapshot(duel.tick(2));
    assert_eq!(pos_of(&entities, 1), [0.0, 0.0, -20.0]);
    assert_eq!(duel.ack(Color::White), 5);
}

#[test]
fn a_rejoined_seat_counts_inputs_from_one_again() {
    let t0 = Instant::now();
    let mut duel = start_with(t0, PieceKind::Pawn, [9, 0]);
    duel.away(Color::White, t0);
    duel.back(Color::White, t0 + secs(1));
    assert_eq!(duel.ack(Color::White), 0);
    duel.input(Color::White, frame(1, 1.0, PI, false));
    snapshot(duel.tick(1));
    assert_eq!(duel.ack(Color::White), 1);
}

#[test]
fn shots_are_reported_by_net_id_and_a_kill_ends_the_duel() {
    let t0 = Instant::now();
    let mut duel = start_with(t0, PieceKind::Queen, [0, 0]);
    // The queen walks up to about 5 m, then fires at the chest.
    for seq in 1..=130 {
        duel.input(Color::White, frame(seq, 1.0, PI, false));
        snapshot(duel.tick(u64::from(seq)));
    }
    let mut fire = frame(131, 0.0, PI, true);
    fire.pitch = -(0.7_f32 / 5.33).atan();
    fire.view_tick = 131; // the processing tick: rewind 0, today's geometry (plan G2)
    duel.input(Color::White, fire.clone());
    let first = duel.tick(131);
    let (_, shots) = snapshot(first);
    assert_eq!(shots.len(), 1);
    assert_eq!((shots[0].shooter, shots[0].hit), (1, Some(2)));
    // The client keeps sending its held fire frame, one per tick.
    let over = (0..40u32).find_map(|i| {
        let mut held = frame(132 + i, 0.0, PI, true);
        held.pitch = fire.pitch;
        held.view_tick = 132 + u64::from(i);
        duel.input(Color::White, held);
        match duel.tick(132 + u64::from(i)) {
            Tick::Over(o) => Some(o),
            Tick::Snapshot { .. } => None,
        }
    });
    assert_eq!(
        over.map(|o| (o.winner, o.reason, o.defender_health)),
        Some((DuelRole::Attacker, DuelEndReason::Eliminated, 0))
    );
}

#[test]
fn each_side_sees_its_own_and_its_enemys_weapon() {
    let t0 = Instant::now();
    let duel = start_with(t0, PieceKind::Queen, [0, 0]);
    let white = duel.view(Color::White, t0);
    assert_eq!(
        (white.weapon, white.enemy_weapon),
        (WeaponKind::Heavy, WeaponKind::Pistol)
    );
    let black = duel.view(Color::Black, t0);
    assert_eq!(
        (black.weapon, black.enemy_weapon),
        (WeaponKind::Pistol, WeaponKind::Heavy)
    );
}

fn jump(seq: u32) -> InputFrame {
    InputFrame {
        jump: true,
        ability: false,
        ..frame(seq, 0.0, PI, false)
    }
}

fn body(entities: &[EntityState], id: u64) -> &EntityState {
    entities.iter().find(|e| e.id == id).expect("entity")
}

#[test]
fn walking_builds_up_speed_instead_of_starting_at_full_speed() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    duel.input(Color::White, frame(1, 1.0, PI, false));
    let (entities, _) = snapshot(duel.tick(1));
    let white = body(&entities, 1);
    assert!(
        (white.pos[2] - (-20.0 + 2.0 / 30.0)).abs() < 1e-4,
        "got {}",
        white.pos[2]
    );
    assert!((white.vel[2] - 2.0).abs() < 1e-4);
    assert!(white.on_ground);
}

#[test]
fn a_jump_lifts_the_body_and_neutral_frames_bring_it_down_on_tick_19() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    duel.input(Color::White, jump(1));
    let (entities, _) = snapshot(duel.tick(1));
    let white = body(&entities, 1);
    assert!(
        (white.pos[1] - 6.5 / 30.0 + 20.0 / 900.0).abs() < 1e-4,
        "y {}",
        white.pos[1]
    );
    assert!(!white.on_ground);
    let mut landed = None;
    for seq in 2..=40 {
        duel.input(Color::White, frame(seq, 0.0, PI, false)); // neutral
        let (entities, _) = snapshot(duel.tick(u64::from(seq)));
        if body(&entities, 1).on_ground {
            landed = Some(seq);
            break;
        }
    }
    assert_eq!(landed, Some(19));
}

#[test]
fn a_frame_with_a_non_finite_value_still_lets_gravity_act() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    duel.input(Color::White, jump(1));
    snapshot(duel.tick(1));
    let mut broken = frame(2, 1.0, f32::NAN, false);
    broken.jump = true;
    duel.input(Color::White, broken);
    let (entities, _) = snapshot(duel.tick(2));
    let white = body(&entities, 1);
    assert!(white.pos.iter().all(|v| v.is_finite()));
    assert!(
        white.vel[1] < 6.5 - 20.0 / 30.0,
        "gravity applied on the broken frame's tick"
    );
    assert_eq!(white.pos[0], 0.0, "its movement was not applied");
}

fn press(seq: u32, ability: bool) -> InputFrame {
    InputFrame {
        ability,
        ..frame(seq, 0.0, PI, false)
    }
}

#[test]
fn the_server_enforces_trait_cooldowns_however_often_the_key_is_pressed() {
    // A queen pressing Shift every other frame for 4 s dashes on frames 1 and 91 only.
    let t0 = Instant::now();
    let mut duel = start_with(t0, PieceKind::Queen, [0, 0]);
    let mut starts = Vec::new();
    for seq in 1..=120 {
        duel.input(Color::White, press(seq, seq % 2 == 1));
        let (entities, _) = snapshot(duel.tick(u64::from(seq)));
        if body(&entities, 1).ability.cooldown == movement::DASH_COOLDOWN {
            starts.push(seq);
        }
    }
    assert_eq!(starts, vec![1, 91]);
}

#[test]
fn each_seat_moves_with_its_own_pieces_trait() {
    let after_one_press = |kind| {
        let mut duel = start_with(Instant::now(), kind, [0, 0]);
        duel.input(Color::White, press(1, true));
        let (entities, _) = snapshot(duel.tick(1));
        let me = body(&entities, 1);
        (me.pos[2], me.ability.cooldown)
    };
    // White spawns at z = -20 facing +z.
    let (z, cooldown) = after_one_press(PieceKind::Pawn);
    assert!((z - (-20.0 + 14.0 / 30.0)).abs() < 1e-4, "charge: {z}");
    assert_eq!(cooldown, movement::CHARGE_COOLDOWN);
    let (z, cooldown) = after_one_press(PieceKind::King);
    assert!((z - (-16.0)).abs() < 1e-4, "blink: {z}");
    assert_eq!(cooldown, movement::BLINK_COOLDOWN);
}

#[test]
fn a_non_finite_frame_never_starts_a_trait() {
    let mut duel = start_with(Instant::now(), PieceKind::Queen, [0, 0]);
    let bad = InputFrame {
        move_z: f32::NAN,
        ..press(1, true)
    };
    duel.input(Color::White, bad);
    let (entities, _) = snapshot(duel.tick(1));
    let me = body(&entities, 1);
    assert_eq!(me.ability.cooldown, 0, "no dash from a bad frame");
    assert!(!me.ability.held, "a neutral frame holds nothing");
}

#[test]
fn a_duelist_walks_up_a_crypt_ramp_onto_its_platform() {
    // White spawns at (0, 0, -20) facing +z. Its platform is at (14, 0, -7)
    // with a ramp rising +z from z -13 (plan crypt-layout D4): walk to
    // z ≈ -18, strafe round the divider wall's end to x 14, then up the ramp.
    let mut duel = start(Instant::now());
    let mut me = [0.0, 0.0, -20.0];
    for seq in 1..=150 {
        // Forward is let go early: the ~0.6 m slide ends near z -18, past
        // the divider wall's spawn end (z -17.2).
        let (move_x, move_z) = if me[2] < -18.7 && me[0] < 1.0 {
            (0.0, 1.0)
        } else if me[0] < 14.0 && me[2] < -17.5 {
            (-1.0, 0.0) // strafe left = +x when facing +z
        } else {
            (0.0, 1.0)
        };
        duel.input(
            Color::White,
            InputFrame {
                move_x,
                move_z,
                ..frame(seq, 0.0, PI, false)
            },
        );
        let (entities, _) = snapshot(duel.tick(u64::from(seq)));
        let body = body(&entities, 1);
        assert!(body.on_ground, "tick {seq} at {:?}", body.pos);
        me = body.pos;
        if me[2] > -6.0 {
            break;
        }
    }
    assert!(me[2] > -9.0 && (13.0..15.0).contains(&me[0]), "{me:?}");
    assert!((me[1] - 0.9).abs() < 1e-3, "on the platform: {me:?}");
}
