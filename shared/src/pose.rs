//! The **Body pose** (plan hitbox-pose, ADR-0011): a duelist's hop, lean and
//! squash/stretch, stepped by the server once per tick from its motion, kept
//! quantized so the hitbox, the rewind, the snapshot and the drawing all use
//! the same numbers.

use serde::{Deserialize, Serialize};

use crate::chess::PieceKind;
use crate::movement::{MotionState, JUMP_SPEED, MAX_SPEED};
use crate::{ticks, TICK_DT};

/// A pawn's hop height at full speed, m (body-animation D2).
pub const HOP_HEIGHT: f32 = 0.1;
/// A pawn's hops per second at full speed (body-animation D3).
pub const HOP_HZ: f32 = 2.5;
/// A pawn's lean at full speed, rad (10 degrees).
pub const MAX_LEAN: f32 = 10.0 * std::f32::consts::PI / 180.0;
/// The hop byte's range, m, and the lean bytes' range, rad (plan duel-board-animations D3): room for the knight's
/// gallop and the queen's lean.
pub const HOP_RANGE: f32 = 0.2;
pub const LEAN_RANGE: f32 = 15.0 * std::f32::consts::PI / 180.0;
/// Standing still, a duelist breathes (plan duel-board-animations D4): a bob, m, and a height change, fraction,
/// over a period of ticks; it fades in below this fraction of full speed.
pub const BREATH_BOB: f32 = 0.01;
pub const BREATH_SQUASH: f32 = 0.015;
const BREATH_TICKS: u32 = ticks(4000);
const BREATH_BELOW: f32 = 0.15;
/// Squash on landing and stretch while rising, fraction of the height.
pub const MAX_SQUASH: f32 = 0.12;
pub const MAX_STRETCH: f32 = 0.12;
/// Landing squash per m/s of fall speed.
const SQUASH_PER_FALL_SPEED: f32 = 0.015;
/// A landing squash recovers linearly over this many ticks (150 ms).
const SQUASH_RECOVERY_TICKS: u32 = ticks(150);

/// How much of the gap to its target the eased velocity and lean close per
/// tick: 20% per 60 Hz frame, as the client's feel did (body-animation D4).
fn ease() -> f32 {
    1.0 - 0.8_f32.powf(TICK_DT * 60.0)
}

/// How a piece moves (plan duel-board-animations D2): its hop at full speed, the lean towards its motion, a forward
/// pitch while moving, and how much of the landing squash and rising stretch it shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub hop: f32,
    pub hop_hz: f32,
    pub lean: f32,
    pub pitch: f32,
    pub squash: f32,
}

/// Each piece's **Style**: the pawn's is the original feel.
pub fn style_for(kind: PieceKind) -> Style {
    let deg = |d: f32| d.to_radians();
    let s = |hop, hop_hz, lean: f32, pitch: f32, squash| Style {
        hop,
        hop_hz,
        lean: deg(lean),
        pitch: deg(pitch),
        squash,
    };
    match kind {
        PieceKind::Pawn => s(HOP_HEIGHT, HOP_HZ, 10.0, 0.0, 1.0),
        // A gallop: taller and slower, pitched forward.
        PieceKind::Knight => s(0.18, 1.8, 10.0, 4.0, 1.0),
        PieceKind::Bishop => s(0.05, 2.5, 13.0, 0.0, 1.0),
        // A glide: only a slight bob.
        PieceKind::Rook => s(0.015, 3.0, 8.0, 0.0, 1.0),
        PieceKind::Queen => s(0.08, 3.2, 15.0, 0.0, 1.0),
        PieceKind::King => s(0.06, 2.0, 10.0, 0.0, 0.0),
    }
}

/// A **Body pose**, quantized (plan hitbox-pose D3): what the hitbox, the
/// rewind, the snapshot and the drawing all use. The default is at rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Pose {
    /// Lift off the feet: 0..=255 is 0..=`HOP_RANGE`.
    pub hop: u8,
    /// Tilt of the top towards the facing: -127..=127 is +-`LEAN_RANGE`.
    pub forward: i8,
    /// Tilt of the top towards the body's right: -127..=127 is +-`LEAN_RANGE`.
    pub right: i8,
    /// Height scale: -127..=127 is 1 -+ `MAX_SQUASH` (squash < 0 < stretch).
    pub squash: i8,
}

fn quantize_signed(v: f32, max: f32) -> i8 {
    (127.0 * v / max).round().clamp(-127.0, 127.0) as i8
}

impl Pose {
    /// The pose of these values (offset m, leans rad, height scale), rounded.
    pub fn quantize(offset_y: f32, forward: f32, right: f32, scale_y: f32) -> Self {
        Self {
            hop: (255.0 * offset_y / HOP_RANGE).round().clamp(0.0, 255.0) as u8,
            forward: quantize_signed(forward, LEAN_RANGE),
            right: quantize_signed(right, LEAN_RANGE),
            squash: quantize_signed(scale_y - 1.0, MAX_SQUASH),
        }
    }

    /// Lift off the feet, m.
    pub fn offset_y(&self) -> f32 {
        f32::from(self.hop) / 255.0 * HOP_RANGE
    }

    /// Tilt of the top towards the facing, rad.
    pub fn forward_rad(&self) -> f32 {
        f32::from(self.forward) / 127.0 * LEAN_RANGE
    }

    /// Tilt of the top towards the body's right, rad.
    pub fn right_rad(&self) -> f32 {
        f32::from(self.right) / 127.0 * LEAN_RANGE
    }

    /// Height scale.
    pub fn scale_y(&self) -> f32 {
        1.0 + f32::from(self.squash) / 127.0 * MAX_SQUASH
    }

    /// Width scale: the volume is kept.
    pub fn scale_xz(&self) -> f32 {
        1.0 / self.scale_y().sqrt()
    }
}

/// The pose's running state for one duelist (plan hitbox-pose D2), in its
/// piece's **Style** (a pawn's by default). A new one is at rest.
#[derive(Debug, Clone)]
pub struct PoseState {
    style: Style,
    /// Ticks into the breath (plan duel-board-animations D4).
    breath: u32,
    /// Eased horizontal velocity, m/s.
    vx: f32,
    vz: f32,
    phase: f32,
    forward: f32,
    right: f32,
    airborne: bool,
    fall_speed: f32,
    squash: f32,
    squash_left: u32,
    pose: Pose,
}

impl Default for PoseState {
    fn default() -> Self {
        Self::for_piece(PieceKind::Pawn)
    }
}

impl PoseState {
    /// A new state at rest, moving in `kind`'s style.
    pub fn for_piece(kind: PieceKind) -> Self {
        Self {
            style: style_for(kind),
            breath: 0,
            vx: 0.0,
            vz: 0.0,
            phase: 0.0,
            forward: 0.0,
            right: 0.0,
            airborne: false,
            fall_speed: 0.0,
            squash: 0.0,
            squash_left: 0,
            pose: Pose::default(),
        }
    }

    /// The pose of the last step (at rest before the first).
    pub fn pose(&self) -> Pose {
        self.pose
    }

    /// One server tick from the duelist's motion and facing: its new pose.
    /// Non-finite input leaves everything as it was.
    pub fn step(&mut self, motion: &MotionState, yaw: f32) -> Pose {
        if !yaw.is_finite() || !motion.vel.iter().all(|v| v.is_finite()) {
            return self.pose;
        }
        let k = ease();
        self.vx += (motion.vel[0] - self.vx) * k;
        self.vz += (motion.vel[2] - self.vz) * k;
        let speed01 = (self.vx.hypot(self.vz) / MAX_SPEED).min(1.0);

        // Lean towards the motion, along the facing (-sin, -cos) and its right.
        let (s, c) = yaw.sin_cos();
        let fwd = -(self.vx * s + self.vz * c);
        let side = self.vx * c - self.vz * s;
        let st = self.style;
        let target = |v: f32| (st.lean * v / MAX_SPEED).clamp(-st.lean, st.lean);
        // A pitch forward while moving (the knight's gallop), on top of the lean.
        self.forward += (target(fwd) + st.pitch * speed01 - self.forward) * k;
        self.right += (target(side) - self.right) * k;
        self.breath = (self.breath + 1) % BREATH_TICKS;

        // Hop on the ground; stretch rising, squash on landing.
        let vy = motion.vel[1];
        let (offset_y, scale_y) = if !motion.on_ground {
            self.airborne = true;
            self.fall_speed = (-vy).max(0.0);
            (
                0.0,
                1.0 + st.squash * MAX_STRETCH * (vy / JUMP_SPEED).clamp(0.0, 1.0),
            )
        } else {
            if self.airborne {
                // The landing tick shows the full squash.
                self.airborne = false;
                self.squash = st.squash * MAX_SQUASH.min(SQUASH_PER_FALL_SPEED * self.fall_speed);
                self.squash_left = SQUASH_RECOVERY_TICKS;
                self.phase = 0.0;
            } else {
                self.squash_left = self.squash_left.saturating_sub(1);
            }
            let landing = self.squash * self.squash_left as f32 / SQUASH_RECOVERY_TICKS as f32;
            self.phase += std::f32::consts::PI * st.hop_hz * TICK_DT * speed01;
            // Standing still: breathe (a bob and a height change), fading in as it slows down.
            let still = (1.0 - speed01 / BREATH_BELOW).clamp(0.0, 1.0);
            let a = std::f32::consts::TAU * self.breath as f32 / BREATH_TICKS as f32;
            (
                st.hop * speed01 * self.phase.sin().abs()
                    + still * BREATH_BOB * 0.5 * (1.0 - a.cos()),
                1.0 - landing + still * BREATH_SQUASH * a.sin(),
            )
        };
        self.pose = Pose::quantize(offset_y, self.forward, self.right, scale_y);
        self.pose
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chess::PieceKind;
    use crate::movement::{MotionState, JUMP_SPEED, MAX_SPEED};
    use std::f32::consts::FRAC_PI_2;

    fn moving(vel: [f32; 3], on_ground: bool) -> MotionState {
        MotionState {
            vel,
            on_ground,
            ..MotionState::at_rest([0.0; 3])
        }
    }

    /// `n` ticks of the same motion; every pose.
    fn run(s: &mut PoseState, m: &MotionState, yaw: f32, n: usize) -> Vec<Pose> {
        (0..n).map(|_| s.step(m, yaw)).collect()
    }

    #[test]
    fn p1_standing_still_breathes() {
        // No lean; a 0..1 cm bob and a +-1.5% height over the breath's 4 s period.
        let mut s = PoseState::default();
        let poses = run(&mut s, &MotionState::at_rest([0.0; 3]), 0.3, 4 * 60);
        assert!(
            poses.iter().all(|p| p.forward == 0 && p.right == 0),
            "{poses:?}"
        );
        let hops: Vec<f32> = poses.iter().map(|p| p.offset_y()).collect();
        let scales: Vec<f32> = poses.iter().map(|p| p.scale_y()).collect();
        let max = |v: &[f32]| v.iter().cloned().fold(f32::MIN, f32::max);
        let min = |v: &[f32]| v.iter().cloned().fold(f32::MAX, f32::min);
        assert!(
            min(&hops) >= 0.0 && max(&hops) <= BREATH_BOB + 0.001,
            "{hops:?}"
        );
        assert!(max(&hops) >= BREATH_BOB - 0.001, "{hops:?}");
        assert!(
            (max(&scales) - (1.0 + BREATH_SQUASH)).abs() < 0.002,
            "{scales:?}"
        );
        assert!(
            (min(&scales) - (1.0 - BREATH_SQUASH)).abs() < 0.002,
            "{scales:?}"
        );
        // A breath later it is back where it began.
        let again = run(&mut s, &MotionState::at_rest([0.0; 3]), 0.3, 1);
        assert_eq!(again[0], poses[0], "{:?}", &poses[..3]);
    }

    #[test]
    fn p2_walking_forward_leans_forward_and_hops() {
        // Yaw 0 faces -z: forward is -z.
        let mut s = PoseState::default();
        let poses = run(&mut s, &moving([0.0, 0.0, -MAX_SPEED], true), 0.0, 120);
        let last = poses[119];
        assert!((last.forward_rad() - MAX_LEAN).abs() < 0.01, "{last:?}");
        assert_eq!(last.right, 0);
        let hops: Vec<f32> = poses[60..].iter().map(|p| p.offset_y()).collect();
        let peaks = hops
            .windows(3)
            .filter(|w| w[1] >= w[0] && w[1] > w[2] && w[1] >= HOP_HEIGHT * 0.9)
            .count();
        assert!(peaks >= 2, "{hops:?}");
        assert!(
            hops.iter().cloned().fold(f32::MAX, f32::min) <= 0.01,
            "{hops:?}"
        );
        assert!(hops.iter().all(|h| *h <= HOP_HEIGHT + 0.001), "{hops:?}");
    }

    #[test]
    fn p3_the_lean_follows_the_facing() {
        // Yaw 0: its right is +x.
        let mut s = PoseState::default();
        let p = *run(&mut s, &moving([MAX_SPEED, 0.0, 0.0], true), 0.0, 120)
            .last()
            .unwrap();
        assert!((p.right_rad() - MAX_LEAN).abs() < 0.01, "{p:?}");
        assert_eq!(p.forward, 0);
        // Turned to yaw PI/2 (facing -x), the same world motion is backwards.
        let mut s = PoseState::default();
        let p = *run(&mut s, &moving([MAX_SPEED, 0.0, 0.0], true), FRAC_PI_2, 120)
            .last()
            .unwrap();
        assert!((p.forward_rad() + MAX_LEAN).abs() < 0.01, "{p:?}");
        assert!(p.right.abs() <= 1, "{p:?}");
    }

    #[test]
    fn p4_stretch_rising_squash_landing_then_recover() {
        let mut s = PoseState::default();
        let rising = s.step(&moving([0.0, JUMP_SPEED, 0.0], false), 0.0);
        assert_eq!(rising.squash, 127);
        assert_eq!(rising.hop, 0);
        assert_eq!(s.step(&moving([0.0, -8.0, 0.0], false), 0.0).squash, 0);
        // Landing after falling at 8 m/s: min(0.12, 0.015 * 8) = 0.12, full squash.
        let ground = moving([0.0; 3], true);
        // (the breath, fading in at rest, may shave a step off it)
        assert!(s.step(&ground, 0.0).squash <= -125);
        let after: Vec<i8> = (0..9).map(|_| s.step(&ground, 0.0).squash).collect();
        assert!(after.windows(2).all(|w| w[1] >= w[0]), "{after:?}");
        // Recovered: only the breath's few percent are left (it fades in at rest).
        assert!(
            f32::from(after[8]).abs() / 127.0 * MAX_SQUASH <= BREATH_SQUASH + 0.001,
            "{after:?}"
        );
        assert!(after[7] < 0, "{after:?}");
    }

    #[test]
    fn p5_quantized_values_round_trip() {
        let p = Pose {
            hop: 255,
            forward: 127,
            right: -127,
            squash: 127,
        };
        // The encoding's ranges (plan duel-board-animations D3), mirrored in client/src/game/pose.ts C1.
        assert!((p.offset_y() - 0.2).abs() < 1e-6);
        assert!((p.forward_rad() - 15f32.to_radians()).abs() < 1e-6);
        assert!((p.right_rad() + 15f32.to_radians()).abs() < 1e-6);
        assert!((p.scale_y() - 1.12).abs() < 1e-6);
        assert!((p.scale_xz() - 1.0 / 1.12_f32.sqrt()).abs() < 1e-6);
        let rest = Pose::default();
        assert_eq!(
            (
                rest.offset_y(),
                rest.forward_rad(),
                rest.scale_y(),
                rest.scale_xz()
            ),
            (0.0, 0.0, 1.0, 1.0)
        );
        // A mid value comes back within half a step.
        let q = Pose::quantize(0.05, 0.1, -0.05, 0.95);
        assert!((q.offset_y() - 0.05).abs() <= HOP_RANGE / 255.0 / 2.0 + 1e-6);
        assert!((q.forward_rad() - 0.1).abs() <= LEAN_RANGE / 127.0 / 2.0 + 1e-6);
        assert!((q.right_rad() + 0.05).abs() <= LEAN_RANGE / 127.0 / 2.0 + 1e-6);
        assert!((q.scale_y() - 0.95).abs() <= MAX_SQUASH / 127.0 / 2.0 + 1e-6);
    }

    #[test]
    fn p6_non_finite_motion_keeps_the_last_pose() {
        let mut s = PoseState::default();
        let before = *run(&mut s, &moving([0.0, 0.0, -MAX_SPEED], true), 0.0, 30)
            .last()
            .unwrap();
        assert_eq!(s.step(&moving([f32::NAN, 0.0, 0.0], true), 0.0), before);
        assert_eq!(
            s.step(&moving([0.0, 0.0, -MAX_SPEED], true), f32::INFINITY),
            before
        );
    }

    #[test]
    fn p7_at_rest_the_pose_eases_back() {
        let mut s = PoseState::default();
        run(&mut s, &moving([0.0, 0.0, -MAX_SPEED], true), 0.0, 60);
        let p = *run(&mut s, &MotionState::at_rest([0.0; 3]), 0.0, 60)
            .last()
            .unwrap();
        // Eased back to the standing pose: no lean, only the breath's bob and height.
        assert!(p.forward <= 1, "{p:?}");
        assert!(p.offset_y() <= BREATH_BOB + 0.001, "{p:?}");
        assert!((p.scale_y() - 1.0).abs() <= BREATH_SQUASH + 0.001, "{p:?}");
    }

    /// The highest hop and the strongest forward lean of `kind` walking forward at full speed for 4 s.
    fn walk(kind: PieceKind) -> (f32, f32) {
        let mut s = PoseState::for_piece(kind);
        let poses = run(&mut s, &moving([0.0, 0.0, -MAX_SPEED], true), 0.0, 240);
        let hop = poses[60..].iter().map(|p| p.offset_y()).fold(0.0, f32::max);
        (hop, poses[239].forward_rad())
    }

    #[test]
    fn p8_each_piece_moves_in_its_own_style() {
        let (pawn_hop, pawn_lean) = walk(PieceKind::Pawn);
        let (knight_hop, knight_lean) = walk(PieceKind::Knight);
        let (rook_hop, _) = walk(PieceKind::Rook);
        let (_, queen_lean) = walk(PieceKind::Queen);
        let (bishop_hop, bishop_lean) = walk(PieceKind::Bishop);
        assert!((pawn_hop - 0.10).abs() < 0.003, "{pawn_hop}");
        assert!((knight_hop - 0.18).abs() < 0.003, "{knight_hop}");
        assert!(rook_hop <= 0.015 + 0.002, "{rook_hop}");
        assert!(bishop_hop <= 0.05 + 0.002, "{bishop_hop}");
        // The knight pitches forward on top of its lean; the queen leans most, the bishop more than a pawn.
        assert!(
            (knight_lean - (10f32 + 4.0).to_radians()).abs() < 0.01,
            "{knight_lean}"
        );
        assert!(
            (queen_lean - 15f32.to_radians()).abs() < 0.01,
            "{queen_lean}"
        );
        assert!(
            bishop_lean > pawn_lean + 2f32.to_radians(),
            "{bishop_lean} {pawn_lean}"
        );
        // A slower gallop: the knight lands fewer hops than the pawn in the same time.
        let hops = |kind| {
            let mut s = PoseState::for_piece(kind);
            let h: Vec<f32> = run(&mut s, &moving([0.0, 0.0, -MAX_SPEED], true), 0.0, 240)[60..]
                .iter()
                .map(|p| p.offset_y())
                .collect();
            h.windows(3)
                .filter(|w| w[1] > w[0] && w[1] >= w[2] && w[1] > 0.03)
                .count()
        };
        assert!(hops(PieceKind::Knight) < hops(PieceKind::Pawn));
    }

    #[test]
    fn p9_a_king_never_squashes_or_stretches() {
        let mut s = PoseState::for_piece(PieceKind::King);
        assert!(
            (s.step(&moving([0.0, JUMP_SPEED, 0.0], false), 0.0)
                .scale_y()
                - 1.0)
                .abs()
                < 0.002
        );
        s.step(&moving([0.0, -8.0, 0.0], false), 0.0);
        // Only the breath (it fades in at rest) may change its height.
        assert!(
            (s.step(&moving([0.0; 3], true), 0.0).scale_y() - 1.0).abs() <= BREATH_SQUASH + 0.002
        );
    }
}
