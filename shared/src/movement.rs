//! Deterministic duelist movement with momentum and a jump (ADR-0007). The
//! server runs it authoritatively; the client runs the same step for
//! prediction (mirror in `client/src/game/movement.ts`). All movement
//! constants live here. Plan: docs/plans/movement-feel.md.

use serde::{Deserialize, Serialize};

use crate::{
    arena::{Aabb, Ramp, Rise, BODY_HALF, BODY_HEIGHT},
    chess::PieceKind,
    protocol::InputFrame,
    ticks,
};

/// Top ground speed, m/s.
pub const MAX_SPEED: f32 = 8.0;
/// How fast ground speed builds up towards the input's direction, m/s².
pub const GROUND_ACCEL: f32 = 60.0;
/// How fast ground speed dies with no input, m/s².
pub const GROUND_FRICTION: f32 = 50.0;
/// Reduced control in the air, m/s².
pub const AIR_ACCEL: f32 = 15.0;
/// Upward speed of a jump, m/s.
pub const JUMP_SPEED: f32 = 6.5;
/// m/s².
pub const GRAVITY: f32 = 20.0;

/// Does a duelist standing at `feet` overlap `b`? Touching faces don't
/// count, nor overlaps thinner than `OVERLAP_EPS` on any axis: a body pushed
/// flush against a face, whose position a client then replays from in other
/// precision, stays touching rather than inside (plan wall-flicker D1).
fn overlaps(feet: [f32; 3], b: &Aabb) -> bool {
    feet[0] - BODY_HALF < b.max[0] - OVERLAP_EPS
        && feet[0] + BODY_HALF > b.min[0] + OVERLAP_EPS
        && feet[2] - BODY_HALF < b.max[2] - OVERLAP_EPS
        && feet[2] + BODY_HALF > b.min[2] + OVERLAP_EPS
        && feet[1] < b.max[1] - OVERLAP_EPS
        && feet[1] + BODY_HEIGHT > b.min[1] + OVERLAP_EPS
}

/// The most a ramp lifts a body in one move, and the furthest below the
/// feet a walking body snaps down onto one (plan ramps D4), metres.
pub const STEP_UP: f32 = 0.35;
/// Overlaps thinner than this (ramp footprints, boxes on any axis) are
/// touching, not overlapping.
const OVERLAP_EPS: f32 = 1e-4;

/// The ramp's highest surface point under a body standing at `feet`: over
/// the overlap of the body's x/z footprint with the ramp's (strict), the
/// edge nearest the high end; `None` when the footprints don't overlap
/// (plan ramps D2).
pub fn ramp_height(feet: [f32; 3], r: &Ramp) -> Option<f32> {
    let lo = [feet[0] - BODY_HALF, feet[2] - BODY_HALF];
    let hi = [feet[0] + BODY_HALF, feet[2] + BODY_HALF];
    let (x0, x1) = (lo[0].max(r.min[0]), hi[0].min(r.max[0]));
    let (z0, z1) = (lo[1].max(r.min[2]), hi[1].min(r.max[2]));
    // Footprints touching (a body pushed flush against a side) don't overlap,
    // even when the push-back's rounding leaves a sliver.
    if x1 - x0 <= OVERLAP_EPS || z1 - z0 <= OVERLAP_EPS {
        return None;
    }
    let (x, z) = match r.rise {
        Rise::PosX => (x1, z0),
        Rise::NegX => (x0, z0),
        Rise::PosZ => (x0, z1),
        Rise::NegZ => (x0, z0),
    };
    Some(r.surface(x, z))
}

/// The ramp height when a body at `feet` is inside the ramp (below its
/// surface, above its bottom), else `None`.
fn in_ramp(feet: [f32; 3], r: &Ramp) -> Option<f32> {
    ramp_height(feet, r).filter(|&h| feet[1] < h && feet[1] + BODY_HEIGHT > r.min[1])
}

/// A piece's movement trait in duels (glossary: **Trait**; plan traits D3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Trait {
    /// Pawn: a burst forward along the facing.
    Charge,
    /// Knight: one more jump in the air.
    DoubleJump,
    /// Bishop: a dash along a facing-relative diagonal.
    DiagonalDash,
    /// Rook: faster while held, slow to turn.
    Sprint,
    /// Queen: a dash in any direction.
    Dash,
    /// King: a short teleport.
    Blink,
}

/// The trait a duelist playing `kind` has.
pub fn trait_for(kind: PieceKind) -> Trait {
    match kind {
        PieceKind::Pawn => Trait::Charge,
        PieceKind::Knight => Trait::DoubleJump,
        PieceKind::Bishop => Trait::DiagonalDash,
        PieceKind::Rook => Trait::Sprint,
        PieceKind::Queen => Trait::Dash,
        PieceKind::King => Trait::Blink,
    }
}

/// Input frames after a start before the trait may start again (0: none).
pub fn trait_cooldown(t: Trait) -> u16 {
    match t {
        Trait::Charge => CHARGE_COOLDOWN,
        Trait::DiagonalDash | Trait::Dash => DASH_COOLDOWN,
        Trait::Blink => BLINK_COOLDOWN,
        Trait::DoubleJump | Trait::Sprint => 0,
    }
}

/// Pawn charge: speed, frames, cooldown (_tuning_).
pub const CHARGE_SPEED: f32 = 14.0;
pub const CHARGE_TICKS: u8 = ticks(500) as u8;
pub const CHARGE_COOLDOWN: u16 = ticks(5000) as u16;
/// Bishop and queen dashes: speed, frames (4 m), cooldown.
pub const DASH_SPEED: f32 = 20.0;
pub const DASH_TICKS: u8 = ticks(200) as u8;
pub const DASH_COOLDOWN: u16 = ticks(3000) as u16;
/// Rook sprint: top speed and how fast its heading may turn, rad/s.
pub const SPRINT_SPEED: f32 = 13.0;
pub const SPRINT_TURN: f32 = std::f32::consts::FRAC_PI_2;
/// King blink: distance (one square), cooldown, sweep step.
pub const BLINK_DISTANCE: f32 = 4.0;
pub const BLINK_COOLDOWN: u16 = ticks(10_000) as u16;
// The narrowing casts above must not truncate (plan tick-60 D1).
const _: () = assert!(ticks(500) <= u8::MAX as u32 && ticks(200) <= u8::MAX as u32);
const _: () = assert!(ticks(10_000) <= u16::MAX as u32);
pub const BLINK_STEP: f32 = 0.1;

/// A trait's state inside the motion state (plan traits D2): counted in
/// input frames, so prediction replays it exactly.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct AbilityState {
    /// Frames until the trait may start again.
    pub cooldown: u16,
    /// Frames of a running dash or charge still to apply.
    pub active: u8,
    /// The running dash's horizontal unit direction (x, z).
    pub dir: [f32; 2],
    /// The knight's air jump is spent until it lands.
    pub air_jump_used: bool,
    /// The trait key was held in the previous frame (press-edge detection).
    pub held: bool,
}

/// A duelist's motion state (glossary: **Motion state**).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MotionState {
    /// Feet position.
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub on_ground: bool,
    pub ability: AbilityState,
}

impl MotionState {
    /// Standing still on the ground at `pos`, trait ready.
    pub fn at_rest(pos: [f32; 3]) -> Self {
        Self {
            pos,
            vel: [0.0; 3],
            on_ground: true,
            ability: AbilityState::default(),
        }
    }
}

/// The bishop's dash direction: of the four diagonals at 45 degrees to
/// `facing` (forward-left, forward-right, back-left, back-right), the one
/// nearest the wish direction; ties go forward first, then left. No input:
/// forward-left (plan traits D6).
fn nearest_diagonal(facing: [f32; 2], wish: [f32; 2], wishing: bool) -> [f32; 2] {
    let r = std::f32::consts::FRAC_1_SQRT_2;
    let [fx, fz] = facing;
    let (rx, rz) = (-fz, fx); // right of the facing
    let diagonals = [
        [(fx - rx) * r, (fz - rz) * r],   // forward-left
        [(fx + rx) * r, (fz + rz) * r],   // forward-right
        [(-fx - rx) * r, (-fz - rz) * r], // back-left
        [(-fx + rx) * r, (-fz + rz) * r], // back-right
    ];
    if !wishing {
        return diagonals[0];
    }
    let mut best = diagonals[0];
    let mut best_dot = f32::NEG_INFINITY;
    for d in diagonals {
        let dot = d[0] * wish[0] + d[1] * wish[1];
        if dot > best_dot + 1e-6 {
            best = d;
            best_dot = dot;
        }
    }
    best
}

/// `from` turned towards `to` (radians, `atan2(z, x)` headings) by at most
/// `max`; an exact reversal turns the positive way (plan traits D8).
fn turn_towards(from: f32, to: f32, max: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let mut delta = (to - from).rem_euclid(TAU);
    if delta > PI {
        delta -= TAU;
    }
    from + delta.clamp(-max, max)
}

/// Where a blink from `from` along the unit horizontal `dir` ends: swept in
/// `BLINK_STEP` increments up to `BLINK_DISTANCE`, the last position whose
/// body overlaps no box, so it never enters or crosses cover (plan traits
/// D6). On a ramp it follows the surface up while each sample rises at most
/// `STEP_UP`, and stops at a steeper rise; off a ramp it keeps its height
/// (plan ramps D6).
fn blink(from: [f32; 3], dir: [f32; 2], boxes: &[Aabb], ramps: &[Ramp]) -> [f32; 3] {
    let steps = (BLINK_DISTANCE / BLINK_STEP).round() as u32;
    let mut last = from;
    for i in 1..=steps {
        let d = i as f32 * BLINK_STEP;
        let mut p = [from[0] + dir[0] * d, last[1], from[2] + dir[1] * d];
        if let Some(h) = ramps.iter().filter_map(|r| in_ramp(p, r)).reduce(f32::max) {
            if h - p[1] > STEP_UP {
                break;
            }
            p[1] = h;
        }
        if boxes.iter().any(|b| overlaps(p, b)) {
            break;
        }
        last = p;
    }
    last
}

/// Advance `state` by one input frame over `dt` seconds, colliding with
/// `boxes` and the floor at y = 0, with the duelist's `trait_` (`None`: no
/// trait) (plans: movement-feel D2, arena D3, traits D5).
///
/// Yaw 0 looks down -Z (Three.js camera convention). `move_z` +1 is
/// forward, `move_x` +1 is strafe right. Diagonal input is normalised.
pub fn step(
    state: MotionState,
    input: &InputFrame,
    dt: f32,
    boxes: &[Aabb],
    trait_: Option<Trait>,
    ramps: &[Ramp],
) -> MotionState {
    let mut ability = state.ability;
    let [mut vx, mut vy, mut vz] = state.vel;
    let on_ground = state.on_ground;

    // (0) The trait key's press edge, and the cooldown counting down.
    let edge = input.ability && !ability.held;
    ability.held = input.ability;
    ability.cooldown = ability.cooldown.saturating_sub(1);

    // (1) Wish direction, length <= 1.
    let (sin, cos) = input.yaw.sin_cos();
    let mx = input.move_x.clamp(-1.0, 1.0);
    let mz = input.move_z.clamp(-1.0, 1.0);
    let mut wx = cos * mx - sin * mz;
    let mut wz = -sin * mx - cos * mz;
    let len = (wx * wx + wz * wz).sqrt();
    if len > 1.0 {
        wx /= len;
        wz /= len;
    }
    let wishing = len >= 1e-6;

    // (T) A press starts the trait when its cooldown allows (plan traits D5, D6).
    let mut start = state.pos;
    if let Some(t) = trait_.filter(|_| edge && ability.cooldown == 0) {
        let facing = [-sin, -cos];
        let wish_or_facing = if wishing {
            let l = (wx * wx + wz * wz).sqrt();
            [wx / l, wz / l]
        } else {
            facing
        };
        let dash = match t {
            Trait::Dash => Some((wish_or_facing, DASH_TICKS)),
            Trait::DiagonalDash => Some((nearest_diagonal(facing, [wx, wz], wishing), DASH_TICKS)),
            Trait::Charge => Some((facing, CHARGE_TICKS)),
            Trait::Blink => {
                start = blink(start, wish_or_facing, boxes, ramps);
                None
            }
            Trait::Sprint | Trait::DoubleJump => None,
        };
        if let Some((dir, ticks)) = dash {
            ability.dir = dir;
            ability.active = ticks;
        }
        // Sprint and the double jump have none (0), so this only ever starts one.
        ability.cooldown = trait_cooldown(t);
    }

    // (2) Horizontal velocity: a running dash or charge overrides the input.
    let dashing = ability.active > 0;
    if dashing {
        let speed = match trait_ {
            Some(Trait::Charge) => CHARGE_SPEED,
            _ => DASH_SPEED,
        };
        vx = ability.dir[0] * speed;
        vz = ability.dir[1] * speed;
        ability.active -= 1;
    } else if trait_ == Some(Trait::Sprint) && input.ability && on_ground && mz > 0.0 {
        // The rook's sprint: faster, and its heading turns slowly (D8).
        let speed = (vx * vx + vz * vz).sqrt();
        let wish_heading = wz.atan2(wx);
        let heading = if speed >= 1.0 {
            turn_towards(vz.atan2(vx), wish_heading, SPRINT_TURN * dt)
        } else {
            wish_heading
        };
        let (dx, dz) = (
            heading.cos() * SPRINT_SPEED - vx,
            heading.sin() * SPRINT_SPEED - vz,
        );
        let gap = (dx * dx + dz * dz).sqrt();
        let max_step = GROUND_ACCEL * dt;
        if gap <= max_step {
            vx += dx;
            vz += dz;
        } else {
            vx += dx / gap * max_step;
            vz += dz / gap * max_step;
        }
    } else if on_ground && !wishing {
        let speed = (vx * vx + vz * vz).sqrt();
        let slowed = (speed - GROUND_FRICTION * dt).max(0.0);
        if speed > 0.0 {
            vx *= slowed / speed;
            vz *= slowed / speed;
        }
    } else if wishing {
        let accel = if on_ground { GROUND_ACCEL } else { AIR_ACCEL };
        let (dx, dz) = (wx * MAX_SPEED - vx, wz * MAX_SPEED - vz);
        let gap = (dx * dx + dz * dz).sqrt();
        let max_step = accel * dt;
        if gap <= max_step {
            vx += dx;
            vz += dz;
        } else {
            vx += dx / gap * max_step;
            vz += dz / gap * max_step;
        }
    }

    // (3) Jump, decided by the ground state at the start of the tick.
    if input.jump && on_ground {
        vy = JUMP_SPEED;
    } else if input.jump && trait_ == Some(Trait::DoubleJump) && !ability.air_jump_used {
        // The knight's one jump in the air (plan traits D9).
        vy = JUMP_SPEED;
        ability.air_jump_used = true;
    }
    // (4) Gravity, always: walking off cover falls.
    vy -= GRAVITY * dt;

    // (5) Move one axis at a time (x, z, then y), pushing the body out of
    // every box it ends up in, back to the side it came from.
    let mut pos = start;
    let mut vel = [vx, vy, vz];
    let mut landed = false;
    for axis in [0, 2, 1] {
        pos[axis] += vel[axis] * dt;
        if axis == 1 && pos[1] < 0.0 {
            pos[1] = 0.0;
            vel[1] = 0.0;
            landed = true;
        }
        // Ramps first, so a body reaching a ramp's top is already level
        // with the platform it leads to when the boxes are checked (D4).
        for r in ramps {
            let Some(h) = in_ramp(pos, r) else { continue };
            if axis == 1 {
                if vel[1] <= 0.0 {
                    pos[1] = h;
                    vel[1] = 0.0;
                    landed = true;
                }
            } else if h - pos[1] <= STEP_UP {
                // Walking up: lifted, and on the ground unless rising.
                pos[1] = h;
                if vel[1] <= 0.0 {
                    vel[1] = 0.0;
                    landed = true;
                }
            } else if vel[axis] != 0.0 {
                // Its high end or a high side: a wall (only pushed back
                // against the way the body moved on this axis).
                pos[axis] = if vel[axis] > 0.0 {
                    r.min[axis] - BODY_HALF
                } else {
                    r.max[axis] + BODY_HALF
                };
                vel[axis] = 0.0;
            }
        }
        for b in boxes {
            if !overlaps(pos, b) {
                continue;
            }
            match axis {
                1 if vel[1] <= 0.0 => {
                    pos[1] = b.max[1];
                    landed = true;
                }
                1 => pos[1] = b.min[1] - BODY_HEIGHT,
                // Back the way it moved; at rest on this axis, out of the
                // nearer face (plan wall-flicker D2).
                _ if vel[axis] > 0.0 => pos[axis] = b.min[axis] - BODY_HALF,
                _ if vel[axis] == 0.0 && pos[axis] < (b.min[axis] + b.max[axis]) / 2.0 => {
                    pos[axis] = b.min[axis] - BODY_HALF
                }
                _ => pos[axis] = b.max[axis] + BODY_HALF,
            }
            vel[axis] = 0.0;
        }
    }
    // Walking down a ramp: snap onto it rather than launch off (D4).
    if on_ground && !input.jump && !landed && vel[1] <= 0.0 {
        let below = ramps
            .iter()
            .filter_map(|r| ramp_height(pos, r))
            .chain(std::iter::once(0.0)) // the floor, so leaving a ramp's low end lands
            .filter(|&h| h <= pos[1] && h >= pos[1] - STEP_UP)
            .max_by(f32::total_cmp);
        if let Some(h) = below {
            pos[1] = h;
            vel[1] = 0.0;
            landed = true;
        }
    }
    // A dash slides along walls and ends only when fully blocked (D5).
    if dashing && (vel[0] * vel[0] + vel[2] * vel[2]).sqrt() < 1e-3 {
        ability.active = 0;
    }
    if landed {
        ability.air_jump_used = false;
    }
    let [vx, vy, vz] = vel;
    let on_ground = landed;
    MotionState {
        pos,
        vel: [vx, vy, vz],
        on_ground,
        ability,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn k2_trait_timings_hold_in_real_time() {
        // Seconds per spec (plan tick-60 D2), within half a tick at any rate.
        let half_tick = 0.5 / crate::TICK_RATE_HZ as f32;
        let secs = |n: u32| n as f32 / crate::TICK_RATE_HZ as f32;
        for (count, spec) in [
            (u32::from(CHARGE_TICKS), 0.5),
            (u32::from(CHARGE_COOLDOWN), 5.0),
            (u32::from(DASH_TICKS), 0.2),
            (u32::from(DASH_COOLDOWN), 3.0),
            (u32::from(BLINK_COOLDOWN), 10.0),
        ] {
            assert!(
                (secs(count) - spec).abs() <= half_tick,
                "{count} ticks vs {spec} s"
            );
        }
    }

    const DT: f32 = 1.0 / 30.0;

    /// The step for a duelist with no trait and no ramps (every pre-trait test).
    fn step(state: MotionState, input: &InputFrame, dt: f32, boxes: &[Aabb]) -> MotionState {
        super::step(state, input, dt, boxes, None, &[])
    }

    fn input(move_x: f32, move_z: f32, jump: bool) -> InputFrame {
        InputFrame {
            seq: 0,
            move_x,
            move_z,
            yaw: 0.0,
            pitch: 0.0,
            fire: false,
            reload: false,
            jump,
            ability: false,
            view_tick: 0,
        }
    }

    fn hspeed(s: &MotionState) -> f32 {
        (s.vel[0] * s.vel[0] + s.vel[2] * s.vel[2]).sqrt()
    }

    fn close(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} vs {b}");
    }

    /// A frame with movement input and the trait key held or not (yaw 0, facing -z).
    fn ab(move_x: f32, move_z: f32, ability: bool) -> InputFrame {
        InputFrame {
            ability,
            ..input(move_x, move_z, false)
        }
    }

    /// One tick for traits: their timings are counted in ticks, so trait
    /// tests step at the real tick rate (plan tick-60 D4).
    const T: f32 = crate::TICK_DT;

    /// One step for a duelist with trait `t`, no boxes (the physics tests' `DT`).
    fn tstep(s: MotionState, i: InputFrame, t: Trait) -> MotionState {
        super::step(s, &i, DT, &[], Some(t), &[])
    }

    /// One real tick for a duelist with trait `t`: for tests of tick-counted
    /// timings (dash, charge, cooldowns).
    fn ttick(s: MotionState, i: InputFrame, t: Trait) -> MotionState {
        super::step(s, &i, T, &[], Some(t), &[])
    }

    /// Did the frame that produced `s` start the trait (cooldown just set)?
    fn started(s: &MotionState, t: Trait) -> bool {
        s.ability.cooldown == trait_cooldown(t)
    }

    #[test]
    fn holding_the_key_starts_the_trait_once() {
        let mut s = MotionState::at_rest([0.0; 3]);
        let mut starts = 0;
        for _ in 0..10 {
            s = tstep(s, ab(0.0, 1.0, true), Trait::Dash);
            starts += started(&s, Trait::Dash) as u32;
        }
        assert_eq!(starts, 1);
        s = tstep(s, ab(0.0, 1.0, false), Trait::Dash);
        s = tstep(s, ab(0.0, 1.0, true), Trait::Dash);
        assert!(!started(&s, Trait::Dash), "still cooling down");
    }

    #[test]
    fn the_cooldown_allows_the_next_start_a_cooldown_after_the_press() {
        // Press on frame 1, release, press again on frame `again`.
        let run = |again: u32| {
            let mut s = MotionState::at_rest([0.0; 3]);
            for frame in 1..=again {
                s = ttick(s, ab(0.0, 0.0, frame == 1 || frame == again), Trait::Dash);
                if frame == 1 {
                    assert_eq!(s.ability.cooldown, DASH_COOLDOWN);
                }
            }
            started(&s, Trait::Dash)
        };
        let cooldown = u32::from(DASH_COOLDOWN);
        assert!(!run(cooldown), "one frame short: cooldown 1");
        assert!(run(cooldown + 1), "ready");
    }

    #[test]
    fn a_dash_runs_0_2_s_at_20_m_s_then_normal_movement_resumes() {
        let mut s = MotionState::at_rest([0.0; 3]);
        s = ttick(s, ab(0.0, 1.0, true), Trait::Dash);
        assert_eq!(s.ability.active, DASH_TICKS - 1);
        for _ in 1..DASH_TICKS {
            s = ttick(s, ab(0.0, 1.0, false), Trait::Dash);
        }
        assert_eq!(s.ability.active, 0);
        close(s.pos[2], -4.0);
        close(s.vel[2], -20.0);
        // The next frame obeys the normal rules: accel clamp with input, friction without.
        close(
            hspeed(&ttick(s, ab(0.0, 1.0, false), Trait::Dash)),
            20.0 - GROUND_ACCEL * T,
        );
        close(
            hspeed(&ttick(s, ab(0.0, 0.0, false), Trait::Dash)),
            20.0 - GROUND_FRICTION * T,
        );
    }

    #[test]
    fn the_queen_dashes_along_the_input_or_the_facing() {
        let dir = |i: InputFrame| {
            let s = tstep(MotionState::at_rest([0.0; 3]), i, Trait::Dash);
            [s.ability.dir[0], s.ability.dir[1]]
        };
        assert_eq!(dir(ab(0.0, 0.0, true)), [0.0, -1.0], "no input: facing");
        assert_eq!(dir(ab(1.0, 0.0, true)), [1.0, 0.0], "strafe right: +x");
        let d = dir(ab(1.0, 1.0, true));
        close(d[0], std::f32::consts::FRAC_1_SQRT_2);
        close(d[1], -std::f32::consts::FRAC_1_SQRT_2);
    }

    #[test]
    fn a_dash_head_on_into_a_wall_stops_there() {
        let boxes = placeholder().boxes;
        let mut s = MotionState::at_rest([0.0, 0.0, -26.0]);
        s = super::step(s, &ab(0.0, 0.0, true), DT, &boxes, Some(Trait::Dash), &[]);
        for _ in 0..2 {
            s = super::step(s, &ab(0.0, 0.0, false), DT, &boxes, Some(Trait::Dash), &[]);
        }
        near(s.pos[2], -27.6);
        assert_eq!(s.ability.active, 0, "ended at the wall");
    }

    #[test]
    fn a_glancing_dash_slides_along_a_wall() {
        let boxes = placeholder().boxes;
        // Wish 30 degrees off +x towards -z.
        let (c, h) = (30.0_f32.to_radians().cos(), 30.0_f32.to_radians().sin());
        let mut s = MotionState::at_rest([19.0, 0.0, 0.0]);
        // 0.1 s of dashing: half of it.
        let frames = crate::ticks(100) as u8;
        s = super::step(s, &ab(c, h, true), T, &boxes, Some(Trait::Dash), &[]);
        for _ in 1..frames {
            s = super::step(s, &ab(c, h, false), T, &boxes, Some(Trait::Dash), &[]);
        }
        near(s.pos[0], 19.6);
        assert_eq!(s.ability.active, DASH_TICKS - frames, "still dashing");
        close(s.vel[2], -10.0);
    }

    #[test]
    fn the_bishop_dashes_along_the_diagonal_nearest_its_input() {
        let r = std::f32::consts::FRAC_1_SQRT_2;
        let dir = |i: InputFrame| {
            ttick(MotionState::at_rest([0.0; 3]), i, Trait::DiagonalDash)
                .ability
                .dir
        };
        let is = |d: [f32; 2], x: f32, z: f32| {
            close(d[0], x);
            close(d[1], z);
        };
        is(dir(ab(1.0, 1.0, true)), r, -r); // forward-right
        is(dir(ab(-1.0, 0.0, true)), -r, -r); // left only: tie, forward first
        is(dir(ab(1.0, -1.0, true)), r, r); // back-right
        is(dir(ab(0.0, 0.0, true)), -r, -r); // no input: forward-left
        let s = ttick(
            MotionState::at_rest([0.0; 3]),
            ab(1.0, 1.0, true),
            Trait::DiagonalDash,
        );
        assert_eq!(
            (s.ability.active, s.ability.cooldown),
            (DASH_TICKS - 1, DASH_COOLDOWN)
        );
    }

    #[test]
    fn the_pawn_charges_along_its_facing_only() {
        let mut s = ttick(
            MotionState::at_rest([0.0; 3]),
            ab(1.0, 0.0, true),
            Trait::Charge,
        );
        assert_eq!(
            (s.ability.active, s.ability.cooldown),
            (CHARGE_TICKS - 1, CHARGE_COOLDOWN)
        );
        assert_eq!(s.ability.dir, [-0.0, -1.0]);
        for _ in 1..CHARGE_TICKS {
            s = ttick(s, ab(1.0, 0.0, false), Trait::Charge);
        }
        assert_eq!(s.ability.active, 0);
        close(s.pos[0], 0.0);
        close(s.pos[2], -7.0);
        close(hspeed(&s), 14.0);
    }

    #[test]
    fn the_king_blinks_one_square_along_its_input() {
        let s = ttick(
            MotionState::at_rest([0.0; 3]),
            ab(0.0, 0.0, true),
            Trait::Blink,
        );
        close(s.pos[2], -4.0);
        close(s.pos[0], 0.0);
        assert_eq!(s.vel, [0.0; 3]);
        assert_eq!((s.ability.cooldown, s.ability.active), (BLINK_COOLDOWN, 0));
        // Strafing right: blinks along +x, and the tick's normal acceleration
        // (GROUND_ACCEL × T m/s) adds its own distance over the tick.
        let s = ttick(
            MotionState::at_rest([0.0; 3]),
            ab(1.0, 0.0, true),
            Trait::Blink,
        );
        close(s.pos[0], 4.0 + GROUND_ACCEL * T * T);
    }

    #[test]
    fn a_blink_stops_before_walls_and_never_crosses_them() {
        let boxes = placeholder().boxes;
        let blink = |from: [f32; 3]| {
            let s = MotionState {
                on_ground: from[1] == 0.0,
                ..MotionState::at_rest(from)
            };
            super::step(s, &ab(0.0, 0.0, true), DT, &boxes, Some(Trait::Blink), &[])
        };
        let clear = |s: &MotionState| boxes.iter().all(|b| !overlaps(s.pos, b));
        // A wall 2 m ahead: stops flush or just short of it.
        let s = blink([0.0, 0.0, -25.6]);
        assert!(clear(&s));
        assert!(
            s.pos[2] >= -27.6 - 1e-4 && s.pos[2] <= -27.4,
            "{}",
            s.pos[2]
        );
        // 4 m would end past the 1 m wall: it never crosses.
        let s = blink([0.0, 0.0, -26.5]);
        assert!(clear(&s));
        assert!(s.pos[2] > -28.0, "{}", s.pos[2]);
        // In the air over low cover: lands the blink above it, clear.
        let s = blink([12.0, 2.0, 19.0]);
        close(s.pos[2], 15.0);
        assert!(clear(&s));
        assert!(s.pos[1] > 1.2);
    }

    #[test]
    fn the_knight_jumps_once_more_in_the_air_until_it_lands() {
        let jump = |s, t| tstep(s, input(0.0, 0.0, true), t);
        let fall = |s, t| tstep(s, input(0.0, 0.0, false), t);
        let after_jump = JUMP_SPEED - GRAVITY * DT;
        // A ground jump never spends the air jump.
        let mut s = jump(MotionState::at_rest([0.0; 3]), Trait::DoubleJump);
        close(s.vel[1], after_jump);
        assert!(!s.ability.air_jump_used);
        for _ in 0..5 {
            s = fall(s, Trait::DoubleJump);
        }
        // In the air: one more jump.
        s = jump(s, Trait::DoubleJump);
        close(s.vel[1], after_jump);
        assert!(s.ability.air_jump_used);
        // A third press does nothing.
        let vy = s.vel[1];
        s = jump(s, Trait::DoubleJump);
        close(s.vel[1], vy - GRAVITY * DT);
        // Landing gives it back.
        while !s.on_ground {
            s = fall(s, Trait::DoubleJump);
        }
        assert!(!s.ability.air_jump_used);
        // Other pieces get no air jump.
        let mut s = jump(MotionState::at_rest([0.0; 3]), Trait::Dash);
        s = fall(s, Trait::Dash);
        let vy = s.vel[1];
        close(jump(s, Trait::Dash).vel[1], vy - GRAVITY * DT);
    }

    /// Angle in degrees between the horizontal velocity and (x, z).
    fn heading_off(s: &MotionState, x: f32, z: f32) -> f32 {
        let dot = (s.vel[0] * x + s.vel[2] * z) / (hspeed(s) * (x * x + z * z).sqrt());
        dot.clamp(-1.0, 1.0).acos().to_degrees()
    }

    #[test]
    fn the_rook_sprints_to_13_m_s_and_eases_back_when_it_lets_go() {
        let mut s = MotionState::at_rest([0.0; 3]);
        for expected in [2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 13.0, 13.0] {
            s = tstep(s, ab(0.0, 1.0, true), Trait::Sprint);
            close(hspeed(&s), expected);
        }
        for expected in [11.0, 9.0, 8.0] {
            s = tstep(s, ab(0.0, 1.0, false), Trait::Sprint);
            close(hspeed(&s), expected);
        }
    }

    #[test]
    fn a_sprint_turns_at_most_90_degrees_a_second() {
        let running = MotionState {
            vel: [0.0, 0.0, -13.0],
            ..MotionState::at_rest([0.0; 3])
        };
        // Facing +x (yaw -90 degrees), forward held: the wish is 90 degrees off.
        let turn = InputFrame {
            yaw: -std::f32::consts::FRAC_PI_2,
            ..ab(0.0, 1.0, true)
        };
        let s = tstep(running, turn.clone(), Trait::Sprint);
        let off = heading_off(&s, 0.0, -1.0);
        assert!((off - 3.0).abs() < 0.01, "{off}");
        // A full reversal turns 3 degrees too.
        let back = InputFrame {
            yaw: std::f32::consts::PI,
            ..ab(0.0, 1.0, true)
        };
        let off = heading_off(&tstep(running, back, Trait::Sprint), 0.0, -1.0);
        assert!((off - 3.0).abs() < 0.01, "{off}");
        // Below 1 m/s it takes the wish heading at once.
        let s = tstep(MotionState::at_rest([0.0; 3]), turn, Trait::Sprint);
        assert!(heading_off(&s, 1.0, 0.0) < 0.01);
    }

    #[test]
    fn sprint_needs_forward_input_and_the_ground() {
        // Strafing only: the normal 8 m/s cap.
        let mut s = MotionState::at_rest([0.0; 3]);
        for _ in 0..10 {
            s = tstep(s, ab(1.0, 0.0, true), Trait::Sprint);
        }
        close(hspeed(&s), 8.0);
        // In the air: air control pulls 13 m/s back towards 8.
        let flying = MotionState {
            pos: [0.0, 3.0, 0.0],
            vel: [0.0, 0.0, -13.0],
            on_ground: false,
            ability: AbilityState::default(),
        };
        close(
            hspeed(&tstep(flying, ab(0.0, 1.0, true), Trait::Sprint)),
            12.5,
        );
    }

    #[test]
    fn traits_without_a_cooldown_never_set_one() {
        for t in [Trait::Sprint, Trait::DoubleJump] {
            let s = tstep(MotionState::at_rest([0.0; 3]), ab(0.0, 1.0, true), t);
            assert_eq!((s.ability.cooldown, s.ability.active), (0, 0), "{t:?}");
        }
    }

    #[test]
    fn a_knight_that_walked_off_a_ledge_still_has_its_air_jump() {
        let falling = MotionState {
            pos: [0.0, 1.2, 0.0],
            vel: [0.0, 0.0, 0.0],
            on_ground: false,
            ability: AbilityState::default(),
        };
        let s = tstep(falling, input(0.0, 0.0, true), Trait::DoubleJump);
        close(s.vel[1], JUMP_SPEED - GRAVITY * DT);
        assert!(s.ability.air_jump_used);
    }

    // ---- ramps (plan ramps M1-M12) ----

    /// The plan's test ramp: x -1..1, z -2..2, rising to 0.9 at z = -2.
    const RAMP: Ramp = Ramp {
        min: [-1.0, 0.0, -2.0],
        max: [1.0, 0.9, 2.0],
        rise: Rise::NegZ,
    };
    /// A platform continuing the ramp's high end.
    const PLATFORM: Aabb = Aabb {
        min: [-1.0, 0.0, -6.0],
        max: [1.0, 0.9, -2.0],
    };

    fn rstep(s: MotionState, i: &InputFrame, boxes: &[Aabb], t: Option<Trait>) -> MotionState {
        super::step(s, i, DT, boxes, t, &[RAMP])
    }

    /// The ramp's height under a body at `z` (its footprint's high edge).
    fn under(z: f32) -> f32 {
        RAMP.surface(0.0, (z - BODY_HALF).max(-2.0))
    }

    fn standing(pos: [f32; 3]) -> MotionState {
        MotionState::at_rest(pos)
    }

    #[test]
    fn m1_walking_up_a_ramp_onto_a_platform() {
        let mut s = standing([0.0, 0.0, 3.0]);
        while s.pos[2] > -4.0 {
            s = rstep(s, &input(0.0, 1.0, false), &[PLATFORM], None);
            assert!(s.on_ground, "on the ground at z {}", s.pos[2]);
            if s.pos[2] - BODY_HALF < 2.0 && s.pos[2] > -2.4 {
                near(s.pos[1], under(s.pos[2]));
            }
        }
        assert!(s.pos[2] < -2.4);
        near(s.pos[1], 0.9);
    }

    #[test]
    fn m2_walking_down_a_ramp_stays_on_the_ground() {
        let mut s = standing([0.0, 0.9, -2.5]);
        for _ in 0..40 {
            s = rstep(s, &input(0.0, -1.0, false), &[PLATFORM], None);
            assert!(s.on_ground, "on the ground at z {}", s.pos[2]);
            if s.pos[2] > -2.4 && s.pos[2] - BODY_HALF < 2.0 {
                near(s.pos[1], under(s.pos[2]));
            }
        }
        assert!(s.pos[2] > 2.4);
        near(s.pos[1], 0.0);
    }

    #[test]
    fn m3_the_high_end_blocks_like_a_wall() {
        let mut s = standing([0.0, 0.0, -3.0]);
        for _ in 0..20 {
            s = rstep(s, &input(0.0, -1.0, false), &[], None);
        }
        assert!((s.pos[2] - (-2.4)).abs() < 1e-3, "{}", s.pos[2]);
        assert_eq!(s.vel[2], 0.0);
        near(s.pos[1], 0.0);
    }

    #[test]
    fn m4_a_high_side_blocks_like_a_wall() {
        let mut s = standing([3.0, 0.0, -1.5]);
        for _ in 0..20 {
            s = rstep(s, &input(-1.0, 0.0, false), &[], None);
        }
        assert!((s.pos[0] - 1.4).abs() < 1e-3, "{}", s.pos[0]);
        near(s.pos[1], 0.0);
    }

    #[test]
    fn m5_falling_onto_a_ramp_lands_on_its_surface() {
        let mut s = MotionState {
            on_ground: false,
            ..standing([0.0, 2.0, 0.0])
        };
        for _ in 0..30 {
            s = rstep(s, &input(0.0, 0.0, false), &[], None);
        }
        assert!(s.on_ground);
        near(s.pos[1], 0.54);
    }

    #[test]
    fn m6_a_jump_leaves_the_ramp() {
        let s = rstep(
            standing([0.0, 0.45, 0.4]),
            &input(0.0, 0.0, true),
            &[],
            None,
        );
        assert!(!s.on_ground);
        assert!(s.pos[1] > 0.45);
    }

    #[test]
    fn m7_boxes_still_need_a_jump() {
        let step_box = Aabb {
            min: [-1.0, 0.0, -2.0],
            max: [1.0, 0.3, 2.0],
        };
        let mut s = standing([0.0, 0.0, 3.0]);
        for _ in 0..20 {
            s = super::step(s, &input(0.0, 1.0, false), DT, &[step_box], None, &[]);
        }
        near(s.pos[2], 2.4);
        near(s.pos[1], 0.0);
    }

    #[test]
    fn m8_a_dash_climbs_a_ramp() {
        let mut s = rstep(
            standing([0.0, 0.0, 3.0]),
            &ab(0.0, 0.0, true),
            &[],
            Some(Trait::Dash),
        );
        for _ in 0..5 {
            s = rstep(s, &ab(0.0, 0.0, false), &[], Some(Trait::Dash));
        }
        close(s.pos[2], -1.0);
        near(s.pos[1], under(-1.0));
        assert!(s.on_ground);
    }

    #[test]
    fn m9_a_blink_follows_a_ramp_up_and_stops_at_its_high_end() {
        let s = rstep(
            standing([0.0, 0.0, 2.5]),
            &ab(0.0, 0.0, true),
            &[],
            Some(Trait::Blink),
        );
        close(s.pos[2], -1.5);
        near(s.pos[1], 0.8775);
        // From behind the high end (no platform): stops before it, on the floor.
        let s = rstep(
            standing([0.0, 0.0, -5.0]),
            &InputFrame {
                yaw: std::f32::consts::PI,
                ..ab(0.0, 0.0, true)
            },
            &[],
            Some(Trait::Blink),
        );
        assert!(s.pos[2] <= -2.4 + 1e-3, "{}", s.pos[2]);
        near(s.pos[1], 0.0);
    }

    #[test]
    fn walking_off_a_low_box_lands_on_the_floor_and_off_a_tall_one_falls() {
        let low = Aabb {
            min: [-1.0, 0.0, -1.0],
            max: [1.0, 0.3, 1.0],
        };
        let tall = Aabb {
            max: [1.0, 0.5, 1.0],
            ..low
        };
        let off = |b: Aabb| {
            let mut s = standing([0.0, b.max[1], 0.0]);
            while s.pos[2] > -1.4 {
                s = super::step(s, &input(0.0, 1.0, false), DT, &[b], None, &[]);
            }
            s
        };
        let s = off(low);
        assert!(s.on_ground);
        near(s.pos[1], 0.0);
        let s = off(tall);
        assert!(!s.on_ground, "0.5 m is more than STEP_UP: a fall");
    }

    #[test]
    fn a_ramp_rising_along_x_is_walked_up_too() {
        let ramp = Ramp {
            min: [-2.0, 0.0, -1.0],
            max: [2.0, 0.9, 1.0],
            rise: Rise::PosX,
        };
        // Facing +x (yaw -90 degrees), walking forward from the low end.
        let fwd = InputFrame {
            yaw: -std::f32::consts::FRAC_PI_2,
            ..input(0.0, 1.0, false)
        };
        let mut s = standing([-3.0, 0.0, 0.0]);
        while s.pos[0] < 1.0 {
            s = super::step(s, &fwd, DT, &[], None, &[ramp]);
            assert!(s.on_ground);
        }
        near(s.pos[1], ramp.surface((s.pos[0] + BODY_HALF).min(2.0), 0.0));
    }

    #[test]
    fn over_two_ramps_the_higher_one_holds_the_body() {
        let low = Ramp {
            min: [-1.0, 0.0, -2.0],
            max: [0.0, 0.3, 2.0],
            rise: Rise::NegZ,
        };
        let mut s = MotionState {
            on_ground: false,
            ..standing([0.0, 2.0, 0.0])
        };
        for _ in 0..30 {
            s = super::step(s, &input(0.0, 0.0, false), DT, &[], None, &[low, RAMP]);
        }
        near(s.pos[1], under(0.0));
    }

    #[test]
    fn m10_the_low_part_of_a_side_can_be_stepped_onto() {
        let mut s = standing([3.0, 0.0, 1.5]);
        while s.pos[0] > 0.0 {
            s = rstep(s, &input(-1.0, 0.0, false), &[], None);
        }
        assert!(s.pos[0] < 1.0, "{}", s.pos[0]);
        assert!(s.on_ground);
        near(s.pos[1], RAMP.surface(0.0, 1.1));
    }

    #[test]
    fn m11_walking_off_a_high_side_falls() {
        let mut s = standing([0.5, under(-1.5), -1.5]);
        while s.pos[0] < 1.45 {
            s = rstep(s, &input(1.0, 0.0, false), &[], None);
        }
        s = rstep(s, &input(1.0, 0.0, false), &[], None);
        assert!(!s.on_ground);
        assert!(s.vel[1] < 0.0, "falling, no snap 0.88 m down");
        assert!(s.pos[1] < under(-1.5) && s.pos[1] > 0.5);
    }

    #[test]
    fn m12_a_rising_body_lifted_by_a_ramp_does_not_land() {
        let s = MotionState {
            pos: [0.0, 0.1, 1.0],
            vel: [0.0, 3.0, -8.0],
            on_ground: false,
            ability: AbilityState {
                air_jump_used: true,
                ..AbilityState::default()
            },
        };
        let s = rstep(s, &input(0.0, 1.0, false), &[], Some(Trait::DoubleJump));
        assert!(!s.on_ground);
        assert!(s.ability.air_jump_used);
        assert!(s.pos[1] >= RAMP.surface(0.0, 0.33) - 1e-3);
    }

    #[test]
    fn each_piece_has_its_trait() {
        use PieceKind::*;
        let traits = [Pawn, Knight, Bishop, Rook, Queen, King].map(trait_for);
        assert_eq!(
            traits,
            [
                Trait::Charge,
                Trait::DoubleJump,
                Trait::DiagonalDash,
                Trait::Sprint,
                Trait::Dash,
                Trait::Blink
            ]
        );
    }

    #[test]
    fn a_duelist_at_rest_has_its_trait_ready() {
        assert_eq!(
            MotionState::at_rest([1.0, 0.0, 2.0]).ability,
            AbilityState::default()
        );
        assert_eq!(AbilityState::default().cooldown, 0);
    }

    #[test]
    fn speed_builds_up_to_the_top_over_four_ticks() {
        let mut s = MotionState::at_rest([0.0; 3]);
        for expected in [2.0, 4.0, 6.0, 8.0, 8.0, 8.0] {
            s = step(s, &input(0.0, 1.0, false), DT, &[]);
            close(hspeed(&s), expected);
        }
        assert!(s.vel[2] < 0.0, "forward at yaw 0 is -z");
    }

    #[test]
    fn friction_stops_a_runner_in_five_ticks() {
        let mut s = MotionState {
            vel: [0.0, 0.0, -8.0],
            ..MotionState::at_rest([0.0; 3])
        };
        for expected in [6.333, 4.667, 3.0, 1.333, 0.0, 0.0] {
            s = step(s, &input(0.0, 0.0, false), DT, &[]);
            close(hspeed(&s), expected);
        }
    }

    #[test]
    fn turning_carries_momentum() {
        let s = MotionState {
            vel: [0.0, 0.0, -8.0],
            ..MotionState::at_rest([0.0; 3])
        };
        let s = step(s, &input(1.0, 0.0, false), DT, &[]);
        close(-s.vel[2], 6.586);
        close(s.vel[0], 1.414);
    }

    #[test]
    fn a_jump_rises_about_95_cm_and_lands_on_tick_19() {
        let mut s = step(
            MotionState::at_rest([0.0; 3]),
            &input(0.0, 0.0, true),
            DT,
            &[],
        );
        assert!(!s.on_ground);
        let mut apex = s.pos[1];
        let mut landed = None;
        for tick in 2..=40 {
            s = step(s, &input(0.0, 0.0, false), DT, &[]);
            apex = apex.max(s.pos[1]);
            if s.on_ground {
                landed = Some(tick);
                break;
            }
        }
        assert_eq!(landed, Some(19));
        close(apex, 0.95);
        assert!((0.9..=1.1).contains(&apex));
        assert_eq!((s.pos[1], s.vel[1]), (0.0, 0.0));
    }

    #[test]
    fn jumping_needs_the_ground_at_the_start_of_the_tick() {
        let mut s = step(
            MotionState::at_rest([0.0; 3]),
            &input(0.0, 0.0, true),
            DT,
            &[],
        );
        let vy = s.vel[1];
        s = step(s, &input(0.0, 0.0, true), DT, &[]); // in the air
        close(s.vel[1], vy - GRAVITY * DT);
        // Up to the landing tick (19): a jump frame on it does not jump.
        for _ in 3..=18 {
            s = step(s, &input(0.0, 0.0, false), DT, &[]);
        }
        s = step(s, &input(0.0, 0.0, true), DT, &[]);
        assert!(s.on_ground, "landed on tick 19 despite the jump frame");
        s = step(s, &input(0.0, 0.0, true), DT, &[]);
        assert!(!s.on_ground, "the next tick's jump frame does jump");
    }

    #[test]
    fn control_in_the_air_is_reduced() {
        let mut s = MotionState {
            on_ground: false,
            pos: [0.0, 5.0, 0.0],
            ..MotionState::at_rest([0.0; 3])
        };
        for _ in 0..6 {
            s = step(s, &input(0.0, 1.0, false), DT, &[]);
        }
        close(hspeed(&s), 3.0);
    }

    #[test]
    fn there_is_no_friction_in_the_air() {
        let s = MotionState {
            on_ground: false,
            pos: [0.0, 5.0, 0.0],
            vel: [0.0, 0.0, -8.0],
            ability: AbilityState::default(),
        };
        close(hspeed(&step(s, &input(0.0, 0.0, false), DT, &[])), 8.0);
    }

    #[test]
    fn diagonal_input_is_not_faster() {
        let mut s = MotionState::at_rest([0.0; 3]);
        for _ in 0..10 {
            s = step(s, &input(1.0, 1.0, false), DT, &[]);
        }
        assert!((hspeed(&s) - MAX_SPEED).abs() < 1e-4);
    }

    #[test]
    fn oversized_input_is_clamped() {
        let mut s = MotionState::at_rest([0.0; 3]);
        for _ in 0..10 {
            s = step(s, &input(0.0, 50.0, false), DT, &[]);
        }
        close(hspeed(&s), MAX_SPEED);
    }

    // ---- collision with the arena (plan: docs/plans/arena.md, C1-C8) ----

    use crate::arena::{placeholder, Aabb};

    fn yawed(move_x: f32, move_z: f32, yaw: f32, jump: bool) -> InputFrame {
        InputFrame {
            yaw,
            ..input(move_x, move_z, jump)
        }
    }

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} vs {b}");
    }

    #[test]
    fn walls_stop_a_runner_flush_against_them() {
        let boxes = placeholder().boxes;
        let mut s = MotionState::at_rest([0.0, 0.0, 27.0]);
        let mut hit = None;
        for tick in 1..=10 {
            s = step(s, &yawed(0.0, 1.0, std::f32::consts::PI, false), DT, &boxes);
            assert!(s.pos[2] <= 27.6 + 1e-4, "inside the wall on tick {tick}");
            if hit.is_none() && s.vel[2] == 0.0 {
                hit = Some(tick);
            }
        }
        assert_eq!(hit, Some(4));
        near(s.pos[2], 27.6);
    }

    #[test]
    fn a_runner_slides_along_a_wall() {
        let boxes = placeholder().boxes;
        let s = MotionState {
            pos: [19.6, 0.0, 0.0],
            vel: [8.0, 0.0, 8.0],
            on_ground: true,
            ability: AbilityState::default(),
        };
        let s = step(s, &input(1.0, -1.0, false), DT, &boxes);
        near(s.pos[0], 19.6);
        assert_eq!(s.vel[0], 0.0);
        assert!(s.pos[2] > 0.0 && s.vel[2] > 0.0);
    }

    #[test]
    fn a_duelist_can_stand_on_cover() {
        let boxes = placeholder().boxes;
        let mut s = MotionState::at_rest([12.0, 1.2, 16.0]);
        for _ in 0..10 {
            s = step(s, &input(0.0, 0.0, false), DT, &boxes);
        }
        near(s.pos[1], 1.2);
        assert!(s.on_ground);
    }

    #[test]
    fn walking_off_cover_falls() {
        let boxes = placeholder().boxes;
        let mut s = MotionState::at_rest([12.0, 1.2, 16.0]);
        let mut fell = false;
        for _ in 0..30 {
            s = step(s, &input(1.0, 0.0, false), DT, &boxes);
            if s.pos[0] > 13.4 && !s.on_ground {
                fell = true;
            }
        }
        assert!(fell);
        assert_eq!((s.pos[1], s.on_ground), (0.0, true), "landed on the floor");
    }

    #[test]
    fn low_cover_is_too_high_to_jump_onto() {
        let boxes = placeholder().boxes;
        let cover = Aabb::centred([12.0, 0.6, 16.0], [2.0, 1.2, 2.0]);
        let mut s = MotionState::at_rest([12.0, 0.0, 18.0]);
        for _ in 0..60 {
            let jump = s.on_ground;
            s = step(s, &input(0.0, 1.0, jump), DT, &boxes);
            let overlaps = (0..3).all(|i| {
                let (lo, hi) = match i {
                    1 => (s.pos[1], s.pos[1] + BODY_HEIGHT),
                    _ => (s.pos[i] - BODY_HALF, s.pos[i] + BODY_HALF),
                };
                lo < cover.max[i] && hi > cover.min[i]
            });
            assert!(!overlaps, "inside the cover at {:?}", s.pos);
            assert!(s.pos[1] < 1.2, "on top of the cover at {:?}", s.pos);
        }
    }

    #[test]
    fn a_ceiling_stops_a_jump() {
        let ceiling = [Aabb {
            min: [-2.0, 2.5, -2.0],
            max: [2.0, 3.0, 2.0],
        }];
        let mut s = step(
            MotionState::at_rest([0.0; 3]),
            &input(0.0, 0.0, true),
            DT,
            &ceiling,
        );
        for _ in 2..=5 {
            s = step(s, &input(0.0, 0.0, false), DT, &ceiling);
        }
        near(s.pos[1], 0.7);
        assert_eq!(s.vel[1], 0.0);
        let s = step(s, &input(0.0, 0.0, false), DT, &ceiling);
        assert!(s.pos[1] < 0.7, "falls back");
    }

    #[test]
    fn gravity_on_the_ground_keeps_a_duelist_on_it() {
        let mut s = MotionState::at_rest([0.0; 3]);
        for _ in 0..5 {
            s = step(s, &input(0.0, 0.0, false), DT, &[]);
            assert_eq!((s.pos[1], s.vel[1], s.on_ground), (0.0, 0.0, true));
        }
    }
}

/// Plan wall-flicker D3 (M3): a duelist against any face of a real arena
/// stays flush with it, standing, pushing in or sliding along.
#[cfg(test)]
mod wall_flicker {
    use super::*;
    use crate::{arena, TICK_DT};

    fn toward(dx: f32, dz: f32) -> InputFrame {
        // At yaw 0 the wish is (move_x, -move_z).
        InputFrame {
            seq: 0,
            move_x: dx,
            move_z: -dz,
            yaw: 0.0,
            pitch: 0.0,
            fire: false,
            reload: false,
            jump: false,
            ability: false,
            view_tick: 0,
        }
    }

    fn on_ramp(p: [f32; 3], r: &Ramp) -> bool {
        p[0] - BODY_HALF < r.max[0]
            && p[0] + BODY_HALF > r.min[0]
            && p[2] - BODY_HALF < r.max[2]
            && p[2] + BODY_HALF > r.min[2]
    }

    fn check(arena: arena::Arena) {
        let (mut total, mut tested) = (0, 0);
        let mut failures = Vec::new();
        for (i, b) in arena.boxes.iter().enumerate() {
            if b.max[1] <= 0.0 || b.min[1] >= BODY_HEIGHT {
                continue; // never touches a body on the floor
            }
            for normal in [0usize, 2] {
                for out in [-1.0f32, 1.0] {
                    total += 1;
                    let tangent = 2 - normal;
                    let mut start = [0.0f32; 3];
                    start[normal] = if out < 0.0 {
                        b.min[normal] - BODY_HALF
                    } else {
                        b.max[normal] + BODY_HALF
                    };
                    start[tangent] = (b.min[tangent] + b.max[tangent]) / 2.0;
                    let blocked = arena
                        .boxes
                        .iter()
                        .enumerate()
                        .any(|(j, o)| j != i && overlaps(start, o))
                        || arena.ramps.iter().any(|r| on_ramp(start, r));
                    if blocked {
                        continue;
                    }
                    tested += 1;
                    let mut into = [0.0f32; 2];
                    into[normal / 2] = -out;
                    let along = |s: f32| {
                        let mut d = [0.0f32; 2];
                        d[tangent / 2] = s;
                        toward(d[0], d[1])
                    };
                    let cases = [
                        ("standing", toward(0.0, 0.0), true),
                        ("into", toward(into[0], into[1]), true),
                        ("along+", along(1.0), false),
                        ("along-", along(-1.0), false),
                    ];
                    for (what, frame, flat) in cases {
                        let mut s = MotionState::at_rest(start);
                        for t in 0..crate::ticks(1000) {
                            s = step(s, &frame, TICK_DT, &arena.boxes, None, &arena.ramps);
                            let off = (s.pos[normal] - start[normal]).abs();
                            if off > 0.01 || (flat && s.pos[1] > start[1]) {
                                failures.push(format!(
                                    "{} box {i} axis {normal} out {out} {what}: tick {t} at {:?}",
                                    arena.name, s.pos
                                ));
                                break;
                            }
                        }
                    }
                }
            }
        }
        assert!(tested * 3 > total, "{tested} of {total} faces tested");
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// Box x 0..2 (floor to 2 m, z -5..5); a body at rest with its right
    /// side `overlap` metres inside the box's x min face.
    fn sliver(overlap: f32) -> (MotionState, Vec<Aabb>) {
        let b = Aabb {
            min: [0.0, 0.0, -5.0],
            max: [2.0, 2.0, 5.0],
        };
        (
            MotionState::at_rest([-BODY_HALF + overlap, 0.0, 0.0]),
            vec![b],
        )
    }

    #[test]
    fn m1_an_overlap_thinner_than_the_tolerance_is_touching() {
        let (s, boxes) = sliver(5e-5);
        let after = step(s, &toward(0.0, 0.0), TICK_DT, &boxes, None, &[]);
        assert_eq!(after.pos, s.pos);
    }

    #[test]
    fn m1b_an_overlap_thicker_than_the_tolerance_is_pushed_out() {
        let (s, boxes) = sliver(2e-4);
        let after = step(s, &toward(0.0, 0.0), TICK_DT, &boxes, None, &[]);
        assert_ne!(after.pos[0], s.pos[0]);
    }

    /// A body at rest (zero velocity) with its centre at x `cx`, inside a
    /// box spanning x `x0..x1`, after one step with no input.
    fn pushed_from_rest(cx: f32, x0: f32, x1: f32) -> f32 {
        let b = Aabb {
            min: [x0, 0.0, -5.0],
            max: [x1, 2.0, 5.0],
        };
        step(
            MotionState::at_rest([cx, 0.0, 0.0]),
            &toward(0.0, 0.0),
            TICK_DT,
            &[b],
            None,
            &[],
        )
        .pos[0]
    }

    #[test]
    fn m2_at_zero_velocity_a_body_goes_to_the_nearer_face() {
        assert_eq!(pushed_from_rest(0.2, 0.0, 2.0), -BODY_HALF);
        assert_eq!(pushed_from_rest(1.8, 0.0, 2.0), 2.0 + BODY_HALF);
    }

    #[test]
    fn m2b_past_a_thin_walls_middle_it_lands_on_the_far_side() {
        assert_eq!(pushed_from_rest(0.15, 0.0, 0.2), 0.2 + BODY_HALF);
    }

    #[test]
    fn m3_crypt() {
        check(arena::crypt());
    }

    #[test]
    fn m3_courtyard() {
        check(arena::courtyard());
    }
}
