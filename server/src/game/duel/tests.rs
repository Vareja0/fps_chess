//! The duel through its interface, synchronously: time is passed in, no
//! tokio task, no channels.

use super::*;
use shared::{chess::PieceKind, pose::Pose, protocol::DuelEndReason};
use std::f32::consts::PI;

fn piece(color: Color, kind: PieceKind) -> Piece {
    Piece { color, kind }
}

/// White pawn takes black pawn; white = alice (net id 1, ack 0), black = bob (2, 0).
/// Its **Duel countdown** ended at `now`: the fight is on.
fn start(now: Instant) -> Duel {
    start_with(now, PieceKind::Pawn, [0, 0])
}

/// As `start`, fought from `now` (opened a countdown earlier).
fn start_with(now: Instant, attacker: PieceKind, acks: [u32; 2]) -> Duel {
    open_with(now - DUEL_COUNTDOWN, attacker, acks)
}

/// White pawn takes black pawn, opened at `now`: the countdown runs.
fn open(now: Instant) -> Duel {
    open_with(now, PieceKind::Pawn, [0, 0])
}

fn open_with(now: Instant, attacker: PieceKind, acks: [u32; 2]) -> Duel {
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
        shared::arena::crypt(),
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
fn when_both_are_away_the_first_expiry_loses_the_duel() {
    // Plan reconnect D4b: no desertion; the side whose grace ran out loses.
    let t0 = Instant::now();
    let mut duel = start(t0);
    duel.away(Color::White, t0);
    duel.away(Color::Black, t0 + secs(10));
    assert_eq!(duel.deadline(), Some(t0 + GRACE_PERIOD));
    assert!(matches!(
        duel.due(t0 + GRACE_PERIOD),
        Some(Due::Abandoned {
            side: Color::White,
            ..
        })
    ));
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

/// The input budget cap and queue depth as frame counts (plan tick-60 D4).
fn cap() -> u32 {
    u32::from(INPUT_BUDGET_CAP)
}
fn queue() -> u32 {
    MAX_PENDING_INPUTS as u32
}

#[test]
fn the_budget_cap_covers_the_clients_catch_up_burst() {
    // The client catches up at most `MAX_FRAME_S` (0.25 s) of ticks at once
    // (client/src/game/fixedStep.ts); the cap must hold them all (plan tick-60 D2).
    let burst = (0.25 * shared::TICK_RATE_HZ as f32).ceil() as u32;
    assert!(cap() >= burst, "cap {} < burst {burst}", cap());
}

#[test]
fn a_full_queue_drops_inputs_and_the_budget_applies_a_cap_then_one_per_tick() {
    // Plan input-budget B1: inputs beyond the queue are dropped at once.
    let (b, q) = (cap(), queue());
    let t0 = Instant::now();
    let mut duel = start(t0);
    for seq in 1..=q + 8 {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    snapshot(duel.tick(1, t0));
    assert_eq!(duel.ack(Color::White), b, "a full budget applies the cap");
    snapshot(duel.tick(2, t0));
    assert_eq!(duel.ack(Color::White), b + 1, "then one per tick");
    for tick in 3..=u64::from(q - b + 1) {
        snapshot(duel.tick(tick, t0));
    }
    assert_eq!(duel.ack(Color::White), q);
    snapshot(duel.tick(u64::from(q - b + 2), t0));
    assert_eq!(duel.ack(Color::White), q, "later inputs were dropped");
}

#[test]
fn each_empty_tick_banks_one_frame_up_to_the_cap() {
    // B4: spend the budget, idle 3 ticks: the next tick applies 4 (3 banked + its own).
    let b = cap();
    let mut duel = start(Instant::now());
    for seq in 1..=b {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    snapshot(duel.tick(1, Instant::now()));
    for tick in 2..=4 {
        snapshot(duel.tick(tick, Instant::now()));
    }
    for seq in b + 1..=b + 12 {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    snapshot(duel.tick(5, Instant::now()));
    assert_eq!(duel.ack(Color::White), b + 4, "3 banked + 1");
    // After more empty ticks than the cap the bank is full: the cap applies
    // at once, one more waits.
    let mut duel = start(Instant::now());
    for tick in 1..=u64::from(b + 2) {
        snapshot(duel.tick(tick, Instant::now()));
    }
    for seq in 1..=b + 1 {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    snapshot(duel.tick(u64::from(b + 3), Instant::now()));
    assert_eq!(duel.ack(Color::White), b);
    snapshot(duel.tick(u64::from(b + 4), Instant::now()));
    assert_eq!(duel.ack(Color::White), b + 1);
}

#[test]
fn a_takeover_of_a_present_seat_refills_its_budget() {
    // Plan D3: `back` on a present seat (a takeover) refills it too.
    let b = cap();
    let t0 = Instant::now();
    let mut duel = start(t0);
    for seq in 1..=b {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    snapshot(duel.tick(1, t0));
    duel.back(Color::White, t0);
    for seq in 1..=b {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    snapshot(duel.tick(2, t0));
    assert_eq!(duel.ack(Color::White), b);
}

#[test]
fn a_non_finite_frame_spends_the_budget_like_any_frame() {
    // Plan D2: a cap's worth of broken frames use the whole bank; one more waits.
    let mut duel = start(Instant::now());
    for seq in 1..=cap() + 1 {
        duel.input(Color::White, frame(seq, f32::NAN, PI, false));
    }
    snapshot(duel.tick(1, Instant::now()));
    assert_eq!(duel.ack(Color::White), cap());
}

#[test]
fn frames_over_the_budget_are_applied_on_later_ticks() {
    // B5: cap + 4 queued, the cap on tick 1, then one per tick.
    let b = cap();
    let mut duel = start(Instant::now());
    for seq in 1..=b + 4 {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    snapshot(duel.tick(1, Instant::now()));
    assert_eq!(duel.ack(Color::White), b);
    for tick in 2..=5u32 {
        snapshot(duel.tick(u64::from(tick), Instant::now()));
        assert_eq!(duel.ack(Color::White), b - 1 + tick);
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
        let (entities, _) = snapshot(duel.tick(u64::from(tick), Instant::now()));
        z = pos_of(&entities, 1)[2];
    }
    z
}

#[test]
fn flooding_frames_does_not_move_a_duelist_faster_than_the_tick_rate() {
    // B2: 4 frames per tick for 30 ticks apply at most cap + 29 steps.
    let flooded = z_after_flooding(4, 30);
    assert!(
        flooded <= z_after_flooding(1, cap() + 29) + 1e-4,
        "flooded z {flooded}"
    );
    assert!(
        flooded >= z_after_flooding(1, 30) - 1e-4,
        "flooded z {flooded}"
    );
}

#[test]
fn flooding_frames_does_not_recharge_a_trait_faster() {
    // B3: a queen sending 4 frames per tick, Shift on during odd ticks, for
    // 4/3 of a dash cooldown gets at most cap + that - 1 steps, so at most 2
    // dashes. The lower bound stays 1: which frames survive the queue cap
    // decides whether the second press lands.
    let ticks = 4 * u32::from(movement::DASH_COOLDOWN) / 3;
    let mut duel = start_with(Instant::now(), PieceKind::Queen, [0, 0]);
    let mut seq = 0;
    let mut before = 0;
    let mut starts = 0;
    for tick in 1..=ticks {
        for _ in 0..4 {
            seq += 1;
            duel.input(Color::White, press(seq, tick % 2 == 1));
        }
        let (entities, _) = snapshot(duel.tick(u64::from(tick), Instant::now()));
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
    let b = cap();
    let t0 = Instant::now();
    let mut duel = start(t0);
    for seq in 1..=b {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
        duel.input(Color::Black, frame(seq, 0.0, 0.0, false));
    }
    snapshot(duel.tick(1, t0));
    assert_eq!(duel.ack(Color::Black), b);
    duel.away(Color::White, t0);
    duel.back(Color::White, t0 + secs(1));
    for seq in 1..=b {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    duel.input(Color::Black, frame(b + 1, 0.0, 0.0, false));
    duel.input(Color::Black, frame(b + 2, 0.0, 0.0, false));
    snapshot(duel.tick(2, t0));
    assert_eq!(
        duel.ack(Color::White),
        b,
        "the returning seat's budget is full"
    );
    assert_eq!(
        duel.ack(Color::Black),
        b + 1,
        "the other seat's budget grew by one"
    );
}

#[test]
fn a_fire_on_an_earlier_frame_of_a_tick_still_fires() {
    // Plan per-frame-fire C7: a cap of frames apply on tick 1, only frame 3 fires.
    let mut duel = start(Instant::now());
    for seq in 1..=cap() {
        duel.input(Color::White, frame(seq, 0.0, PI, seq == 3));
    }
    let (_, shots) = snapshot(duel.tick(1, Instant::now()));
    assert_eq!(shots.len(), 1);
    assert_eq!(shots[0].shooter, 1);
    assert_eq!(shots[0].origin, [0.0, 1.7, -20.0]);
}

#[test]
fn a_non_finite_frame_never_fires_but_still_steps_the_weapon() {
    // Pistol, interval 0.4 s: frame 1 pulls; the frames up to the interval
    // are broken (NaN yaw) with fire held; the next pulls only if they counted.
    let p = ticks(400);
    let mut duel = start(Instant::now());
    let mut pulls = Vec::new();
    for seq in 1..=p + 1 {
        let mut f = frame(seq, 0.0, PI, true);
        if (2..=p).contains(&seq) {
            f.yaw = f32::NAN;
        }
        duel.input(Color::White, f);
        let (_, shots) = snapshot(duel.tick(u64::from(seq), Instant::now()));
        if !shots.is_empty() {
            pulls.push(seq);
        }
    }
    assert_eq!(pulls, vec![1, p + 1]);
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
        snapshot(duel.tick(1, Instant::now()))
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
    // B7: the frame after the cap is applied, and fires, on tick 2.
    let b = cap();
    let mut duel = start(Instant::now());
    for seq in 1..=b {
        duel.input(Color::White, frame(seq, 0.0, PI, false));
    }
    duel.input(
        Color::White,
        InputFrame {
            view_tick: 2,
            ..frame(b + 1, 0.0, PI, true)
        },
    );
    let (_, shots) = snapshot(duel.tick(1, Instant::now()));
    assert!(shots.is_empty(), "the frame over the cap waits");
    let (_, shots) = snapshot(duel.tick(2, Instant::now()));
    assert_eq!(shots.len(), 1);
    assert_eq!(shots[0].shooter, 1);
}

#[test]
fn inputs_move_their_duelist_and_are_acknowledged() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    duel.input(Color::White, frame(1, 1.0, PI, false));
    let (entities, _) = snapshot(duel.tick(1, t0));
    assert!(pos_of(&entities, 1)[2] > -20.0, "white moved towards +z");
    assert_eq!(pos_of(&entities, 2), [0.0, 0.0, 20.0]);
    assert_eq!(duel.ack(Color::White), 1);
}

#[test]
fn stale_inputs_and_inputs_while_paused_are_dropped() {
    let t0 = Instant::now();
    let mut duel = start_with(t0, PieceKind::Pawn, [5, 0]);
    duel.input(Color::White, frame(3, 1.0, PI, false)); // already acked
    let (entities, _) = snapshot(duel.tick(1, t0));
    assert_eq!(pos_of(&entities, 1), [0.0, 0.0, -20.0]);
    duel.away(Color::Black, t0);
    duel.input(Color::White, frame(6, 1.0, PI, false)); // paused
    duel.back(Color::Black, t0 + secs(1));
    let (entities, _) = snapshot(duel.tick(2, t0));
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
    snapshot(duel.tick(1, t0));
    assert_eq!(duel.ack(Color::White), 1);
}

#[test]
fn shots_are_reported_by_net_id_and_a_kill_ends_the_duel() {
    let t0 = Instant::now();
    let mut duel = start_with(t0, PieceKind::Queen, [0, 0]);
    // The queen walks for 4.33 s, to about 5 m, then fires at the chest.
    let walk = ticks(4333);
    let mut z = -20.0;
    for seq in 1..=walk {
        duel.input(Color::White, frame(seq, 1.0, PI, false));
        let (entities, _) = snapshot(duel.tick(u64::from(seq), t0));
        z = pos_of(&entities, 1)[2];
    }
    let mut fire = frame(walk + 1, 0.0, PI, true);
    fire.pitch = -(0.7_f32 / (20.0 - z)).atan();
    // The processing tick: rewind 0, today's geometry (plan G2).
    fire.view_tick = u64::from(walk + 1);
    duel.input(Color::White, fire.clone());
    let first = duel.tick(u64::from(walk + 1), t0);
    let (_, shots) = snapshot(first);
    assert_eq!(shots.len(), 1);
    assert_eq!((shots[0].shooter, shots[0].hit), (1, Some(2)));
    // The client keeps sending its held fire frame, one per tick.
    let over = (0..ticks(1333)).find_map(|i| {
        let seq = walk + 2 + i;
        let mut held = frame(seq, 0.0, PI, true);
        held.pitch = fire.pitch;
        held.view_tick = u64::from(seq);
        duel.input(Color::White, held);
        match duel.tick(u64::from(seq), t0) {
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
    let (entities, _) = snapshot(duel.tick(1, t0));
    let white = body(&entities, 1);
    // One tick of ground acceleration (60 m/s²).
    let dv = movement::GROUND_ACCEL * TICK_DT;
    assert!(
        (white.pos[2] - (-20.0 + dv * TICK_DT)).abs() < 1e-4,
        "got {}",
        white.pos[2]
    );
    assert!((white.vel[2] - dv).abs() < 1e-4);
    assert!(white.on_ground);
}

#[test]
fn a_jump_lifts_the_body_and_neutral_frames_bring_it_down_after_0_65_s() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    duel.input(Color::White, jump(1));
    let (entities, _) = snapshot(duel.tick(1, t0));
    let white = body(&entities, 1);
    let dt = TICK_DT;
    assert!(
        (white.pos[1] - (movement::JUMP_SPEED * dt - movement::GRAVITY * dt * dt)).abs() < 1e-4,
        "y {}",
        white.pos[1]
    );
    assert!(!white.on_ground);
    let mut landed = None;
    for seq in 2..=ticks(1500) {
        duel.input(Color::White, frame(seq, 0.0, PI, false)); // neutral
        let (entities, _) = snapshot(duel.tick(u64::from(seq), t0));
        if body(&entities, 1).on_ground {
            landed = Some(seq);
            break;
        }
    }
    // 2 × 6.5 / 20 = 0.65 s in the air, within a tick (19 ticks at 30 Hz).
    let secs = landed.expect("landed") as f32 * TICK_DT;
    assert!((secs - 0.65).abs() <= TICK_DT, "landed after {secs} s");
}

#[test]
fn a_frame_with_a_non_finite_value_still_lets_gravity_act() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    duel.input(Color::White, jump(1));
    snapshot(duel.tick(1, t0));
    let mut broken = frame(2, 1.0, f32::NAN, false);
    broken.jump = true;
    duel.input(Color::White, broken);
    let (entities, _) = snapshot(duel.tick(2, t0));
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
    // A queen pressing Shift every other frame for 4 s dashes on frame 1 and
    // a cooldown later only.
    let t0 = Instant::now();
    let mut duel = start_with(t0, PieceKind::Queen, [0, 0]);
    let mut starts = Vec::new();
    for seq in 1..=ticks(4000) {
        duel.input(Color::White, press(seq, seq % 2 == 1));
        let (entities, _) = snapshot(duel.tick(u64::from(seq), t0));
        if body(&entities, 1).ability.cooldown == movement::DASH_COOLDOWN {
            starts.push(seq);
        }
    }
    assert_eq!(starts, vec![1, 1 + u32::from(movement::DASH_COOLDOWN)]);
}

#[test]
fn each_seat_moves_with_its_own_pieces_trait() {
    let after_one_press = |kind| {
        let mut duel = start_with(Instant::now(), kind, [0, 0]);
        duel.input(Color::White, press(1, true));
        let (entities, _) = snapshot(duel.tick(1, Instant::now()));
        let me = body(&entities, 1);
        (me.pos[2], me.ability.cooldown)
    };
    // White spawns at z = -20 facing +z.
    let (z, cooldown) = after_one_press(PieceKind::Pawn);
    assert!(
        (z - (-20.0 + movement::CHARGE_SPEED * TICK_DT)).abs() < 1e-4,
        "charge: {z}"
    );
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
    let (entities, _) = snapshot(duel.tick(1, Instant::now()));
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
    for seq in 1..=ticks(5000) {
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
        let (entities, _) = snapshot(duel.tick(u64::from(seq), Instant::now()));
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

#[test]
fn h1_each_side_sees_its_own_trait_and_magazine_but_not_the_enemys() {
    // Plan hide-enemy-state H1: White's queen dashes and fires on tick 1.
    let t0 = Instant::now();
    let mut duel = start_with(t0, PieceKind::Queen, [0, 0]);
    duel.input(
        Color::White,
        InputFrame {
            ability: true,
            ..frame(1, 0.0, PI, true)
        },
    );
    let (entities, _) = snapshot(duel.tick(1, t0));
    let white = duel.visible_to(Color::White, &entities);
    let me = body(&white, 1);
    assert_eq!(me.ability.cooldown, movement::DASH_COOLDOWN);
    assert_eq!(me.ability.active, movement::DASH_TICKS - 1);
    assert!(matches!(me.kind, EntityKind::Player { ammo: 59, .. }));
    let enemy = body(&white, 2);
    assert_eq!(enemy.ability, AbilityState::default());
    assert!(matches!(
        enemy.kind,
        EntityKind::Player {
            ammo: 0,
            reloading: false,
            ..
        }
    ));

    let black = duel.visible_to(Color::Black, &entities);
    assert!(matches!(
        body(&black, 2).kind,
        EntityKind::Player { ammo: 8, .. }
    ));
    let enemy = body(&black, 1);
    assert_eq!(enemy.ability, AbilityState::default());
    assert!(matches!(
        enemy.kind,
        EntityKind::Player {
            ammo: 0,
            reloading: false,
            ..
        }
    ));
}

#[test]
fn h2_both_views_agree_on_what_is_public() {
    let t0 = Instant::now();
    let mut duel = start_with(t0, PieceKind::Queen, [0, 0]);
    duel.input(Color::White, frame(1, 1.0, PI, true));
    let (entities, _) = snapshot(duel.tick(1, t0));
    let public = |e: &EntityState| {
        let EntityKind::Player { name, health, .. } = &e.kind;
        (
            e.id,
            e.pos,
            e.vel,
            e.on_ground,
            e.yaw,
            name.clone(),
            *health,
        )
    };
    let white: Vec<_> = duel
        .visible_to(Color::White, &entities)
        .iter()
        .map(public)
        .collect();
    let black: Vec<_> = duel
        .visible_to(Color::Black, &entities)
        .iter()
        .map(public)
        .collect();
    let all: Vec<_> = entities.iter().map(public).collect();
    assert_eq!(white, all);
    assert_eq!(black, all);
}

#[test]
fn h1b_a_reloading_enemy_is_not_shown_reloading() {
    // White's queen fires once (59 rounds), then asks for a reload.
    let mut duel = start_with(Instant::now(), PieceKind::Queen, [0, 0]);
    duel.input(Color::White, frame(1, 0.0, PI, true));
    snapshot(duel.tick(1, Instant::now()));
    duel.input(
        Color::White,
        InputFrame {
            reload: true,
            ..frame(2, 0.0, PI, false)
        },
    );
    let (entities, _) = snapshot(duel.tick(2, Instant::now()));
    let own = duel.visible_to(Color::White, &entities);
    assert!(matches!(
        body(&own, 1).kind,
        EntityKind::Player {
            reloading: true,
            ..
        }
    ));
    let enemy_view = duel.visible_to(Color::Black, &entities);
    assert!(matches!(
        body(&enemy_view, 1).kind,
        EntityKind::Player {
            ammo: 0,
            reloading: false,
            ..
        }
    ));
}

#[test]
fn the_time_fought_runs_with_the_time_limit_and_stops_at_it() {
    let t0 = Instant::now();
    let duel = start(t0);
    assert_eq!(duel.fought(t0 + secs(2)), secs(2));
    assert_eq!(duel.fought(t0 + DUEL_TIME_LIMIT), DUEL_TIME_LIMIT);
    assert_eq!(duel.fought(t0 + secs(70)), DUEL_TIME_LIMIT, "a late wake");
}

#[test]
fn the_time_fought_leaves_out_every_pause() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    duel.away(Color::White, t0 + secs(5));
    assert_eq!(duel.fought(t0 + secs(19)), secs(5), "abandoned at 5 s");
    duel.back(Color::White, t0 + secs(7));
    duel.away(Color::Black, t0 + secs(10));
    assert_eq!(duel.fought(t0 + secs(30)), secs(8));
}

#[test]
fn a_record_names_the_duel_and_counts_the_time_fought_until_the_kill() {
    let t0 = Instant::now();
    let duel = start_with(t0, PieceKind::Queen, [0, 0]);
    let capture = ChessMove {
        from: shared::chess::Square::new(4, 3).unwrap(),
        to: shared::chess::Square::new(3, 4).unwrap(),
        promotion: None,
    };
    let outcome = Outcome {
        winner: DuelRole::Attacker,
        reason: DuelEndReason::Eliminated,
        attacker_health: 82,
        defender_health: 0,
    };
    let record = duel.record(capture, outcome, t0 + Duration::from_millis(7_250));
    assert_eq!(record.mv, capture);
    assert_eq!(record.arena, "crypt");
    assert_eq!(record.attacker, piece(Color::White, PieceKind::Queen));
    assert_eq!(record.defender, PieceKind::Pawn);
    assert_eq!(
        (record.winner, record.reason),
        (DuelRole::Attacker, DuelEndReason::Eliminated)
    );
    assert_eq!(record.duration_ms, 7_250);
    assert_eq!(
        record.duelists.map(|d| (d.health, d.shots, d.hits)),
        [(82, 0, 0), (0, 0, 0)]
    );
}

// --- Duel countdown (plan duel-countdown) ---

fn ms(m: u64) -> Duration {
    Duration::from_millis(m)
}

fn white(duel: &mut Duel, now: Instant, tick: u64) -> EntityState {
    let (entities, _) = snapshot(duel.tick(tick, now));
    entities.into_iter().find(|e| e.id == 1).expect("white")
}

#[test]
fn s1_during_the_countdown_inputs_are_acked_and_only_aim() {
    let t0 = Instant::now();
    let mut duel = open(t0);
    duel.input(Color::White, frame(1, 1.0, 0.5, true));
    let (entities, shots) = snapshot(duel.tick(1, t0 + secs(1)));
    assert_eq!(duel.ack(Color::White), 1);
    let w = entities.iter().find(|e| e.id == 1).unwrap();
    assert_eq!(w.pos, [0.0, 0.0, -20.0], "frozen at the spawn");
    assert_eq!(w.yaw, 0.5, "aim kept");
    assert!(shots.is_empty(), "no shot");
}

#[test]
fn s2_once_the_countdown_is_over_inputs_move() {
    let t0 = Instant::now();
    let mut duel = open(t0);
    duel.input(Color::White, frame(1, 1.0, PI, false));
    let w = white(&mut duel, t0 + DUEL_COUNTDOWN, 1);
    assert_ne!(w.pos, [0.0, 0.0, -20.0]);
}

#[test]
fn s3_the_time_limit_starts_when_the_countdown_ends() {
    let t0 = Instant::now();
    let duel = open(t0);
    assert_eq!(duel.deadline(), Some(t0 + secs(63)));
    assert_eq!(duel.due(t0 + ms(62_900)), None);
    assert!(matches!(duel.due(t0 + secs(63)), Some(Due::Over(_))));
}

#[test]
fn s4_the_view_shows_the_countdown_then_the_time_limit() {
    let t0 = Instant::now();
    let duel = open(t0);
    let v = duel.view(Color::White, t0 + secs(1));
    assert_eq!((v.countdown, v.time_left), (secs(2), secs(60)));
    let v = duel.view(Color::White, t0 + secs(13));
    assert_eq!((v.countdown, v.time_left), (Duration::ZERO, secs(50)));
}

#[test]
fn s5_the_countdown_is_not_fought_time() {
    let t0 = Instant::now();
    let duel = open(t0);
    assert_eq!(duel.fought(t0 + secs(2)), Duration::ZERO);
    assert_eq!(duel.fought(t0 + secs(13)), secs(10));
}

#[test]
fn s7b_the_duel_ticks_during_the_countdown() {
    let t0 = Instant::now();
    assert!(open(t0).ticking());
}

#[test]
fn s8_a_non_finite_frame_in_the_countdown_keeps_the_current_yaw() {
    let t0 = Instant::now();
    let mut duel = open(t0);
    duel.input(Color::White, frame(1, 1.0, f32::NAN, false));
    let w = white(&mut duel, t0 + secs(1), 1);
    assert_eq!((w.pos, w.yaw), ([0.0, 0.0, -20.0], PI));
}

#[test]
fn s6_a_drop_during_the_countdown_restarts_it_in_full_on_resume() {
    let t0 = Instant::now();
    let mut duel = open(t0);
    duel.away(Color::White, t0 + secs(1));
    let v = duel.view(Color::Black, t0 + secs(2));
    assert_eq!(
        (v.countdown, v.time_left),
        (secs(3), secs(60)),
        "while away"
    );
    duel.back(Color::White, t0 + secs(5));
    let v = duel.view(Color::White, t0 + secs(5));
    assert_eq!(
        (v.countdown, v.time_left, v.waiting),
        (secs(3), secs(60), None)
    );
    assert_eq!(duel.due(t0 + ms(67_999)), None);
    assert!(matches!(duel.due(t0 + secs(68)), Some(Due::Over(_))));
    duel.input(Color::White, frame(1, 1.0, PI, false));
    let w = white(&mut duel, t0 + secs(6), 1);
    assert_eq!(w.pos, [0.0, 0.0, -20.0], "still counting down");
    duel.input(Color::White, frame(2, 1.0, PI, false));
    let w = white(&mut duel, t0 + secs(8), 2);
    assert_ne!(w.pos, [0.0, 0.0, -20.0], "fighting");
}

#[test]
fn s7_a_drop_mid_fight_resumes_the_fight_at_once() {
    let t0 = Instant::now();
    let mut duel = open(t0);
    duel.away(Color::White, t0 + secs(10));
    duel.back(Color::White, t0 + secs(12));
    let v = duel.view(Color::White, t0 + secs(12));
    assert_eq!((v.countdown, v.time_left), (Duration::ZERO, secs(53)));
    duel.input(Color::White, frame(1, 1.0, PI, false));
    let w = white(&mut duel, t0 + secs(12), 1);
    assert_ne!(w.pos, [0.0, 0.0, -20.0]);
}

#[test]
fn s7c_a_duelist_who_drops_in_the_countdown_and_never_returns_abandons() {
    let t0 = Instant::now();
    let mut duel = open(t0);
    duel.away(Color::White, t0 + secs(1));
    assert_eq!(duel.deadline(), Some(t0 + secs(16)), "only the grace");
    assert!(matches!(
        duel.due(t0 + secs(16)),
        Some(Due::Abandoned {
            side: Color::White,
            ..
        })
    ));
}

// ---- spawns from the arena (plan map-pool D5, S1, S2) ----

/// The unit vector a yaw looks along on the floor: (-sin, -cos).
fn forward(yaw: f32) -> [f32; 2] {
    [-yaw.sin(), -yaw.cos()]
}

#[test]
fn s1_a_spawn_faces_the_other_spawn() {
    let cases: [([f32; 3], [f32; 3]); 5] = [
        ([0.0, 0.0, -20.0], [0.0, 0.0, 20.0]),
        ([6.7, 0.0, -7.2], [-6.7, 0.0, 7.2]),
        ([0.0, 0.0, 20.0], [0.0, 0.0, -20.0]),
        ([-7.2, 0.0, 0.0], [7.2, 0.0, 0.0]),
        ([-6.5, 0.0, -6.5], [6.5, 0.0, 6.5]),
    ];
    for (from, to) in cases {
        let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
        let len = (dx * dx + dz * dz).sqrt();
        let f = forward(spawn_yaw(from, to));
        assert!(
            (f[0] - dx / len).abs() < 1e-5 && (f[1] - dz / len).abs() < 1e-5,
            "{from:?} -> {to:?} looks along {f:?}"
        );
    }
}

#[test]
fn s2_duelists_start_at_the_arenas_spawns_facing_each_other_and_a_rejoin_repeats_them() {
    let t0 = Instant::now();
    let mut arena = shared::arena::crypt();
    arena.spawns = [[-6.5, 0.0, -6.5], [6.5, 0.0, 6.5]];
    let duel = Duel::start(
        piece(Color::White, PieceKind::Pawn),
        piece(Color::Black, PieceKind::Pawn),
        [
            Entrant {
                side: Color::White,
                name: "alice".into(),
                net_id: 1,
                ack: 0,
            },
            Entrant {
                side: Color::Black,
                name: "bob".into(),
                net_id: 2,
                ack: 0,
            },
        ],
        arena,
        t0,
    );
    let d = std::f32::consts::FRAC_1_SQRT_2;
    for (side, at, look) in [
        (Color::White, [-6.5, 0.0, -6.5], [d, d]),
        (Color::Black, [6.5, 0.0, 6.5], [-d, -d]),
    ] {
        for when in [t0, t0 + secs(5)] {
            let v = duel.view(side, when);
            assert_eq!(v.spawn_pos, at, "{side:?}");
            let f = forward(v.spawn_yaw);
            assert!((f[0] - look[0]).abs() < 1e-5 && (f[1] - look[1]).abs() < 1e-5);
        }
    }
    let id = |side| duel.view(side, t0).entity_id;
    let entities = duel.entities();
    let pos = |nid: u64| entities.iter().find(|e| e.id == nid).unwrap().pos;
    assert_eq!(pos(id(Color::White)), [-6.5, 0.0, -6.5]);
    assert_eq!(pos(id(Color::Black)), [6.5, 0.0, 6.5]);
}

// --- Body pose (plan hitbox-pose) ---

#[test]
fn h7_a_walking_duelist_leans_and_hops_in_its_snapshots() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    let mut hopped = false;
    let mut last = None;
    for seq in 1..=60 {
        // move_z 1 at yaw PI walks forward, along the facing (+z).
        duel.input(Color::White, frame(seq, 1.0, PI, false));
        let (entities, _) = snapshot(duel.tick(u64::from(seq), t0));
        let w = body(&entities, 1).pose;
        hopped |= w.offset_y() > 0.04;
        assert!(only_breathes(body(&entities, 2).pose), "black stands still");
        last = Some(w);
    }
    let w = last.unwrap();
    assert!(w.forward_rad() > 8f32.to_radians(), "{w:?}");
    assert!(w.right.abs() <= 2, "{w:?}");
    assert!(hopped);
}

#[test]
fn h7d_each_duelist_moves_in_its_own_piece_style() {
    // White attacks with its piece, black defends with its own: each body hops as its piece (plan
    // duel-board-animations D2).
    let t0 = Instant::now();
    let mut duel = start_with(t0, PieceKind::Knight, [0, 0]);
    let white_kind = duel.attacker.kind;
    let mut highest = 0.0f32;
    for seq in 1..=120 {
        duel.input(Color::White, frame(seq, 1.0, PI, false));
        let (entities, _) = snapshot(duel.tick(u64::from(seq), t0));
        highest = highest.max(body(&entities, 1).pose.offset_y());
    }
    let expected = shared::pose::style_for(white_kind).hop;
    assert!(
        (highest - expected).abs() < 0.01,
        "{white_kind:?}: {highest} vs {expected}"
    );
}

#[test]
fn h7b_combat_checks_shots_against_the_pose_the_snapshot_shows() {
    let t0 = Instant::now();
    let mut duel = start(t0);
    let mut shown = Pose::default();
    for seq in 1..=30 {
        duel.input(Color::White, frame(seq, 1.0, PI, false));
        let (entities, _) = snapshot(duel.tick(u64::from(seq), t0));
        shown = body(&entities, 1).pose;
    }
    assert_ne!(shown, Pose::default());
    let white = role_of(Color::White, &duel.attacker);
    assert_eq!(duel.combat.latest_pose(white), Some(shown));
}

/// A standing duelist's pose: no lean, only the breath's bob and height (plan duel-board-animations D4).
fn only_breathes(p: Pose) -> bool {
    p.forward == 0
        && p.right == 0
        && p.offset_y() <= shared::pose::BREATH_BOB + 0.001
        && (p.scale_y() - 1.0).abs() <= shared::pose::BREATH_SQUASH + 0.001
}

#[test]
fn h7c_during_the_countdown_the_pose_only_breathes() {
    let t0 = Instant::now();
    let mut duel = open(t0);
    for seq in 1..=30 {
        duel.input(Color::White, frame(seq, 1.0, PI, false));
        let w = white(&mut duel, t0 + secs(1), u64::from(seq));
        assert!(only_breathes(w.pose), "tick {seq}: {:?}", w.pose);
    }
}

// ---- practice range (plan practice-range D1-D6) ------------------------------

/// A practice as a rook in the crypt, from `now`.
fn practice(now: Instant, kind: PieceKind) -> Duel {
    Duel::practice(kind, "neo".into(), shared::arena::crypt(), now)
}

// D1
#[test]
fn a_practice_has_no_countdown_and_no_time_limit() {
    let now = Instant::now();
    let mut d = practice(now, PieceKind::Rook);
    let v = d.view(Color::White, now);
    assert_eq!(
        (v.attacker, v.defender),
        (
            piece(Color::White, PieceKind::Rook),
            piece(Color::Black, PieceKind::Pawn)
        )
    );
    assert_eq!((v.countdown, v.time_left), (Duration::ZERO, Duration::ZERO));
    assert!(d.ticking());
    assert_eq!(d.deadline(), None);
    assert_eq!(d.due(now + secs(3600)), None);
    // No aim-only phase: the very first tick moves the player.
    d.input(Color::White, frame(1, 1.0, 0.0, false));
    let (entities, _) = snapshot(d.tick(1, now));
    assert_ne!(pos_of(&entities, 1), shared::arena::crypt().spawns[0]);
    let dummy = entities.iter().find(|e| e.id == 2).expect("the dummy");
    assert!(matches!(&dummy.kind, EntityKind::Player { name, .. } if name == DUMMY_NAME));
}

/// A practice driver: one tick per call, time advancing one tick each.
struct Range {
    duel: Duel,
    t0: Instant,
    tick: u64,
    seq: u32,
}

impl Range {
    fn new(kind: PieceKind) -> Self {
        Self::in_arena(kind, shared::arena::crypt())
    }

    fn in_arena(kind: PieceKind, arena: Arena) -> Self {
        let t0 = Instant::now();
        Self {
            duel: Duel::practice(kind, "neo".into(), arena, t0),
            t0,
            tick: 0,
            seq: 0,
        }
    }

    fn now(&self) -> Instant {
        self.t0 + Duration::from_secs_f64(self.tick as f64 * f64::from(TICK_DT))
    }

    /// One tick with the player's `frame` (seq and view tick filled in), or none.
    fn step(&mut self, frame: Option<InputFrame>) -> (Vec<EntityState>, Vec<ShotEvent>) {
        self.tick += 1;
        if let Some(mut f) = frame {
            self.seq += 1;
            f.seq = self.seq;
            if f.view_tick == 0 {
                f.view_tick = self.tick;
            }
            self.duel.input(Color::White, f);
        }
        let now = self.now();
        snapshot(self.duel.tick(self.tick, now))
    }

    /// Walk the player to about 5 m from the dummy (4.33 s, as the queen test).
    fn close_in(&mut self) -> f32 {
        let mut z = -20.0;
        for _ in 0..ticks(4333) {
            let (entities, _) = self.step(Some(frame(0, 1.0, PI, false)));
            z = pos_of(&entities, 1)[2];
        }
        z
    }

    /// Hold fire at the dummy's chest from `z` until it is down; the shots.
    fn shoot_down(&mut self, z: f32) -> Vec<ShotEvent> {
        let mut all = Vec::new();
        for _ in 0..ticks(10_000) {
            let mut f = frame(0, 0.0, PI, true);
            f.pitch = -(0.7_f32 / (20.0 - z)).atan();
            let (entities, shots) = self.step(Some(f));
            all.extend(shots);
            if !entities.iter().any(|e| e.id == 2) {
                return all;
            }
        }
        panic!("the dummy never went down");
    }
}

fn health_of(entities: &[EntityState], id: u64) -> u32 {
    match &entities.iter().find(|e| e.id == id).expect("entity").kind {
        EntityKind::Player { health, .. } => *health,
    }
}

// D2, D3
#[test]
fn a_downed_dummy_is_out_of_reach_then_respawns_at_full_health() {
    let mut r = Range::new(PieceKind::Queen);
    let z = r.close_in();
    r.shoot_down(z);
    let down_tick = r.tick;
    // Down: absent, and even an old view tick (before the kill) hits nothing.
    let mut late = frame(0, 0.0, PI, true);
    late.pitch = -(0.7_f32 / (20.0 - z)).atan();
    late.view_tick = down_tick - 5;
    let mut saw_shot = false;
    let mut before = None;
    while r.now()
        < r.t0 + Duration::from_secs_f64(down_tick as f64 * f64::from(TICK_DT)) + DUMMY_RESPAWN
            - Duration::from_millis(50)
    {
        let (entities, shots) = r.step(Some(late.clone()));
        assert!(
            !entities.iter().any(|e| e.id == 2),
            "down at tick {}",
            r.tick
        );
        assert!(shots.iter().all(|s| s.hit.is_none()), "{shots:?}");
        saw_shot |= !shots.is_empty();
        before = entities.into_iter().find(|e| e.id == 1);
    }
    assert!(saw_shot, "the queen kept firing while it was down");
    // Back: at its spawn, full health; the player was not touched by it.
    let (entities, _) = loop {
        let step = r.step(None);
        if step.0.iter().any(|e| e.id == 2) {
            break step;
        }
    };
    assert_eq!(pos_of(&entities, 2), shared::arena::crypt().spawns[1]);
    assert_eq!(health_of(&entities, 2), shared::DUEL_HEALTH);
    let player = entities.iter().find(|e| e.id == 1).unwrap();
    let before = before.unwrap();
    assert_eq!(player.pos, before.pos);
    assert!(matches!(
        (&player.kind, &before.kind),
        (EntityKind::Player { ammo: a, .. }, EntityKind::Player { ammo: b, .. }) if a == b
    ));
}

// D4, D6
#[test]
fn practice_stats_count_shots_hits_and_times_to_kill() {
    let mut r = Range::new(PieceKind::Queen);
    assert_eq!(r.duel.practice_stats(), Some(PracticeStats::default()));
    let z = r.close_in();
    let shots = r.shoot_down(z);
    assert!(
        shots.iter().all(|s| s.shooter == 1),
        "the dummy never fires"
    );
    let stats = r.duel.practice_stats().unwrap();
    assert_eq!(stats.shots as usize, shots.len());
    assert_eq!(
        stats.hits as usize,
        shots.iter().filter(|s| s.hit.is_some()).count()
    );
    let first_hit = shots.iter().position(|s| s.hit.is_some()).unwrap();
    assert!(first_hit < shots.len());
    let first = stats.last_ttk.expect("a kill has a time");
    assert_eq!(stats.best_ttk, Some(first));
    // A second, slower kill keeps the best.
    for _ in 0..ticks(2100) {
        r.step(None);
    }
    for _ in 0..ticks(1000) {
        r.step(Some(frame(0, 0.0, PI, false)));
    }
    r.shoot_down(z);
    let again = r.duel.practice_stats().unwrap();
    let second = again.last_ttk.unwrap();
    assert_eq!(again.best_ttk, Some(first.min(second)));
    assert!(again.shots > stats.shots);
}

/// The dummy's offset across the spawn line (crypt: spawns on the z axis, so x).
fn dummy_x(entities: &[EntityState]) -> f32 {
    pos_of(entities, 2)[0]
}

// D5, D5b
#[test]
fn a_strafing_dummy_runs_across_and_turns_within_its_reach() {
    let mut r = Range::new(PieceKind::Rook);
    let (entities, _) = r.step(None);
    let start = dummy_x(&entities);
    for _ in 0..ticks(2000) {
        let (entities, _) = r.step(None);
        assert_eq!(dummy_x(&entities), start, "static stands still");
    }
    r.duel.set_mode(PracticeMode::Strafe);
    let mut xs = Vec::new();
    for _ in 0..ticks(6000) {
        let (entities, _) = r.step(None);
        xs.push(dummy_x(&entities) - start);
    }
    // From rest it keeps its first direction until the reach (no flip).
    let first_turn = (1..xs.len())
        .find(|&i| (xs[i] - xs[i - 1]) * (xs[1] - xs[0]) < 0.0)
        .unwrap();
    assert!(
        xs[first_turn - 1].abs() >= 2.9,
        "turned early at {}",
        xs[first_turn - 1]
    );
    // It brakes past the reach (about 0.25 m at 5 m/s) before coming back.
    assert!(xs.iter().all(|x| x.abs() <= 3.5), "{xs:?}");
    assert!(
        xs.iter().any(|x| *x < -2.9) && xs.iter().any(|x| *x > 2.9),
        "both ways"
    );
    // Up to speed: 4-6 m/s.
    let v = (xs[ticks(500) as usize] - xs[ticks(300) as usize]).abs() / 0.2;
    assert!((4.0..=6.0).contains(&v), "{v} m/s");
}

// D5: a wall turns it early.
#[test]
fn a_strafing_dummy_turns_at_cover() {
    let mut arena = shared::arena::crypt();
    let [_, black] = arena.spawns;
    for side in [-1.0, 1.0] {
        let x = black[0] + side * 1.5;
        arena.boxes.push(shared::arena::Aabb {
            min: [x.min(x + side), 0.0, black[2] - 2.0],
            max: [x.max(x + side), 3.0, black[2] + 2.0],
        });
    }
    let mut r = Range::in_arena(PieceKind::Rook, arena);
    r.duel.set_mode(PracticeMode::Strafe);
    let mut turns = 0;
    let mut last = None;
    let mut prev_x = None;
    for _ in 0..ticks(6000) {
        let (entities, _) = r.step(None);
        let x = dummy_x(&entities);
        if let Some(p) = prev_x {
            let d: f32 = x - p;
            if d.abs() > 1e-4 {
                let s = d.signum();
                if last.is_some_and(|l: f32| l != s) {
                    turns += 1;
                }
                last = Some(s);
            }
        }
        prev_x = Some(x);
        assert!((x - black[0]).abs() < 1.5, "never through the wall: {x}");
    }
    assert!(
        turns >= 2,
        "it turns at the walls, not only at the reach: {turns}"
    );
}

// D5c
#[test]
fn a_shotgun_overkill_counts_each_pellet_once_and_downs_the_dummy_once() {
    let mut r = Range::new(PieceKind::Knight);
    let z = r.close_in();
    let shots = r.shoot_down(z);
    let stats = r.duel.practice_stats().unwrap();
    assert_eq!(
        stats.hits as usize,
        shots.iter().filter(|s| s.hit.is_some()).count()
    );
    assert!(stats.last_ttk.is_some());
    // Still down on the next tick: one kill, one respawn timer.
    let (entities, _) = r.step(None);
    assert!(!entities.iter().any(|e| e.id == 2));
}

// S3 (plan e2e-smoke D3)
#[test]
fn a_limited_duel_times_out_after_its_own_limit() {
    let t0 = Instant::now();
    let duel = open(t0).limited(secs(3));
    let fight = t0 + DUEL_COUNTDOWN;
    assert_eq!(duel.view(Color::White, t0).time_left, secs(3));
    assert_eq!(duel.due(fight + secs(3) - Duration::from_millis(1)), None);
    match duel.due(fight + secs(3)) {
        Some(Due::Over(o)) => assert_eq!(
            (o.winner, o.reason),
            (DuelRole::Defender, DuelEndReason::Timeout)
        ),
        other => panic!("expected a timeout, got {other:?}"),
    }
    assert_eq!(duel.fought(fight + secs(10)), secs(3));
}
