//! The duel's rules, without time or networking: placeholder hitscan gun,
//! health, fire cooldown, and who wins. `Match` drives it once per tick.
//! Plan: docs/plans/capture-duel.md (D1-D7, D30).

use shared::{
    protocol::{DuelEndReason, DuelRole, InputFrame},
    DUEL_HEALTH,
};

/// Eye above the feet; shots start here.
pub const EYE_HEIGHT: f32 = 1.7;
/// Hitbox: vertical cylinder from the feet up.
pub const HITBOX_RADIUS: f32 = 0.4;
pub const HITBOX_HEIGHT: f32 = 1.8;
/// Placeholder gun until #8.
pub const SHOT_DAMAGE: u32 = 20;
/// Duel ticks between two shots of one duelist.
pub const FIRE_COOLDOWN_TICKS: u64 = 8;

/// How a duel ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    pub winner: DuelRole,
    pub reason: DuelEndReason,
    pub attacker_health: u32,
    pub defender_health: u32,
}

/// What a duelist last asked for (their latest applied input frame).
#[derive(Debug, Clone, Copy)]
struct Trigger {
    yaw: f32,
    pitch: f32,
    fire: bool,
}

#[derive(Debug, Clone, Copy)]
struct Duelist {
    health: u32,
    /// First duel tick this duelist may shoot at.
    ready_at: u64,
    trigger: Option<Trigger>,
}

/// One duel's state. Index 0 = attacker, 1 = defender.
#[derive(Debug, Clone)]
pub struct Duel {
    duelists: [Duelist; 2],
    /// Duel ticks run so far (frozen while paused).
    duel_tick: u64,
}

fn idx(role: DuelRole) -> usize {
    match role {
        DuelRole::Attacker => 0,
        DuelRole::Defender => 1,
    }
}

impl Default for Duel {
    fn default() -> Self {
        Self::new()
    }
}

impl Duel {
    /// Both at full health, guns ready, nobody firing.
    pub fn new() -> Self {
        let fresh = Duelist {
            health: DUEL_HEALTH,
            ready_at: 1,
            trigger: None,
        };
        Self {
            duelists: [fresh; 2],
            duel_tick: 0,
        }
    }

    pub fn health(&self, role: DuelRole) -> u32 {
        self.duelists[idx(role)].health
    }

    /// `role`'s latest applied input frame; it stays in force (trigger held)
    /// until the next one.
    pub fn aim(&mut self, role: DuelRole, frame: &InputFrame) {
        self.duelists[idx(role)].trigger = Some(Trigger {
            yaw: frame.yaw,
            pitch: frame.pitch,
            fire: frame.fire,
        });
    }

    /// Forget `role`'s frame (rejoin): not firing until a new one.
    pub fn release(&mut self, role: DuelRole) {
        self.duelists[idx(role)].trigger = None;
    }

    /// One duel tick, after movement: shots at the given positions (feet),
    /// all applied together. `Some` when someone reached 0 health.
    pub fn tick(&mut self, attacker_pos: [f32; 3], defender_pos: [f32; 3]) -> Option<Outcome> {
        self.duel_tick += 1;
        let pos = [attacker_pos, defender_pos];
        let mut damage = [0; 2];
        for (shooter, d) in self.duelists.iter_mut().enumerate() {
            let Some(t) = d.trigger else { continue };
            if !t.fire || self.duel_tick < d.ready_at {
                continue;
            }
            d.ready_at = self.duel_tick + FIRE_COOLDOWN_TICKS;
            let target = 1 - shooter;
            if hits(pos[shooter], t.yaw, t.pitch, pos[target]) {
                damage[target] += SHOT_DAMAGE;
            }
        }
        for (d, dmg) in self.duelists.iter_mut().zip(damage) {
            d.health = d.health.saturating_sub(dmg);
        }
        let [a, d] = [self.duelists[0].health, self.duelists[1].health];
        let winner = match (a, d) {
            (0, _) => DuelRole::Defender,
            (_, 0) => DuelRole::Attacker,
            _ => return None,
        };
        Some(self.outcome(winner, DuelEndReason::Eliminated))
    }

    /// The time limit ran out: more health wins, a tie goes to the defender.
    pub fn timeout(&self) -> Outcome {
        let winner = if self.health(DuelRole::Attacker) > self.health(DuelRole::Defender) {
            DuelRole::Attacker
        } else {
            DuelRole::Defender
        };
        self.outcome(winner, DuelEndReason::Timeout)
    }

    /// `role` never came back: the other wins.
    pub fn abandoned(&self, role: DuelRole) -> Outcome {
        let winner = match role {
            DuelRole::Attacker => DuelRole::Defender,
            DuelRole::Defender => DuelRole::Attacker,
        };
        self.outcome(winner, DuelEndReason::Abandoned)
    }

    fn outcome(&self, winner: DuelRole, reason: DuelEndReason) -> Outcome {
        Outcome {
            winner,
            reason,
            attacker_health: self.health(DuelRole::Attacker),
            defender_health: self.health(DuelRole::Defender),
        }
    }
}

/// Does a shot from a duelist standing at `from` (feet), looking along
/// `yaw`/`pitch`, hit the hitbox of one standing at `target` (feet)?
/// Yaw 0 looks down -Z; positive pitch looks up. Infinite range, no walls.
pub fn hits(from: [f32; 3], yaw: f32, pitch: f32, target: [f32; 3]) -> bool {
    let finite = |v: &[f32]| v.iter().all(|x| x.is_finite());
    if !finite(&[yaw, pitch]) || !finite(&from) || !finite(&target) {
        return false;
    }
    let o = [
        from[0] - target[0],
        from[1] + EYE_HEIGHT - target[1],
        from[2] - target[2],
    ];
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let d = [-sy * cp, sp, -cy * cp];

    // Ray parameter range [lo, hi] inside the hitbox; start at the eye.
    let (mut lo, mut hi) = (0.0_f32, f32::INFINITY);

    // Infinite vertical cylinder around the target's axis.
    let a = d[0] * d[0] + d[2] * d[2];
    let b = o[0] * d[0] + o[2] * d[2];
    let c = o[0] * o[0] + o[2] * o[2] - HITBOX_RADIUS * HITBOX_RADIUS;
    if a < 1e-9 {
        if c > 0.0 {
            return false;
        }
    } else {
        let disc = b * b - a * c;
        if disc < 0.0 {
            return false;
        }
        let root = disc.sqrt();
        lo = lo.max((-b - root) / a);
        hi = hi.min((-b + root) / a);
    }

    // Slab between the feet and the top of the head (caps).
    if d[1].abs() < 1e-9 {
        if o[1] < 0.0 || o[1] > HITBOX_HEIGHT {
            return false;
        }
    } else {
        let t0 = -o[1] / d[1];
        let t1 = (HITBOX_HEIGHT - o[1]) / d[1];
        lo = lo.max(t0.min(t1));
        hi = hi.min(t0.max(t1));
    }
    lo <= hi
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    const WHITE: [f32; 3] = [0.0, 0.0, -20.0];
    const BLACK: [f32; 3] = [0.0, 0.0, 20.0];

    fn frame(yaw: f32, pitch: f32, fire: bool) -> InputFrame {
        InputFrame {
            seq: 1,
            move_x: 0.0,
            move_z: 0.0,
            yaw,
            pitch,
            fire,
            reload: false,
        }
    }

    #[test]
    fn a_shot_straight_at_the_opponent_hits() {
        assert!(hits(WHITE, PI, 0.0, BLACK));
        assert!(hits(BLACK, 0.0, 0.0, WHITE));
    }

    #[test]
    fn shots_beside_over_or_away_from_the_opponent_miss() {
        assert!(!hits(WHITE, PI, 0.0, [0.5, 0.0, 20.0]), "beside");
        assert!(!hits(WHITE, 0.0, 0.0, BLACK), "facing away");
        assert!(!hits(WHITE, PI, 0.5, BLACK), "over the head");
        assert!(!hits(WHITE, PI, 0.0, [0.0, 0.0, -30.0]), "target behind");
    }

    #[test]
    fn shots_through_the_top_or_bottom_or_from_inside_hit() {
        // Standing next to a target and aiming steeply down at its head.
        assert!(hits([0.0, 0.0, -1.0], PI, -1.2, [0.0, 0.0, 0.0]), "top");
        // Target raised above the shooter's eye; aim straight up.
        assert!(
            hits([0.0, 0.0, 0.0], 0.0, PI / 2.0, [0.1, 3.0, 0.0]),
            "bottom"
        );
        // Shooter's eye inside the target's cylinder.
        assert!(hits([0.0, 0.0, 0.0], 0.0, 0.0, [0.1, 0.0, 0.1]), "inside");
    }

    #[test]
    fn non_finite_aim_misses() {
        assert!(!hits(WHITE, f32::NAN, 0.0, BLACK));
        assert!(!hits(WHITE, PI, f32::INFINITY, BLACK));
    }

    #[test]
    fn non_finite_positions_never_hit() {
        assert!(!hits([f32::NAN, 0.0, f32::NAN], PI, 0.0, BLACK));
        assert!(!hits(WHITE, PI, 0.0, [f32::NAN, 0.0, 20.0]));
    }

    #[test]
    fn holding_fire_shoots_every_eight_duel_ticks() {
        let mut duel = Duel::new();
        duel.aim(DuelRole::Attacker, &frame(PI, 0.0, true));
        let mut shot_at = Vec::new();
        let mut last = DUEL_HEALTH;
        for t in 1..=40 {
            let outcome = duel.tick(WHITE, BLACK);
            let h = duel.health(DuelRole::Defender);
            if h != last {
                shot_at.push((t, h));
                last = h;
            }
            if outcome.is_some() {
                break;
            }
        }
        assert_eq!(shot_at, vec![(1, 80), (9, 60), (17, 40), (25, 20), (33, 0)]);
    }

    #[test]
    fn nobody_fires_before_their_first_frame_and_a_held_trigger_keeps_firing() {
        let mut duel = Duel::new();
        duel.tick(WHITE, BLACK);
        assert_eq!(duel.health(DuelRole::Defender), DUEL_HEALTH);
        duel.aim(DuelRole::Attacker, &frame(PI, 0.0, true));
        for _ in 0..9 {
            duel.tick(WHITE, BLACK);
        }
        assert_eq!(
            duel.health(DuelRole::Defender),
            DUEL_HEALTH - 2 * SHOT_DAMAGE
        );
        duel.release(DuelRole::Attacker);
        for _ in 0..20 {
            duel.tick(WHITE, BLACK);
        }
        assert_eq!(
            duel.health(DuelRole::Defender),
            DUEL_HEALTH - 2 * SHOT_DAMAGE
        );
    }

    #[test]
    fn eliminating_the_defender_wins_for_the_attacker() {
        let mut duel = Duel::new();
        duel.aim(DuelRole::Attacker, &frame(PI, 0.0, true));
        let outcome = (0..40).find_map(|_| duel.tick(WHITE, BLACK));
        assert_eq!(
            outcome,
            Some(Outcome {
                winner: DuelRole::Attacker,
                reason: DuelEndReason::Eliminated,
                attacker_health: 100,
                defender_health: 0,
            })
        );
    }

    #[test]
    fn eliminating_each_other_on_the_same_tick_goes_to_the_defender() {
        let mut duel = Duel::new();
        duel.aim(DuelRole::Attacker, &frame(PI, 0.0, true));
        duel.aim(DuelRole::Defender, &frame(0.0, 0.0, true));
        let outcome = (0..40).find_map(|_| duel.tick(WHITE, BLACK));
        assert_eq!(
            outcome,
            Some(Outcome {
                winner: DuelRole::Defender,
                reason: DuelEndReason::Eliminated,
                attacker_health: 0,
                defender_health: 0,
            })
        );
    }

    /// A duel where the attacker and defender took these many shots.
    fn after_shots(on_attacker: u32, on_defender: u32) -> Duel {
        let mut duel = Duel::new();
        for (role, n) in [
            (DuelRole::Defender, on_attacker),
            (DuelRole::Attacker, on_defender),
        ] {
            let yaw = if role == DuelRole::Attacker { PI } else { 0.0 };
            for _ in 0..n {
                duel.aim(role, &frame(yaw, 0.0, true));
                duel.tick(WHITE, BLACK);
                duel.release(role);
                for _ in 0..FIRE_COOLDOWN_TICKS {
                    duel.tick(WHITE, BLACK);
                }
            }
        }
        duel
    }

    #[test]
    fn on_timeout_more_health_wins_and_a_tie_goes_to_the_defender() {
        let o = after_shots(0, 1).timeout();
        assert_eq!(
            (o.winner, o.reason, o.attacker_health, o.defender_health),
            (DuelRole::Attacker, DuelEndReason::Timeout, 100, 80)
        );
        let o = after_shots(2, 0).timeout();
        assert_eq!(
            (o.winner, o.attacker_health, o.defender_health),
            (DuelRole::Defender, 60, 100)
        );
        let o = after_shots(1, 1).timeout();
        assert_eq!(
            (o.winner, o.attacker_health, o.defender_health),
            (DuelRole::Defender, 80, 80)
        );
    }

    #[test]
    fn an_abandoned_duel_goes_to_the_other_duelist() {
        let o = Duel::new().abandoned(DuelRole::Attacker);
        assert_eq!(
            (o.winner, o.reason),
            (DuelRole::Defender, DuelEndReason::Abandoned)
        );
    }
}
