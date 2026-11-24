//! The **Body pose** (plan hitbox-pose, ADR-0011): a duelist's hop, lean and
//! squash/stretch, stepped by the server once per tick from its motion, kept
//! quantized so the hitbox, the rewind, the snapshot and the drawing all use
//! the same numbers.

use serde::{Deserialize, Serialize};

use crate::movement::{MotionState, JUMP_SPEED, MAX_SPEED};
use crate::{ticks, TICK_DT};

/// Hop height at full speed, m (body-animation D2).
pub const HOP_HEIGHT: f32 = 0.1;
/// Hops per second at full speed (body-animation D3).
pub const HOP_HZ: f32 = 2.5;
/// Lean at full speed, rad (10 degrees).
pub const MAX_LEAN: f32 = 10.0 * std::f32::consts::PI / 180.0;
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

/// A **Body pose**, quantized (plan hitbox-pose D3): what the hitbox, the
/// rewind, the snapshot and the drawing all use. The default is at rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Pose {
    /// Lift off the feet: 0..=255 is 0..=`HOP_HEIGHT`.
    pub hop: u8,
    /// Tilt of the top towards the facing: -127..=127 is +-`MAX_LEAN`.
    pub forward: i8,
    /// Tilt of the top towards the body's right: -127..=127 is +-`MAX_LEAN`.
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
            hop: (255.0 * offset_y / HOP_HEIGHT).round().clamp(0.0, 255.0) as u8,
            forward: quantize_signed(forward, MAX_LEAN),
            right: quantize_signed(right, MAX_LEAN),
            squash: quantize_signed(scale_y - 1.0, MAX_SQUASH),
        }
    }

    /// Lift off the feet, m.
    pub fn offset_y(&self) -> f32 {
        f32::from(self.hop) / 255.0 * HOP_HEIGHT
    }

    /// Tilt of the top towards the facing, rad.
    pub fn forward_rad(&self) -> f32 {
        f32::from(self.forward) / 127.0 * MAX_LEAN
    }

    /// Tilt of the top towards the body's right, rad.
    pub fn right_rad(&self) -> f32 {
        f32::from(self.right) / 127.0 * MAX_LEAN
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

/// The pose's running state for one duelist (plan hitbox-pose D2). A new one
/// is at rest.
#[derive(Debug, Clone, Default)]
pub struct PoseState {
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

impl PoseState {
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
        let target = |v: f32| (MAX_LEAN * v / MAX_SPEED).clamp(-MAX_LEAN, MAX_LEAN);
        self.forward += (target(fwd) - self.forward) * k;
        self.right += (target(side) - self.right) * k;

        // Hop on the ground; stretch rising, squash on landing.
        let vy = motion.vel[1];
        let mut offset_y = 0.0;
        let scale_y;
        if !motion.on_ground {
            self.airborne = true;
            self.fall_speed = (-vy).max(0.0);
            scale_y = 1.0 + MAX_STRETCH * (vy / JUMP_SPEED).clamp(0.0, 1.0);
        } else {
            if self.airborne {
                // The landing tick shows the full squash.
                self.airborne = false;
                self.squash = MAX_SQUASH.min(SQUASH_PER_FALL_SPEED * self.fall_speed);
                self.squash_left = SQUASH_RECOVERY_TICKS;
                self.phase = 0.0;
            } else {
                self.squash_left = self.squash_left.saturating_sub(1);
            }
            scale_y = 1.0 - self.squash * self.squash_left as f32 / SQUASH_RECOVERY_TICKS as f32;
            self.phase += std::f32::consts::PI * HOP_HZ * TICK_DT * speed01;
            offset_y = HOP_HEIGHT * speed01 * self.phase.sin().abs();
        }
        self.pose = Pose::quantize(offset_y, self.forward, self.right, scale_y);
        self.pose
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn p1_standing_still_is_at_rest() {
        let mut s = PoseState::default();
        for p in run(&mut s, &MotionState::at_rest([0.0; 3]), 0.3, 60) {
            assert_eq!(p, Pose::default());
        }
    }

    #[test]
    fn p2_walking_forward_leans_forward_and_hops() {
        // Yaw 0 faces -z: forward is -z.
        let mut s = PoseState::default();
        let poses = run(&mut s, &moving([0.0, 0.0, -MAX_SPEED], true), 0.0, 120);
        let last = poses[119];
        assert!((126..=127).contains(&last.forward), "{last:?}");
        assert_eq!(last.right, 0);
        let hops: Vec<u8> = poses[60..].iter().map(|p| p.hop).collect();
        let peaks = hops
            .windows(3)
            .filter(|w| w[1] >= w[0] && w[1] > w[2] && w[1] >= 230)
            .count();
        assert!(peaks >= 2, "{hops:?}");
        assert!(*hops.iter().min().unwrap() <= 20, "{hops:?}");
    }

    #[test]
    fn p3_the_lean_follows_the_facing() {
        // Yaw 0: its right is +x.
        let mut s = PoseState::default();
        let p = *run(&mut s, &moving([MAX_SPEED, 0.0, 0.0], true), 0.0, 120)
            .last()
            .unwrap();
        assert!((126..=127).contains(&p.right), "{p:?}");
        assert_eq!(p.forward, 0);
        // Turned to yaw PI/2 (facing -x), the same world motion is backwards.
        let mut s = PoseState::default();
        let p = *run(&mut s, &moving([MAX_SPEED, 0.0, 0.0], true), FRAC_PI_2, 120)
            .last()
            .unwrap();
        assert!((-127..=-126).contains(&p.forward), "{p:?}");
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
        assert_eq!(s.step(&ground, 0.0).squash, -127);
        let after: Vec<i8> = (0..9).map(|_| s.step(&ground, 0.0).squash).collect();
        assert!(after.windows(2).all(|w| w[1] >= w[0]), "{after:?}");
        assert_eq!(after[8], 0, "{after:?}");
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
        assert!((p.offset_y() - HOP_HEIGHT).abs() < 1e-6);
        assert!((p.forward_rad() - MAX_LEAN).abs() < 1e-6);
        assert!((p.right_rad() + MAX_LEAN).abs() < 1e-6);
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
        assert!((q.offset_y() - 0.05).abs() <= HOP_HEIGHT / 255.0 / 2.0 + 1e-6);
        assert!((q.forward_rad() - 0.1).abs() <= MAX_LEAN / 127.0 / 2.0 + 1e-6);
        assert!((q.right_rad() + 0.05).abs() <= MAX_LEAN / 127.0 / 2.0 + 1e-6);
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
        assert!(p.forward <= 1 && p.hop == 0 && p.squash == 0, "{p:?}");
    }
}
