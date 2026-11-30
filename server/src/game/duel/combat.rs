//! Combat, the duel's rules without time or networking: each duelist's
//! weapon (by the piece it plays), hitscan shots, health, and who wins. The
//! `Duel` module drives it once per tick with the input frames it applied;
//! each frame steps the weapon (plan per-frame-fire). Plans:
//! docs/plans/capture-duel.md (D1-D7, D30), docs/plans/weapons.md,
//! docs/plans/per-frame-fire.md.

use rand::{rngs::StdRng, Rng, SeedableRng};
use shared::{
    arena::{Aabb, Ramp},
    chess::PieceKind,
    hitbox::{hitbox, Segment},
    pose::Pose,
    protocol::{DuelEndReason, DuelRole},
    ticks,
    weapons::{self, WeaponKind, WeaponStats},
    DUEL_HEALTH,
};

/// Eye above the feet; shots start here.
pub const EYE_HEIGHT: f32 = 1.7;
/// How far back a shot may be rewound (plan lag-compensation D2, ADR-0008):
/// 300 ms (plan adaptive-interpolation D5, tick-60 D2).
pub const MAX_REWIND_TICKS: u64 = ticks(300) as u64;
/// Per-duelist position history kept for rewinds (1 s).
const HISTORY_TICKS: usize = ticks(1000) as usize;

/// How a duel ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    pub winner: DuelRole,
    pub reason: DuelEndReason,
    pub attacker_health: u32,
    pub defender_health: u32,
}

/// A duelist's shots fired and hits so far in this duel (plan duel-detail
/// D7): every shotgun pellet is a shot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShotCount {
    pub shots: u32,
    pub hits: u32,
}

/// One shot fired this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    pub shooter: DuelRole,
    /// The shooter's eye.
    pub origin: [f32; 3],
    /// Unit direction.
    pub dir: [f32; 3],
    pub hit: bool,
    /// How far the shot went: to the target, the cover or floor it met, or
    /// `MAX_SHOT_RANGE`.
    pub length: f32,
    /// Damage dealt; 0 on a miss.
    pub damage: u32,
}

/// What one duel tick did.
#[derive(Debug, Clone, Default)]
pub struct DuelStep {
    pub shots: Vec<Shot>,
    /// Set when someone reached 0 health (never in practice).
    pub outcome: Option<Outcome>,
    /// Practice only: the duelist that reached 0 health this tick and is now
    /// down (plan practice-range D3b).
    pub downed: Option<DuelRole>,
}

/// One applied input frame as combat sees it (plan per-frame-fire D5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fired {
    pub yaw: f32,
    pub pitch: f32,
    pub fire: bool,
    pub reload: bool,
    /// The server tick the client's view showed when sampled (lag
    /// compensation); a pull rewinds the target to it, capped (plan
    /// lag-compensation).
    pub view_tick: u64,
    /// The shooter's feet after this frame's movement step: a pull starts at
    /// the eye above them.
    pub feet: [f32; 3],
}

/// Where a duelist is at the end of a tick: its feet and its facing (the
/// hitbox turns with it; plan tighter-hitboxes D8).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Placed {
    pub feet: [f32; 3],
    pub yaw: f32,
    /// Its **Body pose** (hop, lean, squash): the hitbox takes it (plan hitbox-pose D4).
    pub pose: Pose,
}

/// What a client may know about a duelist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DuelistView {
    pub health: u32,
    pub ammo: u32,
    pub reloading: bool,
}

#[derive(Debug, Clone)]
struct Duelist {
    /// The piece it plays: its weapon and its hitbox's shape.
    piece: PieceKind,
    weapon: WeaponKind,
    health: u32,
    /// Trigger pulls left in the magazine.
    ammo: u32,
    /// Input frames stepped through the weapon so far: its clock (plan
    /// per-frame-fire D1). One per tick at the honest rate.
    clock: u64,
    /// Weapon clock the running reload completes at.
    reload_until: Option<u64>,
    /// First weapon clock this duelist may pull the trigger at.
    ready_at: u64,
    /// Lag compensation: feet and facing by the match tick the snapshots
    /// carry, oldest first (plans lag-compensation D5, tighter-hitboxes D8).
    history: std::collections::VecDeque<(u64, Placed)>,
    count: ShotCount,
    /// Practice: brought down, waiting to respawn; not a target (D3b).
    down: bool,
}

impl Duelist {
    fn new(piece: PieceKind) -> Self {
        let weapon = weapons::weapon_for(piece);
        Self {
            piece,
            weapon,
            health: DUEL_HEALTH,
            ammo: weapons::stats(weapon).magazine,
            clock: 0,
            reload_until: None,
            ready_at: 1,
            history: std::collections::VecDeque::new(),
            count: ShotCount::default(),
            down: false,
        }
    }

    fn start_reload(&mut self) {
        self.reload_until = Some(self.clock + u64::from(self.stats().reload_ticks));
    }

    /// One input frame through the weapon, in the plan's order (weapons D14):
    /// a due reload completes, the frame's request may start one, then the
    /// trigger. True if it pulls. Mirrored by hand in `Weapon.step`
    /// (`client/src/game/weapon.ts`, plan per-frame-fire D1).
    fn step_weapon(&mut self, fire: bool, reload: bool) -> bool {
        self.clock += 1;
        let magazine = self.stats().magazine;
        if self.reload_until.is_some_and(|at| self.clock >= at) {
            self.reload_until = None;
            self.ammo = magazine;
        }
        if reload && self.reload_until.is_none() && self.ammo < magazine {
            self.start_reload();
        }
        if !fire || self.reload_until.is_some() || self.ammo == 0 || self.clock < self.ready_at {
            return false;
        }
        self.ready_at = self.clock + u64::from(self.stats().interval_ticks);
        self.ammo -= 1;
        if self.ammo == 0 {
            self.start_reload();
        }
        true
    }

    fn stats(&self) -> &'static WeaponStats {
        weapons::stats(self.weapon)
    }
}

/// One duel's state. Index 0 = attacker, 1 = defender.
#[derive(Debug, Clone)]
pub struct Combat {
    duelists: [Duelist; 2],
    /// Rolls the spread of single-shot weapons.
    rng: StdRng,
    /// A **Practice range** session: nobody wins; a duelist at 0 health goes
    /// down instead (plan practice-range D3b).
    practice: bool,
}

pub(super) const ROLES: [DuelRole; 2] = [DuelRole::Attacker, DuelRole::Defender];

impl Combat {
    /// Both at full health with their pieces' weapons, nobody firing.
    pub fn new(attacker: PieceKind, defender: PieceKind) -> Self {
        Self::with_seed(attacker, defender, rand::random())
    }

    /// As `new`, with a chosen spread seed (tests).
    pub fn with_seed(attacker: PieceKind, defender: PieceKind, seed: u64) -> Self {
        Self {
            duelists: [Duelist::new(attacker), Duelist::new(defender)],
            rng: StdRng::seed_from_u64(seed),
            practice: false,
        }
    }

    /// A practice session's combat (plan practice-range D3b).
    pub fn practice(attacker: PieceKind, defender: PieceKind) -> Self {
        Self {
            practice: true,
            ..Self::new(attacker, defender)
        }
    }

    /// `role` is down (practice): out of reach until revived.
    pub fn is_down(&self, role: DuelRole) -> bool {
        self.duelists[role.index()].down
    }

    /// Back at full health, a target again, its old bodies forgotten (so no
    /// shot rewinds into them, practice-range D3b).
    pub fn revive(&mut self, role: DuelRole) {
        let d = &mut self.duelists[role.index()];
        d.health = DUEL_HEALTH;
        d.down = false;
        d.history.clear();
    }

    pub fn health(&self, role: DuelRole) -> u32 {
        self.duelists[role.index()].health
    }

    pub fn shot_count(&self, role: DuelRole) -> ShotCount {
        self.duelists[role.index()].count
    }

    pub fn weapon(&self, role: DuelRole) -> WeaponKind {
        self.duelists[role.index()].weapon
    }

    /// The pose of `role`'s newest rewind-history entry: what its latest
    /// tick's shots were checked against (plan hitbox-pose D5).
    #[cfg(test)]
    pub fn latest_pose(&self, role: DuelRole) -> Option<Pose> {
        self.duelists[role.index()]
            .history
            .back()
            .map(|(_, b)| b.pose)
    }

    pub fn view(&self, role: DuelRole) -> DuelistView {
        let d = &self.duelists[role.index()];
        DuelistView {
            health: d.health,
            ammo: d.ammo,
            reloading: d.reload_until.is_some(),
        }
    }

    /// One duel tick, after movement. `bodies` are both duelists' feet and
    /// facing at the end of the tick (the rewind history); `frames` are the
    /// input frames each applied this tick, in order. Every frame steps its
    /// duelist's weapon; a pull starts at the eye over that frame's feet,
    /// along that frame's aim, and is checked against the target (feet and
    /// facing) rewound to that frame's view tick, capped (plans
    /// lag-compensation D1, D2; per-frame-fire D1-D5; tighter-hitboxes D8).
    /// No frame, no pull. Cover and the floor stop shots; all damage of the
    /// tick applies together.
    pub fn tick(
        &mut self,
        match_tick: u64,
        bodies: [Placed; 2],
        frames: [&[Fired]; 2],
        boxes: &[Aabb],
        ramps: &[Ramp],
    ) -> DuelStep {
        // Push this tick's positions before any pull resolves, so a view tick
        // of `match_tick` finds the just-pushed present position (D5).
        for (i, d) in self.duelists.iter_mut().enumerate() {
            // A down duelist has no body to shoot (practice-range D3b).
            if d.down {
                continue;
            }
            d.history.push_back((match_tick, bodies[i]));
            if d.history.len() > HISTORY_TICKS {
                d.history.pop_front();
            }
        }
        let hitboxes = self.duelists.each_ref().map(|d| hitbox(d.piece));
        let mut damage = [0; 2];
        let mut shots = Vec::new();
        for (shooter, frames) in frames.into_iter().enumerate() {
            let target = 1 - shooter;
            let w = self.duelists[shooter].stats();
            for f in frames {
                if !self.duelists[shooter].step_weapon(f.fire, f.reload) {
                    continue;
                }
                let target_down = self.duelists[target].down;
                let at = self.rewound(target, match_tick, f.view_tick, bodies[target]);
                let origin = eye(f.feet);
                let distance = dist(origin, eye(at.feet));
                let dirs = spread(f.yaw, f.pitch, w, &mut self.rng);
                for dir in dirs {
                    // What the shot meets first: cover, the floor, or the target.
                    let blocked = obstacle_distance(origin, dir, boxes, ramps);
                    let to_target = if target_down {
                        None
                    } else {
                        hit_distance(f.feet, dir, at.feet, at.yaw, at.pose, hitboxes[target])
                    };
                    let hit = to_target.is_some_and(|t| blocked.is_none_or(|b| t < b));
                    let length = match (hit, to_target, blocked) {
                        (true, Some(t), _) => t,
                        (_, _, Some(b)) => b,
                        _ => MAX_SHOT_RANGE,
                    };
                    let dealt = if hit {
                        weapons::shot_damage(w, distance)
                    } else {
                        0
                    };
                    damage[target] += dealt;
                    let count = &mut self.duelists[shooter].count;
                    count.shots += 1;
                    count.hits += u32::from(hit);
                    shots.push(Shot {
                        shooter: ROLES[shooter],
                        origin,
                        dir,
                        hit,
                        damage: dealt,
                        length,
                    });
                }
            }
        }
        for (d, dmg) in self.duelists.iter_mut().zip(damage) {
            d.health = d.health.saturating_sub(dmg);
        }
        if self.practice {
            // Nobody wins a practice: whoever reaches 0 goes down (D3b).
            let downed = self
                .duelists
                .iter_mut()
                .zip(ROLES)
                .find(|(d, _)| d.health == 0 && !d.down)
                .map(|(d, role)| {
                    d.down = true;
                    role
                });
            return DuelStep {
                shots,
                outcome: None,
                downed,
            };
        }
        let winner = match (self.duelists[0].health, self.duelists[1].health) {
            (0, _) => Some(DuelRole::Defender),
            (_, 0) => Some(DuelRole::Attacker),
            _ => None,
        };
        DuelStep {
            shots,
            outcome: winner.map(|w| self.outcome(w, DuelEndReason::Eliminated)),
            downed: None,
        }
    }

    /// Duelist `target`'s feet and facing as a shooter reporting `view_tick`
    /// saw them:
    /// rewound to the view tick, clamped to the cap; a view tick older than
    /// the history uses its oldest entry. The shooter itself is never
    /// rewound: the client predicts its own position (plan lag-compensation
    /// D1, D3).
    fn rewound(&self, target: usize, match_tick: u64, view_tick: u64, present: Placed) -> Placed {
        let rewind = match_tick.saturating_sub(view_tick).min(MAX_REWIND_TICKS);
        let view = match_tick - rewind;
        let history = &self.duelists[target].history;
        // `present` is unreachable: the history is pushed (this tick
        // included) before any pull resolves; the fallback is defensive.
        history
            .iter()
            .rev()
            .find(|(tick, _)| *tick <= view)
            .or_else(|| history.front())
            .map(|&(_, body)| body)
            .unwrap_or(present)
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
        self.outcome(role.opposite(), DuelEndReason::Abandoned)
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

fn eye(feet: [f32; 3]) -> [f32; 3] {
    [feet[0], feet[1] + EYE_HEIGHT, feet[2]]
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The directions of one trigger pull's shots (plan D5): a shotgun's fixed
/// pattern (centre pellet, then a ring at the spread angle starting at
/// "up"), or one direction random in the spread cone.
fn spread(yaw: f32, pitch: f32, w: &WeaponStats, rng: &mut StdRng) -> Vec<[f32; 3]> {
    let f = aim_dir(yaw, pitch);
    let up = aim_dir(yaw, pitch + std::f32::consts::FRAC_PI_2);
    let right = cross(f, up);
    let half = w.spread_deg.to_radians();
    // `theta` off the aim, at azimuth `phi` from up towards right.
    let tilt = |theta: f32, phi: f32| {
        let (st, ct) = theta.sin_cos();
        let (sp, cp) = phi.sin_cos();
        [0, 1, 2].map(|i| f[i] * ct + (up[i] * cp + right[i] * sp) * st)
    };
    if w.pellets > 1 {
        let ring = w.pellets - 1;
        std::iter::once(f)
            .chain((0..ring).map(|k| tilt(half, k as f32 * std::f32::consts::TAU / ring as f32)))
            .collect()
    } else {
        // Uniform by solid angle: cos(theta) uniform in [cos(half), 1]. In
        // f64, since f32 cosines of small angles are coarse.
        let cos_t = rng.gen_range(f64::from(half).cos()..=1.0_f64);
        let phi = rng.gen_range(0.0..std::f32::consts::TAU);
        vec![tilt(cos_t.clamp(-1.0, 1.0).acos() as f32, phi)]
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Unit look direction: yaw 0 looks down -Z, positive pitch looks up.
pub fn aim_dir(yaw: f32, pitch: f32) -> [f32; 3] {
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    [-sy * cp, sp, -cy * cp]
}

/// A plain 0.4 m × 1.8 m cylinder (the pre-#hitbox body): the reference
/// shape for the geometry tests, independent of the per-piece tuning.
#[cfg(test)]
pub const UNIFORM_HITBOX: [Segment; 1] = [Segment {
    bottom: 0.0,
    top: 1.8,
    rx: 0.4,
    rz: 0.4,
}];

/// Does a shot from a duelist standing at `from` (feet), fired from its eye
/// along `d`, hit the `UNIFORM_HITBOX` of one standing at `target` (feet)?
/// Ignores cover.
#[cfg(test)]
pub fn hits(from: [f32; 3], d: [f32; 3], target: [f32; 3]) -> bool {
    hit_distance(from, d, target, 0.0, Pose::default(), &UNIFORM_HITBOX).is_some()
}

/// How far a shot travels before it can reach anything (plan arena D5).
pub const MAX_SHOT_RANGE: f32 = 100.0;

/// Distance along the ray from `origin` to the first box, ramp or the floor (y = 0).
pub(crate) fn obstacle_distance(
    origin: [f32; 3],
    d: [f32; 3],
    boxes: &[Aabb],
    ramps: &[Ramp],
) -> Option<f32> {
    let floor = (d[1] < 0.0).then(|| origin[1] / -d[1]);
    boxes
        .iter()
        .filter_map(|b| ray_box(origin, d, b))
        .chain(ramps.iter().filter_map(|r| ray_ramp(origin, d, r)))
        .chain(floor)
        .min_by(f32::total_cmp)
}

/// Distance along the ray from `origin` (direction `d`) to where it enters
/// the ramp: its box's slabs, plus the half-space below the slope plane
/// (plan ramps D7). A ray starting inside enters at 0.
pub fn ray_ramp(origin: [f32; 3], d: [f32; 3], r: &Ramp) -> Option<f32> {
    let b = Aabb {
        min: r.min,
        max: r.max,
    };
    let (mut lo, mut hi) = slabs(origin, d, &b)?;
    // g(p) = p.y - plane(p) <= 0 below the slope; along the ray g = g0 + t k.
    let plane = |p: [f32; 3]| r.min[1] + (r.max[1] - r.min[1]) * r.slope_fraction(p[0], p[2]);
    let g0 = origin[1] - plane(origin);
    let ahead = [origin[0] + d[0], origin[1] + d[1], origin[2] + d[2]];
    let k = (ahead[1] - plane(ahead)) - g0;
    if k.abs() < 1e-9 {
        if g0 > 0.0 {
            return None;
        }
    } else if k > 0.0 {
        hi = hi.min(-g0 / k);
    } else {
        lo = lo.max(-g0 / k);
    }
    (lo <= hi).then_some(lo)
}

/// The ray parameter range `[lo, hi]` (from 0) inside the box, if any.
fn slabs(origin: [f32; 3], d: [f32; 3], b: &Aabb) -> Option<(f32, f32)> {
    let (mut lo, mut hi) = (0.0_f32, f32::INFINITY);
    for i in 0..3 {
        if d[i].abs() < 1e-9 {
            if origin[i] < b.min[i] || origin[i] > b.max[i] {
                return None;
            }
        } else {
            let t0 = (b.min[i] - origin[i]) / d[i];
            let t1 = (b.max[i] - origin[i]) / d[i];
            lo = lo.max(t0.min(t1));
            hi = hi.min(t0.max(t1));
        }
    }
    (lo <= hi).then_some((lo, hi))
}

/// Distance along the ray from `origin` (direction `d`) to where it enters `b`.
pub fn ray_box(origin: [f32; 3], d: [f32; 3], b: &Aabb) -> Option<f32> {
    slabs(origin, d, b).map(|(lo, _)| lo)
}

/// Distance along the shot from the shooter's eye to the target's hitbox
/// (`shared::hitbox`: stacked elliptical cylinders shaped like its piece,
/// turned by its `target_yaw` and posed by its `pose` like the drawn model),
/// if it hits; infinite range, ignores cover.
pub fn hit_distance(
    from: [f32; 3],
    d: [f32; 3],
    target: [f32; 3],
    target_yaw: f32,
    pose: Pose,
    segments: &[Segment],
) -> Option<f32> {
    let finite = |v: &[f32]| v.iter().all(|x| x.is_finite());
    if !finite(&d) || !finite(&from) || !finite(&target) || !target_yaw.is_finite() {
        return None;
    }
    // Into the target's body frame: the eye relative to its feet, and the
    // direction, turned back by its yaw (the model is turned by
    // `rotation.y = yaw`; plan tighter-hitboxes D7).
    let (sin, cos) = target_yaw.sin_cos();
    let body = |x: f32, y: f32, z: f32| [x * cos - z * sin, y, x * sin + z * cos];
    let o = body(
        from[0] - target[0],
        from[1] + EYE_HEIGHT - target[1],
        from[2] - target[2],
    );
    let d = body(d[0], d[1], d[2]);
    // Into the posed model frame (plan hitbox-pose D4): the drawing lifts the
    // model by the hop, turns it by three.js `rotation.set(-forward, 0,
    // -right)` (R = Rx(-forward) Rz(-right)) and scales it, so b = T + R S m;
    // here m = S^-1 R^T (b - T), and R^T = Rz(right) Rx(forward).
    let (sf, cf) = pose.forward_rad().sin_cos();
    let (sr, cr) = pose.right_rad().sin_cos();
    let (sxz, sy) = (pose.scale_xz(), pose.scale_y());
    let model = |[x, y, z]: [f32; 3]| {
        let (y, z) = (y * cf - z * sf, y * sf + z * cf);
        let (x, y) = (x * cr - y * sr, x * sr + y * cr);
        [x / sxz, y / sy, z / sxz]
    };
    let o = model([o[0], o[1] - pose.offset_y(), o[2]]);
    let d = model(d);
    segments
        .iter()
        .filter_map(|s| cylinder_entry(o, d, s))
        .min_by(f32::total_cmp)
}

/// Where a ray from `o` (in the target's body frame, relative to its feet)
/// along `d` enters one hitbox cylinder, if it does; a ray starting inside
/// enters at 0.
fn cylinder_entry(o: [f32; 3], d: [f32; 3], s: &Segment) -> Option<f32> {
    // Ray parameter range [lo, hi] inside the cylinder; start at the eye.
    let (mut lo, mut hi) = (0.0_f32, f32::INFINITY);

    // Infinite vertical elliptical cylinder around the target's axis, tested
    // as the unit circle with x scaled by 1/rx and z by 1/rz (the ray
    // parameter is unchanged by the scaling).
    let (ox, oz, dx, dz) = (o[0] / s.rx, o[2] / s.rz, d[0] / s.rx, d[2] / s.rz);
    let a = dx * dx + dz * dz;
    let b = ox * dx + oz * dz;
    let c = ox * ox + oz * oz - 1.0;
    if a < 1e-9 {
        if c > 0.0 {
            return None;
        }
    } else {
        let disc = b * b - a * c;
        if disc < 0.0 {
            return None;
        }
        let root = disc.sqrt();
        lo = lo.max((-b - root) / a);
        hi = hi.min((-b + root) / a);
    }

    // Slab between the segment's bottom and top (caps).
    if d[1].abs() < 1e-9 {
        if o[1] < s.bottom || o[1] > s.top {
            return None;
        }
    } else {
        let t0 = (s.bottom - o[1]) / d[1];
        let t1 = (s.top - o[1]) / d[1];
        lo = lo.max(t0.min(t1));
        hi = hi.min(t0.max(t1));
    }
    (lo <= hi).then_some(lo)
}

#[cfg(test)]
mod tests {
    #[test]
    fn k2_the_rewind_cap_and_history_hold_in_real_time() {
        let hz = shared::TICK_RATE_HZ as f32;
        assert!((MAX_REWIND_TICKS as f32 / hz - 0.3).abs() <= 0.5 / hz);
        assert!((HISTORY_TICKS as f32 / hz - 1.0).abs() <= 0.5 / hz);
    }

    use super::*;
    use shared::arena::{Ramp, Rise};
    use shared::chess::PieceKind::{self, *};
    use shared::protocol::InputFrame;
    use std::f32::consts::PI;
    use std::ops::{Deref, DerefMut};

    const WHITE: [f32; 3] = [0.0, 0.0, -20.0];
    const BLACK: [f32; 3] = [0.0, 0.0, 20.0];

    /// Combat driven by two clients that each send their held frame once per
    /// tick (the honest rate), standing at the tick's positions: `aim`
    /// changes the held frame (a reload request goes out once, with the next
    /// frame), `release` stops sending.
    struct Sim {
        combat: Combat,
        held: [Option<InputFrame>; 2],
        reload: [bool; 2],
        /// Facing of a duelist with no held frame. A duelist holding a frame
        /// faces its aim instead, so tests that turn a target set this and
        /// never aim with it.
        yaw: [f32; 2],
        /// Each duelist's body pose this tick.
        pose: [Pose; 2],
    }

    impl Sim {
        fn new(attacker: PieceKind, defender: PieceKind) -> Self {
            Self::with(Combat::new(attacker, defender))
        }

        fn seeded(attacker: PieceKind, defender: PieceKind, seed: u64) -> Self {
            Self::with(Combat::with_seed(attacker, defender, seed))
        }

        fn with(combat: Combat) -> Self {
            Self {
                combat,
                held: [None, None],
                reload: [false; 2],
                yaw: [0.0; 2],
                pose: [Pose::default(); 2],
            }
        }

        fn aim(&mut self, role: DuelRole, frame: &InputFrame, reload: bool) {
            self.held[role.index()] = Some(frame.clone());
            self.reload[role.index()] |= reload;
        }

        fn release(&mut self, role: DuelRole) {
            self.held[role.index()] = None;
            self.reload[role.index()] = false;
        }

        fn tick(
            &mut self,
            match_tick: u64,
            attacker: [f32; 3],
            defender: [f32; 3],
            boxes: &[Aabb],
            ramps: &[Ramp],
        ) -> DuelStep {
            let pos = [attacker, defender];
            // A duelist faces where it aims (its held frame), else `yaw`.
            let bodies = [0, 1].map(|i| Placed {
                feet: pos[i],
                yaw: self.held[i].as_ref().map_or(self.yaw[i], |f| f.yaw),
                pose: self.pose[i],
            });
            let frames: [Vec<Fired>; 2] = [0, 1].map(|i| {
                self.held[i]
                    .as_ref()
                    .map(|f| as_fired(f, self.reload[i], pos[i]))
                    .into_iter()
                    .collect()
            });
            self.reload = [false; 2];
            self.combat
                .tick(match_tick, bodies, [&frames[0], &frames[1]], boxes, ramps)
        }
    }

    impl Deref for Sim {
        type Target = Combat;
        fn deref(&self) -> &Combat {
            &self.combat
        }
    }

    impl DerefMut for Sim {
        fn deref_mut(&mut self) -> &mut Combat {
            &mut self.combat
        }
    }

    /// Both duelists standing at `feet`, facing yaw 0.
    fn still(feet: [[f32; 3]; 2]) -> [Placed; 2] {
        feet.map(|feet| Placed {
            feet,
            ..Placed::default()
        })
    }

    /// `frame` as combat sees it, applied with its shooter at `feet`.
    fn as_fired(frame: &InputFrame, reload: bool, feet: [f32; 3]) -> Fired {
        Fired {
            yaw: frame.yaw,
            pitch: frame.pitch,
            fire: frame.fire,
            reload: reload || frame.reload,
            view_tick: frame.view_tick,
            feet,
        }
    }

    fn frame(yaw: f32, pitch: f32, fire: bool) -> InputFrame {
        InputFrame {
            seq: 1,
            move_x: 0.0,
            move_z: 0.0,
            yaw,
            pitch,
            fire,
            reload: false,
            jump: false,
            ability: false,
            view_tick: 0,
        }
    }

    /// Height of a duelist's chest: a pawn's collar (1.0-1.2 m), the widest
    /// part of its upper body (shared::hitbox); just under it is its neck.
    const CHEST: f32 = 1.1;

    /// Pitch that aims from an eye at the chest (`CHEST`) of a target `d` away.
    fn chest(d: f32) -> f32 {
        -((EYE_HEIGHT - CHEST) / d).atan()
    }

    /// A frame that reports the interpolated view it was sampled at (plan
    /// lag-compensation D3); the plain `frame` helper reports none (0).
    fn frame_at(yaw: f32, pitch: f32, fire: bool, view_tick: u64) -> InputFrame {
        InputFrame {
            view_tick,
            ..frame(yaw, pitch, fire)
        }
    }

    /// Attacker at the origin facing -z, defender `d` metres in front of it.
    fn close(d: f32) -> ([f32; 3], [f32; 3]) {
        ([0.0; 3], [0.0, 0.0, -d])
    }

    /// Runs ticks 1..=`until` with the target at `pos(t)` and no triggers.
    fn run_until(d: &mut Sim, until: u64, pos: &dyn Fn(u64) -> [f32; 3]) {
        for t in 1..until {
            d.tick(t, WHITE, pos(t), &[], &[]);
        }
    }

    /// Fires at `match_tick` reporting `view_tick`, aimed at the chest; returns the shot.
    fn fire_at(d: &mut Sim, match_tick: u64, view_tick: u64, pos: [f32; 3]) -> Shot {
        d.aim(
            DuelRole::Attacker,
            &frame_at(PI, chest(40.0), true, view_tick),
            false,
        );
        d.tick(match_tick, WHITE, pos, &[], &[]).shots[0]
    }

    #[test]
    fn a_shot_rewinds_to_the_shooters_view_tick() {
        // The target strafes off the aim line from tick 8 on.
        let pos = |t: u64| if t >= 8 { [3.0, 0.0, 20.0] } else { BLACK };
        let mut d = Sim::seeded(Pawn, Pawn, 7);
        run_until(&mut d, 10, &pos);
        assert!(
            fire_at(&mut d, 10, 7, pos(10)).hit,
            "view tick 7: on the line"
        );
        // The same pull checked against the present (view tick 10) misses.
        let mut d = Sim::seeded(Pawn, Pawn, 7);
        run_until(&mut d, 10, &pos);
        assert!(!fire_at(&mut d, 10, 10, pos(10)).hit);
    }

    /// A knight 0.4 m beside the aim line of a pawn 3 m away: inside its
    /// head side-on (yaw PI/2), outside it front-on (yaw 0). The knight
    /// faces `yaw(t)` at tick `t` for ticks `from..at`; at `at` the pawn
    /// fires reporting `view_tick`. Hit?
    fn turning_knight_hit(from: u64, at: u64, yaw: &dyn Fn(u64) -> f32, view_tick: u64) -> bool {
        let (shooter, knight) = ([0.0, 0.0, 17.0], [0.4, 0.0, 20.0]);
        let mut d = Sim::seeded(Pawn, Knight, 7);
        for t in from..at {
            d.yaw[1] = yaw(t);
            d.tick(t, shooter, knight, &[], &[]);
        }
        d.yaw[1] = yaw(at);
        d.aim(
            DuelRole::Attacker,
            &frame_at(PI, chest(3.0), true, view_tick),
            false,
        );
        d.tick(at, shooter, knight, &[], &[]).shots[0].hit
    }

    #[test]
    fn h5_a_shot_meets_the_target_turned_as_the_shooter_saw_it() {
        // Front-on until tick 9, side-on from tick 10.
        let yaw = |t: u64| if t >= 10 { PI / 2.0 } else { 0.0 };
        assert!(!turning_knight_hit(1, 10, &yaw, 7), "view tick 7: front-on");
        assert!(turning_knight_hit(1, 10, &yaw, 10), "the present: side-on");
        assert!(
            turning_knight_hit(1, 10, &yaw, 15),
            "a future view: the present"
        );
    }

    /// Does a level shot at `height`, travelling along `d` ([1,0,0] or
    /// [0,0,1]) on the line through `at` (x, z), hit a uniform body at the
    /// origin facing `yaw` in `pose`?
    fn posed_hit(height: f32, at: (f32, f32), d: [f32; 3], yaw: f32, pose: Pose) -> bool {
        let from = [at.0 - 5.0 * d[0], height - EYE_HEIGHT, at.1 - 5.0 * d[2]];
        hit_distance(from, d, [0.0; 3], yaw, pose, &UNIFORM_HITBOX).is_some()
    }

    const LEAN_FORWARD: Pose = Pose {
        hop: 0,
        forward: 127,
        right: 0,
        squash: 0,
    };
    const LEAN_RIGHT: Pose = Pose {
        hop: 0,
        forward: 0,
        right: 127,
        squash: 0,
    };

    #[test]
    fn hp2_a_leaning_body_is_hit_where_it_is_drawn() {
        // three.js draws model (0, y, 0) at Rx(-10deg)(0, y, 0) = (0, y cos, -y sin):
        // at 1.5 m (below the tilted top cap) the axis is at z = -1.5 tan 10deg =
        // -0.264. A shot on z = -0.55 is 0.28 m from it in the model frame
        // (inside the 0.4 m body); upright it passes 0.55 m off. On z = +0.35:
        // upright inside, leaning 0.6 m off.
        let rest = Pose::default();
        let across = [1.0, 0.0, 0.0];
        assert!(posed_hit(1.5, (0.0, -0.55), across, 0.0, LEAN_FORWARD));
        assert!(!posed_hit(1.5, (0.0, -0.55), across, 0.0, rest));
        assert!(posed_hit(1.5, (0.0, 0.35), across, 0.0, rest));
        assert!(!posed_hit(1.5, (0.0, 0.35), across, 0.0, LEAN_FORWARD));
    }

    #[test]
    fn hp3_a_sideways_lean_turns_with_the_facing() {
        // Rz(-10deg)(0, y, 0) = (y sin, y cos, 0): the top tips to +x at yaw 0;
        // turned by yaw PI/2 (three.js Ry), its right is -z.
        let along_z = [0.0, 0.0, 1.0];
        assert!(posed_hit(1.5, (0.55, 0.0), along_z, 0.0, LEAN_RIGHT));
        assert!(!posed_hit(1.5, (0.55, 0.0), along_z, 0.0, Pose::default()));
        let across = [1.0, 0.0, 0.0];
        assert!(posed_hit(1.5, (0.0, -0.55), across, PI / 2.0, LEAN_RIGHT));
        assert!(!posed_hit(1.5, (0.0, 0.55), across, PI / 2.0, LEAN_RIGHT));
    }

    #[test]
    fn hp4_a_hopping_body_is_lifted() {
        let hop = Pose {
            hop: 255,
            ..Pose::default()
        };
        let across = [1.0, 0.0, 0.0];
        assert!(
            posed_hit(1.85, (0.0, 0.0), across, 0.0, hop),
            "inside the lifted top"
        );
        assert!(!posed_hit(1.85, (0.0, 0.0), across, 0.0, Pose::default()));
        assert!(
            !posed_hit(0.05, (0.0, 0.0), across, 0.0, hop),
            "under the lifted feet"
        );
        assert!(posed_hit(0.05, (0.0, 0.0), across, 0.0, Pose::default()));
    }

    #[test]
    fn hp5_a_squashed_body_is_shorter() {
        let squashed = Pose {
            squash: -127,
            ..Pose::default()
        };
        let across = [1.0, 0.0, 0.0];
        // 1.8 * 0.88 = 1.584 m tall.
        assert!(!posed_hit(1.7, (0.0, 0.0), across, 0.0, squashed));
        assert!(posed_hit(1.7, (0.0, 0.0), across, 0.0, Pose::default()));
    }

    #[test]
    fn hp6_a_shot_meets_the_target_posed_as_the_shooter_saw_it() {
        // A pawn 3 m away, 0.45 m beside the aim line at 1.5 m (its head, 0.31 m
        // wide): leaning 10deg towards the line its axis there moves 0.26 m over
        // (1.5 tan 10deg), so the shot is inside; upright it passes outside.
        let lean = |t: u64| if t >= 10 { LEAN_RIGHT } else { Pose::default() };
        let hit = |view_tick: u64| {
            let (shooter, target) = ([-0.45, 0.0, 17.0], [0.0, 0.0, 20.0]);
            let mut d = Sim::seeded(Pawn, Pawn, 7);
            d.yaw[1] = PI; // facing the shooter: its right is -x
            for t in 1..10 {
                d.pose[1] = lean(t);
                d.tick(t, shooter, target, &[], &[]);
            }
            d.pose[1] = lean(10);
            let pitch = -((EYE_HEIGHT - 1.5) / 3.0).atan();
            d.aim(
                DuelRole::Attacker,
                &frame_at(PI, pitch, true, view_tick),
                false,
            );
            d.tick(10, shooter, target, &[], &[]).shots[0].hit
        };
        assert!(hit(10), "leaning towards the line now");
        assert!(!hit(7), "upright then");
    }

    #[test]
    fn h5b_a_view_older_than_the_history_uses_its_oldest_facing() {
        // The history starts at tick 100, front-on; side-on at 101.
        let yaw = |t: u64| if t >= 101 { PI / 2.0 } else { 0.0 };
        assert!(!turning_knight_hit(100, 101, &yaw, 95));
    }

    #[test]
    fn the_shooter_fires_from_where_it_is_now_not_from_its_view_tick() {
        // The shooter strafes onto the aim line at tick 8; the target stands
        // still. Its own position is predicted (the present), never the
        // interpolated past it sees the target in, so only the target rewinds.
        let shooter = |t: u64| if t >= 8 { WHITE } else { [3.0, 0.0, -20.0] };
        let mut d = Sim::seeded(Pawn, Pawn, 7);
        for t in 1..10 {
            d.tick(t, shooter(t), BLACK, &[], &[]);
        }
        d.aim(
            DuelRole::Attacker,
            &frame_at(PI, chest(40.0), true, 7),
            false,
        );
        let shot = d.tick(10, shooter(10), BLACK, &[], &[]).shots[0];
        assert!(shot.hit, "fired from the present eye, on the line");
        assert_eq!(shot.origin, [0.0, EYE_HEIGHT, -20.0]);
    }

    /// Fires one pistol pull from `WHITE` at the chest of a defender of
    /// `kind` 3 m ahead, turned side-on (yaw PI/2), standing `offset` m to
    /// the side of the aim line (the pistol's spread is under 1.5 cm there).
    fn pull_beside(kind: PieceKind, offset: f32) -> Shot {
        let mut d = Sim::seeded(Pawn, kind, 7);
        d.yaw[1] = PI / 2.0;
        d.aim(DuelRole::Attacker, &frame(PI, chest(3.0), true), false);
        d.tick(1, WHITE, [offset, 0.0, -17.0], &[], &[]).shots[0]
    }

    #[test]
    fn the_hitbox_is_the_targets_piece_shape() {
        // 0.3 m beside the axis at chest height: air next to a bishop's thin
        // stem, but inside a side-on knight's horse head (shared::hitbox).
        assert!(!pull_beside(Bishop, 0.3).hit, "beside a bishop's stem");
        assert!(pull_beside(Knight, 0.3).hit, "into a knight's head");
        // Dead centre hits either.
        assert!(pull_beside(Bishop, 0.0).hit);
    }

    #[test]
    fn rewind_is_capped_at_300_ms() {
        // Fire at tick 40; on the aim line only at the tick exactly the cap
        // back (31 at 30 Hz, 22 at 60 Hz); off at every other tick.
        let line = 40 - MAX_REWIND_TICKS;
        let pos = move |t: u64| if t == line { BLACK } else { [3.0, 0.0, 20.0] };
        let mut capped = Sim::seeded(Pawn, Pawn, 7);
        run_until(&mut capped, 40, &pos);
        assert!(
            fire_at(&mut capped, 40, 0, pos(40)).hit,
            "view tick 0 clamps to exactly the cap back"
        );
        // Present (off at 40) and one tick less rewind (off) miss.
        let mut present = Sim::seeded(Pawn, Pawn, 7);
        run_until(&mut present, 40, &pos);
        assert!(!fire_at(&mut present, 40, 40, pos(40)).hit);
        let mut shorter = Sim::seeded(Pawn, Pawn, 7);
        run_until(&mut shorter, 40, &pos);
        assert!(!fire_at(&mut shorter, 40, line + 1, pos(40)).hit);
    }

    #[test]
    fn a_future_view_tick_uses_the_present_without_panicking() {
        let pos = |t: u64| if t == 5 { BLACK } else { [3.0, 0.0, 20.0] };
        let mut d = Sim::seeded(Pawn, Pawn, 7);
        run_until(&mut d, 5, &pos);
        assert!(fire_at(&mut d, 5, 10, pos(5)).hit);
    }

    #[test]
    fn a_view_tick_older_than_the_history_uses_the_oldest_position() {
        // On the line at tick 1 only; the view tick 0 request is older than
        // every entry, so the oldest stored position (tick 1) is used.
        let pos = |t: u64| if t == 1 { BLACK } else { [3.0, 0.0, 20.0] };
        let mut d = Sim::seeded(Pawn, Pawn, 7);
        run_until(&mut d, 3, &pos);
        assert!(fire_at(&mut d, 3, 0, pos(3)).hit);
    }

    #[test]
    fn a_view_tick_of_the_processing_tick_is_todays_behavior() {
        let mut d = Sim::seeded(Pawn, Pawn, 7);
        let shot = fire_at(&mut d, 1, 1, BLACK);
        assert!(shot.hit);
        assert_eq!(shot.origin, [0.0, EYE_HEIGHT, -20.0]);
    }

    // ---- per input frame (plan per-frame-fire) ----------------------------

    /// A frame aimed from `WHITE` at `BLACK`'s chest, applied at `WHITE`.
    fn at_black(fire: bool) -> Fired {
        as_fired(&frame(PI, chest(40.0), fire), false, WHITE)
    }

    #[test]
    fn c1_a_fire_on_any_applied_frame_pulls_not_only_on_the_last() {
        let mut d = Combat::with_seed(Pawn, Pawn, 7);
        let frames = [at_black(true), at_black(false)];
        let step = d.tick(1, still([WHITE, BLACK]), [&frames, &[]], &[], &[]);
        assert_eq!(step.shots.len(), 1);
        assert!(step.shots[0].hit);
    }

    #[test]
    fn c2_a_pull_follows_its_own_frames_aim() {
        let mut d = Combat::with_seed(Pawn, Pawn, 7);
        let (a, b) = ((PI, chest(40.0)), (PI + 0.5, chest(40.0)));
        let frames = [
            as_fired(&frame(a.0, a.1, true), false, WHITE),
            as_fired(&frame(b.0, b.1, false), false, WHITE),
        ];
        let shot = d
            .tick(1, still([WHITE, BLACK]), [&frames, &[]], &[], &[])
            .shots[0];
        assert!(angle(shot.dir, aim_dir(a.0, a.1)) < 0.5_f32.to_radians());
        assert!(angle(shot.dir, aim_dir(b.0, b.1)) > 5.0_f32.to_radians());
    }

    #[test]
    fn c3_a_pull_starts_where_its_frame_left_the_shooter() {
        let mut d = Combat::with_seed(Pawn, Pawn, 7);
        let later = [2.0, 0.0, -20.0];
        let frames = [
            at_black(true),
            as_fired(&frame(PI, 0.0, false), false, later),
        ];
        let shot = d
            .tick(1, still([later, BLACK]), [&frames, &[]], &[], &[])
            .shots[0];
        assert_eq!(shot.origin, [0.0, EYE_HEIGHT, -20.0]);
        assert!(shot.hit, "aimed from where it fired");
    }

    #[test]
    fn c4_no_frame_no_pull() {
        let mut d = Combat::with_seed(Rook, Pawn, 7);
        let one = [at_black(true)];
        assert_eq!(
            d.tick(1, still([WHITE, BLACK]), [&one, &[]], &[], &[])
                .shots
                .len(),
            1
        );
        for t in 2..=10 {
            let step = d.tick(t, still([WHITE, BLACK]), [&[], &[]], &[], &[]);
            assert!(step.shots.is_empty(), "tick {t}: the trigger is not held");
        }
    }

    #[test]
    fn c5_the_fire_interval_counts_frames_not_ticks() {
        // Pistol, interval 0.4 s: frames 1 and 1 + interval pull, however
        // they are batched.
        let p = pistol();
        let held = vec![at_black(true); p as usize + 1];
        let mut burst = Combat::with_seed(Pawn, Pawn, 7);
        let step = burst.tick(1, still([WHITE, BLACK]), [&held, &[]], &[], &[]);
        assert_eq!(step.shots.len(), 2, "interval + 1 frames in one tick");
        let mut paced = Combat::with_seed(Pawn, Pawn, 7);
        let pulls: Vec<u64> = (1..=p + 1)
            .filter(|&t| {
                !paced
                    .tick(t, still([WHITE, BLACK]), [&held[..1], &[]], &[], &[])
                    .shots
                    .is_empty()
            })
            .collect();
        assert_eq!(pulls, vec![1, p + 1], "one frame per tick");
    }

    #[test]
    fn c6_each_pull_rewinds_to_its_own_frames_view_tick() {
        // On the aim line at tick 7 only; tick 12 applies a pistol interval
        // + 1 frames: a pull reporting view tick 7 (rewind 5: hit), idle
        // frames, a pull reporting view tick 10 (rewind 2: off the line, miss).
        let pos = |t: u64| if t == 7 { BLACK } else { [3.0, 0.0, 20.0] };
        let mut d = Combat::with_seed(Pawn, Pawn, 7);
        for t in 1..12 {
            d.tick(t, still([WHITE, pos(t)]), [&[], &[]], &[], &[]);
        }
        let at = |view_tick: u64, fire: bool| Fired {
            view_tick,
            ..at_black(fire)
        };
        let mut frames = vec![at(7, true)];
        frames.extend(vec![at(0, false); pistol() as usize - 1]);
        frames.push(at(10, true));
        let shots = d
            .tick(12, still([WHITE, pos(12)]), [&frames, &[]], &[], &[])
            .shots;
        assert_eq!(
            shots.iter().map(|s| s.hit).collect::<Vec<_>>(),
            vec![true, false]
        );
    }

    /// `ms` as ticks (plan tick-60 D4: tests count in real time).
    fn t(ms: u32) -> u64 {
        u64::from(ticks(ms))
    }
    /// The pistol's and the rifle's (and heavy's) fire intervals, as ticks.
    fn pistol() -> u64 {
        t(400)
    }
    fn rifle() -> u64 {
        t(133)
    }

    fn duel(attacker: PieceKind, defender: PieceKind) -> Sim {
        Sim::new(attacker, defender)
    }

    #[test]
    fn a_shot_along_the_aim_at_the_opponent_hits() {
        assert!(hits(WHITE, aim_dir(PI, 0.0), BLACK));
        assert!(hits(BLACK, aim_dir(0.0, 0.0), WHITE));
    }

    #[test]
    fn shots_beside_over_or_away_from_the_opponent_miss() {
        assert!(!hits(WHITE, aim_dir(PI, 0.0), [0.5, 0.0, 20.0]), "beside");
        assert!(!hits(WHITE, aim_dir(0.0, 0.0), BLACK), "facing away");
        assert!(!hits(WHITE, aim_dir(PI, 0.5), BLACK), "over the head");
        assert!(
            !hits(WHITE, aim_dir(PI, 0.0), [0.0, 0.0, -30.0]),
            "target behind"
        );
    }

    #[test]
    fn shots_through_the_top_or_bottom_or_from_inside_hit() {
        assert!(hits([0.0, 0.0, -1.0], aim_dir(PI, -1.2), [0.0; 3]), "top");
        assert!(
            hits([0.0; 3], aim_dir(0.0, PI / 2.0), [0.1, 3.0, 0.0]),
            "bottom"
        );
        assert!(hits([0.0; 3], aim_dir(0.0, 0.0), [0.1, 0.0, 0.1]), "inside");
    }

    #[test]
    fn a_body_in_the_air_is_hit_where_it_is() {
        let at_chest = aim_dir(0.0, chest(5.0));
        assert!(hits([0.0; 3], at_chest, [0.0, 0.0, -5.0]), "standing");
        assert!(
            !hits([0.0; 3], at_chest, [0.0, 1.5, -5.0]),
            "lifted 1.5 m: over the line"
        );
    }

    #[test]
    fn hit_distance_measures_to_the_front_of_the_body() {
        let d = hit_distance(
            WHITE,
            aim_dir(PI, 0.0),
            BLACK,
            0.0,
            Pose::default(),
            &UNIFORM_HITBOX,
        )
        .expect("hit");
        assert!((d - 39.6).abs() < 1e-3, "{d}");
        assert_eq!(
            hit_distance(
                WHITE,
                aim_dir(0.0, 0.0),
                BLACK,
                0.0,
                Pose::default(),
                &UNIFORM_HITBOX
            ),
            None
        );
    }

    /// Feet that put the eye at 1.0 m (a knight's head height), at `x`, `z`.
    fn eye_at_head(x: f32, z: f32) -> [f32; 3] {
        [x, 1.0 - EYE_HEIGHT, z]
    }

    /// Does a level shot into a knight at the origin facing `yaw` hit?
    /// `across`: travelling along +x on the line z = -0.4 (0.4 m in front
    /// of its axis at yaw 0); otherwise along -z on the line x = 0.4 (0.4 m
    /// beside it at yaw 0).
    fn knight_hit(yaw: f32, across: bool) -> bool {
        let (from, d) = if across {
            (eye_at_head(-5.0, -0.4), [1.0, 0.0, 0.0])
        } else {
            (eye_at_head(0.4, 5.0), [0.0, 0.0, -1.0])
        };
        hit_distance(from, d, [0.0; 3], yaw, Pose::default(), hitbox(Knight)).is_some()
    }

    #[test]
    fn h1_a_knight_is_long_front_to_back_and_thin_side_to_side() {
        assert!(
            knight_hit(0.0, true),
            "0.4 m in front of its axis: its head"
        );
        assert!(!knight_hit(0.0, false), "0.4 m beside it: air");
    }

    #[test]
    fn h2_the_hitbox_turns_with_the_duelist() {
        // At PI/2 an ellipse looks the same turned either way: h2b pins
        // the direction.
        assert!(!knight_hit(PI / 2.0, true));
        assert!(knight_hit(PI / 2.0, false));
    }

    #[test]
    fn h3_a_round_hitbox_ignores_yaw() {
        let from = eye_at_head(5.0, 0.1);
        let d = [-1.0, 0.0, 0.0];
        let at = |yaw| {
            hit_distance(from, d, [0.0; 3], yaw, Pose::default(), &UNIFORM_HITBOX).expect("hit")
        };
        for yaw in [1.0, 2.5] {
            assert!((at(yaw) - at(0.0)).abs() < 1e-5, "{yaw}");
        }
    }

    #[test]
    fn h2b_the_hitbox_turns_the_way_the_drawn_model_does() {
        // A body long along its facing axis (local z), thin across it.
        let long = [Segment {
            bottom: 0.0,
            top: 1.8,
            rx: 0.1,
            rz: 1.0,
        }];
        // Diagonal turns, where the two directions differ, in every quadrant.
        for yaw in [PI / 4.0, 3.0 * PI / 4.0, -PI / 4.0, -3.0 * PI / 4.0] {
            // three.js draws the model with `rotation.y = yaw`, which takes a
            // model point (x, z) to world (x cos + z sin, -x sin + z cos).
            let (s, c) = yaw.sin_cos();
            let world = |x: f32, z: f32| (x * c + z * s, -x * s + z * c);
            // Straight down from 3 m, well above the body.
            let hit_at = |(x, z): (f32, f32)| {
                hit_distance(
                    [x, 3.0, z],
                    [0.0, -1.0, 0.0],
                    [0.0; 3],
                    yaw,
                    Pose::default(),
                    &long,
                )
                .is_some()
            };
            // 0.8 m ahead along its facing: inside. Mirrored across world z
            // (where a turn the other way would put it): outside.
            let ahead = world(0.0, -0.8);
            assert!(hit_at(ahead), "{yaw} {ahead:?}");
            assert!(!hit_at((-ahead.0, ahead.1)), "{yaw}");
        }
    }

    #[test]
    fn h3b_a_round_hitbox_misses_past_its_radius_at_any_yaw() {
        let from = eye_at_head(5.0, 0.5);
        for yaw in [0.0, 1.0, 2.5] {
            assert_eq!(
                hit_distance(
                    from,
                    [-1.0, 0.0, 0.0],
                    [0.0; 3],
                    yaw,
                    Pose::default(),
                    &UNIFORM_HITBOX
                ),
                None
            );
        }
    }

    #[test]
    fn h4_a_non_finite_yaw_never_hits() {
        let from = eye_at_head(5.0, 0.0);
        let d = [-1.0, 0.0, 0.0];
        for yaw in [f32::NAN, f32::INFINITY] {
            assert_eq!(
                hit_distance(from, d, [0.0; 3], yaw, Pose::default(), &UNIFORM_HITBOX),
                None
            );
        }
    }

    #[test]
    fn h4b_a_vertical_shot_hits_inside_the_ellipse_only() {
        let down = [0.0, -1.0, 0.0];
        let above = |x, z| [x, 3.0, z];
        let h = hitbox(Knight);
        assert!(hit_distance(above(0.0, -0.5), down, [0.0; 3], 0.0, Pose::default(), h).is_some());
        assert!(hit_distance(above(0.5, 0.0), down, [0.0; 3], 0.0, Pose::default(), h).is_none());
    }

    #[test]
    fn a_ray_enters_a_box_at_its_near_face() {
        let b = Aabb {
            min: [-1.0, 0.0, -1.0],
            max: [1.0, 3.0, 1.0],
        };
        let d = ray_box([0.0, 1.7, -20.0], [0.0, 0.0, 1.0], &b).expect("enters");
        assert!((d - 19.0).abs() < 1e-4, "{d}");
        assert_eq!(
            ray_box([0.0, 1.7, -20.0], [0.0, 0.0, -1.0], &b),
            None,
            "away"
        );
        assert_eq!(
            ray_box([0.0, 1.7, -20.0], [1.0, 0.0, 0.0], &b),
            None,
            "parallel, beside"
        );
    }

    fn pistol_shot(boxes: &[Aabb], pitch: f32) -> Shot {
        // Seeded: a random spread roll could push the round past the
        // length tolerances below.
        let mut c = Sim::seeded(Pawn, Pawn, 7);
        c.aim(DuelRole::Attacker, &frame(PI, pitch, true), false);
        c.tick(1, WHITE, BLACK, boxes, &[]).shots[0]
    }

    /// The plan's test ramp: x -1..1, z -2..2, rising to 0.9 at z = -2.
    const RAMP: Ramp = Ramp {
        min: [-1.0, 0.0, -2.0],
        max: [1.0, 0.9, 2.0],
        rise: Rise::NegZ,
    };

    #[test]
    fn h1_a_ray_enters_a_ramp_at_its_slope_or_its_faces() {
        let d = ray_ramp([0.0, 0.3, 5.0], [0.0, 0.0, -1.0], &RAMP).expect("slope");
        assert!((d - (5.0 - 2.0 / 3.0)).abs() < 1e-3, "{d}");
        assert_eq!(
            ray_ramp([0.0, 1.0, 5.0], [0.0, 0.0, -1.0], &RAMP),
            None,
            "over it"
        );
        assert_eq!(
            ray_ramp([0.0, 0.1, 0.0], [0.0, 0.0, -1.0], &RAMP),
            Some(0.0),
            "inside"
        );
        let d = ray_ramp([0.0, 0.5, -5.0], [0.0, 0.0, 1.0], &RAMP).expect("high end face");
        assert!((d - 3.0).abs() < 1e-3, "{d}");
        let d = ray_ramp([0.0, 2.0, 0.0], [0.0, -1.0, 0.0], &RAMP).expect("from above");
        assert!((d - 1.55).abs() < 1e-3, "{d}");
        assert_eq!(
            ray_ramp([3.0, 0.3, 5.0], [0.0, 0.0, -1.0], &RAMP),
            None,
            "beside"
        );
    }

    #[test]
    fn h2_a_ramp_between_the_duelists_stops_shots_below_its_slope() {
        let shot = |ramp: Ramp| {
            let mut c = duel(Pawn, Pawn);
            c.aim(DuelRole::Attacker, &frame(PI, chest(40.0), true), false);
            c.tick(1, WHITE, BLACK, &[], &[ramp]).shots[0]
        };
        let tall = Ramp {
            min: [-2.0, 0.0, -2.0],
            max: [2.0, 3.0, 2.0],
            rise: Rise::NegZ,
        };
        let blocked = shot(tall);
        assert!(!blocked.hit);
        assert!((blocked.length - 18.0).abs() < 0.1, "{}", blocked.length);
        let low = Ramp {
            max: [2.0, 1.0, 2.0],
            ..tall
        };
        assert!(shot(low).hit, "the shot passes over a low ramp");
    }

    #[test]
    fn cover_between_the_duelists_stops_the_shot() {
        let blocker = [Aabb {
            min: [-1.0, 0.0, -1.0],
            max: [1.0, 3.0, 1.0],
        }];
        let blocked = pistol_shot(&blocker, chest(40.0));
        assert!(!blocked.hit);
        assert_eq!(blocked.damage, 0);
        assert!((blocked.length - 19.0).abs() < 0.05, "{}", blocked.length);
        let clear = pistol_shot(&[], chest(40.0));
        assert!(clear.hit);
        // The 0.5° spread moves where the round hitbox is entered (up to ~0.2 m).
        assert!((clear.length - 39.6).abs() < 0.25, "{}", clear.length);
    }

    #[test]
    fn a_shot_into_the_floor_stops_there_and_one_into_the_sky_flies_100_m() {
        let down = pistol_shot(&[], -PI / 6.0); // 30° down from 1.7 m: 3.4 m to the floor
        assert!(!down.hit);
        assert!((down.length - 3.4).abs() < 0.1, "{}", down.length); // spread
        let up = pistol_shot(&[], PI / 4.0);
        assert_eq!(up.length, MAX_SHOT_RANGE);
    }

    #[test]
    fn non_finite_directions_or_positions_never_hit() {
        assert!(!hits(WHITE, aim_dir(f32::NAN, 0.0), BLACK));
        assert!(!hits(WHITE, [0.0, 0.0, f32::INFINITY], BLACK));
        assert!(!hits([f32::NAN, 0.0, f32::NAN], aim_dir(PI, 0.0), BLACK));
        assert!(!hits(WHITE, aim_dir(PI, 0.0), [f32::NAN, 0.0, 20.0]));
    }

    #[test]
    fn each_duelist_gets_its_pieces_weapon() {
        let d = duel(Pawn, Queen);
        assert_eq!(d.weapon(DuelRole::Attacker), WeaponKind::Pistol);
        assert_eq!(d.weapon(DuelRole::Defender), WeaponKind::Heavy);
        assert_eq!(
            duel(King, Knight).weapon(DuelRole::Attacker),
            WeaponKind::AssaultRifle
        );
    }

    #[test]
    fn a_held_trigger_fires_at_the_weapons_rate() {
        let (a, b) = close(5.0);
        let mut d = duel(Rook, Pawn);
        d.aim(DuelRole::Attacker, &frame(0.0, chest(5.0), true), false);
        let r = rifle();
        let mut pulls = Vec::new();
        for tick in 1..=6 * r + 1 {
            if !d.tick(1, a, b, &[], &[]).shots.is_empty() {
                pulls.push(tick);
            }
        }
        assert_eq!(pulls, (0..7).map(|k| 1 + k * r).collect::<Vec<_>>());
        assert_eq!(d.health(DuelRole::Defender), 100 - 7 * 14);
    }

    #[test]
    fn a_hit_deals_the_weapons_damage_after_falloff() {
        let (a, b) = close(5.0);
        let mut d = duel(Rook, Pawn);
        d.aim(DuelRole::Attacker, &frame(0.0, chest(5.0), true), false);
        let step = d.tick(1, a, b, &[], &[]);
        assert_eq!(d.health(DuelRole::Defender), 86);
        assert_eq!(step.shots.len(), 1);
        let shot = step.shots[0];
        assert_eq!(shot.shooter, DuelRole::Attacker);
        assert!(shot.hit);
        assert_eq!(shot.damage, 14);
        assert_eq!(shot.origin, [0.0, EYE_HEIGHT, 0.0]);
        let len = shot.dir.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((len - 1.0).abs() < 1e-5);

        // From the spawns, 40 m: a pistol shot is worth 8.
        let mut d = duel(Pawn, Pawn);
        d.aim(DuelRole::Attacker, &frame(PI, chest(40.0), true), false);
        d.tick(1, WHITE, BLACK, &[], &[]);
        assert_eq!(d.health(DuelRole::Defender), 92);
    }

    #[test]
    fn a_miss_is_reported_with_no_damage() {
        let mut d = duel(Pawn, Pawn);
        d.aim(DuelRole::Attacker, &frame(0.0, 0.0, true), false); // facing away
        let shot = d.tick(1, WHITE, BLACK, &[], &[]).shots[0];
        assert!(!shot.hit);
        assert_eq!(shot.damage, 0);
        assert_eq!(d.health(DuelRole::Defender), 100);
    }

    #[test]
    fn a_shotgun_pull_releases_eight_shots() {
        let (a, b) = close(3.0);
        let mut d = duel(Knight, Pawn);
        d.aim(DuelRole::Attacker, &frame(0.0, chest(3.0), true), false);
        assert_eq!(d.tick(1, a, b, &[], &[]).shots.len(), 8);
    }

    fn angle(a: [f32; 3], b: [f32; 3]) -> f32 {
        let dot: f32 = (0..3).map(|i| a[i] * b[i]).sum();
        dot.clamp(-1.0, 1.0).acos()
    }

    fn shotgun_dirs(yaw: f32, pitch: f32) -> Vec<[f32; 3]> {
        let mut d = duel(Knight, Pawn);
        d.aim(DuelRole::Attacker, &frame(yaw, pitch, true), false);
        d.tick(1, WHITE, BLACK, &[], &[])
            .shots
            .iter()
            .map(|s| s.dir)
            .collect()
    }

    #[test]
    fn a_shotgun_pull_at_close_range_lands_every_pellet_on_a_wide_piece() {
        // The ring is 0.31 m wide at 3 m: inside a side-on knight (its head
        // is about 0.6 m long), wider than a pawn's upper body
        // (shared::hitbox).
        let (a, b) = close(3.0);
        let mut d = duel(Knight, Knight);
        d.yaw[1] = PI / 2.0;
        d.aim(DuelRole::Attacker, &frame(0.0, chest(3.0), true), false);
        let step = d.tick(1, a, b, &[], &[]);
        assert!(step.shots.iter().all(|s| s.hit));
        assert_eq!(d.health(DuelRole::Defender), 100 - 64);
    }

    #[test]
    fn at_long_range_only_the_centre_pellet_lands_and_barely_hurts() {
        let mut d = duel(Knight, Pawn);
        d.aim(DuelRole::Attacker, &frame(PI, chest(40.0), true), false);
        let hits: Vec<u32> = d
            .tick(1, WHITE, BLACK, &[], &[])
            .shots
            .iter()
            .filter(|s| s.hit)
            .map(|s| s.damage)
            .collect();
        assert_eq!(hits, vec![2]);
    }

    /// The aims of the shotgun pattern fixture the client mirror is checked
    /// against (plan bullet-effects D4).
    const PATTERN_AIMS: [(f32, f32); 3] = [(0.0, 0.0), (1.2, -0.3), (-2.5, 0.4)];

    fn pattern_fixture() -> serde_json::Value {
        let aims: Vec<_> = PATTERN_AIMS
            .iter()
            .map(|&(yaw, pitch)| serde_json::json!({ "yaw": yaw, "pitch": pitch, "dirs": shotgun_dirs(yaw, pitch) }))
            .collect();
        serde_json::json!({ "aims": aims })
    }

    /// Rewrites the fixture after a pattern change:
    /// `cargo test -p server write_shotgun_pattern_fixture -- --ignored`.
    #[test]
    #[ignore]
    fn write_shotgun_pattern_fixture() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../shared/weapons/shotgun_pattern.json"
        );
        std::fs::write(
            path,
            serde_json::to_string_pretty(&pattern_fixture()).unwrap() + "\n",
        )
        .unwrap();
    }

    #[test]
    fn the_shotgun_pattern_fixture_matches_the_pattern() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../shared/weapons/shotgun_pattern.json"
        ))
        .unwrap();
        let now = pattern_fixture();
        let (a, b) = (&fixture["aims"], &now["aims"]);
        assert_eq!(a.as_array().unwrap().len(), PATTERN_AIMS.len());
        for (fa, na) in a.as_array().unwrap().iter().zip(b.as_array().unwrap()) {
            let dirs = |v: &serde_json::Value| -> Vec<f64> {
                v["dirs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .flat_map(|d| d.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()))
                    .collect()
            };
            for (x, y) in dirs(fa).iter().zip(dirs(na)) {
                assert!(
                    (x - y).abs() < 1e-5,
                    "shotgun pattern changed: rewrite the fixture and the client mirror"
                );
            }
        }
    }

    #[test]
    fn the_shotgun_pattern_is_a_centre_pellet_and_a_ring_at_the_spread_angle() {
        let (yaw, pitch) = (0.3, 0.2);
        let aim = aim_dir(yaw, pitch);
        let up = aim_dir(yaw, pitch + PI / 2.0);
        let spread = weapons::stats(WeaponKind::Shotgun).spread_deg.to_radians();
        let dirs = shotgun_dirs(yaw, pitch);
        assert_eq!(dirs.len(), 8);
        for d in &dirs {
            let len = d.iter().map(|v| v * v).sum::<f32>().sqrt();
            assert!((len - 1.0).abs() < 1e-5);
        }
        assert!(angle(dirs[0], aim) < 1e-5);
        for d in &dirs[1..] {
            assert!(
                (angle(*d, aim) - spread).abs() < 1e-5,
                "ring pellet off the spread angle"
            );
        }
        let up_dot: f32 = (0..3).map(|i| dirs[1][i] * up[i]).sum();
        assert!(up_dot > 0.0, "the first ring pellet points up");
        assert_eq!(shotgun_dirs(yaw, pitch), dirs, "no randomness");
    }

    fn pistol_dirs(seed: u64, pulls: usize) -> Vec<[f32; 3]> {
        let mut d = Sim::seeded(Pawn, Pawn, seed);
        d.aim(DuelRole::Attacker, &frame(PI, chest(40.0), true), false);
        (0..pulls * pistol() as usize)
            .flat_map(|_| d.tick(1, WHITE, BLACK, &[], &[]).shots)
            .map(|s| s.dir)
            .collect()
    }

    #[test]
    fn spread_is_random_but_seeded_and_inside_the_cone() {
        let a = pistol_dirs(7, 5);
        assert_eq!(a.len(), 5);
        assert_eq!(pistol_dirs(7, 5), a);
        assert_ne!(pistol_dirs(8, 5), a);
        let aim = aim_dir(PI, chest(40.0));
        let spread = weapons::stats(WeaponKind::Pistol).spread_deg.to_radians();
        assert!(a.iter().all(|d| angle(*d, aim) <= spread + 1e-6));
        assert!(a.iter().any(|d| angle(*d, aim) > 1e-4), "spread is applied");
    }

    #[test]
    fn the_pistol_cone_stays_on_the_body_across_the_spawns() {
        for seed in 0..1000 {
            let mut d = Sim::seeded(Pawn, Pawn, seed);
            d.aim(DuelRole::Attacker, &frame(PI, chest(40.0), true), false);
            assert!(
                d.tick(1, WHITE, BLACK, &[], &[]).shots[0].hit,
                "seed {seed} missed"
            );
        }
    }

    /// Attacker at the origin aiming away from a defender 5 m off, so the
    /// magazine can be emptied without killing anyone.
    fn firing_away(attacker: PieceKind, reload: bool) -> (Sim, [f32; 3], [f32; 3]) {
        let (a, b) = close(5.0);
        let mut d = duel(attacker, Pawn);
        d.aim(DuelRole::Attacker, &frame(PI, 0.0, true), reload);
        (d, a, b)
    }

    fn fired(d: &mut Sim, a: [f32; 3], b: [f32; 3]) -> bool {
        !d.tick(1, a, b, &[], &[]).shots.is_empty()
    }

    #[test]
    fn an_empty_magazine_reloads_by_itself_and_firing_resumes() {
        // Pistol: 8 rounds, a pull every 0.4 s, a 1.5 s reload.
        let (p, reload) = (pistol(), t(1500));
        let last = 1 + 7 * p;
        let (mut d, a, b) = firing_away(Pawn, false);
        let pulls: Vec<u64> = (1..=last).filter(|_| fired(&mut d, a, b)).collect();
        assert_eq!(pulls, (0..8).map(|k| 1 + k * p).collect::<Vec<_>>());
        let view = d.view(DuelRole::Attacker);
        assert_eq!((view.ammo, view.reloading), (0, true));
        assert!(
            (last + 1..last + reload).all(|_| !fired(&mut d, a, b)),
            "no shot while reloading"
        );
        assert!(fired(&mut d, a, b), "reloaded and the trigger is held");
        let view = d.view(DuelRole::Attacker);
        assert_eq!((view.ammo, view.reloading), (7, false));
    }

    #[test]
    fn a_reload_request_refills_a_partly_used_magazine() {
        let (r, reload) = (rifle(), t(2200));
        let (mut d, a, b) = firing_away(Rook, false);
        assert_eq!((1..=2 * r + 1).filter(|_| fired(&mut d, a, b)).count(), 3);
        assert_eq!(d.view(DuelRole::Attacker).ammo, 22);
        // Next frame: reload asked with the trigger still held: no pull.
        d.aim(DuelRole::Attacker, &frame(PI, 0.0, true), true);
        assert!(!fired(&mut d, a, b));
        assert!(d.view(DuelRole::Attacker).reloading);
        // Asking again while reloading changes nothing.
        d.aim(DuelRole::Attacker, &frame(PI, 0.0, true), true);
        assert!((1..reload).all(|_| !fired(&mut d, a, b)));
        // A reload later: full again and the held trigger fires; the request
        // sent mid-reload was not queued for later.
        assert!(fired(&mut d, a, b));
        assert_eq!(d.view(DuelRole::Attacker).ammo, 24);
        assert!(!d.view(DuelRole::Attacker).reloading);
        assert_eq!((0..2 * r).filter(|_| fired(&mut d, a, b)).count(), 2);
    }

    #[test]
    fn a_reload_request_is_used_once() {
        // Rook: interval 133 ms, reload 2.2 s. Tick 1 fires (clock 1); tick 2
        // applies three frames, a reload request on the first only (clocks 2..=4).
        let (r, reload) = (rifle(), t(2200));
        let (mut d, a, b) = firing_away(Rook, false);
        fired(&mut d, a, b);
        let held = frame(PI, 0.0, true);
        let three = [
            as_fired(&held, true, a),
            as_fired(&held, false, a),
            as_fired(&held, false, a),
        ];
        let step = d.combat.tick(2, still([a, b]), [&three, &[]], &[], &[]);
        assert!(
            step.shots.is_empty() && d.view(DuelRole::Attacker).reloading,
            "a request on the first of 3 frames still counts"
        );
        // One frame per tick from tick 3: clock = tick + 2. The reload ends
        // at clock 2 + reload (tick `reload`); the old request must not
        // start another, so the next 8 intervals hold 9 pulls.
        for _ in 3..reload {
            fired(&mut d, a, b);
        }
        let pulls = (0..=8 * r).filter(|_| fired(&mut d, a, b)).count();
        assert_eq!(pulls, 9, "every interval after the reload");
    }

    #[test]
    fn a_reload_request_with_a_full_magazine_is_ignored() {
        let (mut d, a, b) = firing_away(Pawn, true);
        d.aim(DuelRole::Attacker, &frame(PI, 0.0, false), true);
        d.tick(1, a, b, &[], &[]);
        assert!(!d.view(DuelRole::Attacker).reloading);
        assert_eq!(d.view(DuelRole::Attacker).ammo, 8);
    }

    #[test]
    fn reaching_zero_health_ends_the_duel() {
        let (a, b) = close(5.0);
        let mut d = duel(Queen, Pawn);
        d.aim(DuelRole::Attacker, &frame(0.0, chest(5.0), true), false);
        // Heavy, 18 per shot, a pull every 133 ms: the 6th pull kills.
        let h = rifle();
        let ended = (1..=10 * h).find_map(|t| d.tick(1, a, b, &[], &[]).outcome.map(|o| (t, o)));
        assert_eq!(
            ended,
            Some((
                1 + 5 * h,
                Outcome {
                    winner: DuelRole::Attacker,
                    reason: DuelEndReason::Eliminated,
                    attacker_health: 100,
                    defender_health: 0,
                }
            ))
        );
    }

    #[test]
    fn nobody_fires_before_their_first_frame_and_a_held_trigger_keeps_firing() {
        let (a, b) = close(5.0);
        let mut d = duel(Rook, Pawn);
        assert!(d.tick(1, a, b, &[], &[]).shots.is_empty());
        d.aim(DuelRole::Attacker, &frame(0.0, chest(5.0), true), false);
        let fired = (0..2 * rifle())
            .filter(|_| !d.tick(1, a, b, &[], &[]).shots.is_empty())
            .count();
        assert_eq!(fired, 2);
        d.release(DuelRole::Attacker);
        assert!((0..20).all(|_| d.tick(1, a, b, &[], &[]).shots.is_empty()));
    }

    #[test]
    fn eliminating_each_other_on_the_same_tick_goes_to_the_defender() {
        let (a, b) = close(5.0);
        let mut d = duel(Queen, Queen);
        d.aim(DuelRole::Attacker, &frame(0.0, chest(5.0), true), false);
        d.aim(DuelRole::Defender, &frame(PI, chest(5.0), true), false);
        let outcome = (0..10 * rifle()).find_map(|_| d.tick(1, a, b, &[], &[]).outcome);
        assert_eq!(
            outcome.map(|o| (o.winner, o.attacker_health, o.defender_health)),
            Some((DuelRole::Defender, 0, 0))
        );
    }

    #[test]
    fn on_timeout_more_health_wins_and_a_tie_goes_to_the_defender() {
        let (a, b) = close(5.0);
        // One rook shot each way or not, then time runs out.
        let after = |attacker_shoots: bool, defender_shoots: bool| {
            let mut d = duel(Rook, Rook);
            if attacker_shoots {
                d.aim(DuelRole::Attacker, &frame(0.0, chest(5.0), true), false);
            }
            if defender_shoots {
                d.aim(DuelRole::Defender, &frame(PI, chest(5.0), true), false);
            }
            d.tick(1, a, b, &[], &[]);
            d.timeout()
        };
        let o = after(true, false);
        assert_eq!(
            (o.winner, o.reason, o.attacker_health, o.defender_health),
            (DuelRole::Attacker, DuelEndReason::Timeout, 100, 86)
        );
        assert_eq!(after(false, true).winner, DuelRole::Defender);
        assert_eq!(after(true, true).winner, DuelRole::Defender);
    }

    #[test]
    fn an_abandoned_duel_goes_to_the_other_duelist() {
        let o = duel(Pawn, Pawn).abandoned(DuelRole::Attacker);
        assert_eq!(
            (o.winner, o.reason),
            (DuelRole::Defender, DuelEndReason::Abandoned)
        );
    }

    #[test]
    fn every_shot_and_every_hit_is_counted_for_its_shooter() {
        let (a, b) = close(5.0);
        let mut d = duel(Rook, Pawn);
        d.aim(DuelRole::Attacker, &frame(0.0, chest(5.0), true), false);
        let pulls = (0..2 * rifle())
            .filter(|_| !d.tick(1, a, b, &[], &[]).shots.is_empty())
            .count() as u32;
        assert_eq!(pulls, 2);
        assert_eq!(
            d.shot_count(DuelRole::Attacker),
            ShotCount { shots: 2, hits: 2 }
        );
        assert_eq!(
            d.shot_count(DuelRole::Defender),
            ShotCount { shots: 0, hits: 0 }
        );
    }

    #[test]
    fn a_miss_or_a_shot_stopped_by_cover_counts_as_a_shot_without_a_hit() {
        let mut d = duel(Pawn, Pawn);
        d.aim(DuelRole::Attacker, &frame(0.0, 0.0, true), false); // facing away
        d.tick(1, WHITE, BLACK, &[], &[]);
        assert_eq!(
            d.shot_count(DuelRole::Attacker),
            ShotCount { shots: 1, hits: 0 }
        );

        let blocker = [Aabb {
            min: [-1.0, 0.0, -1.0],
            max: [1.0, 3.0, 1.0],
        }];
        let mut d = duel(Pawn, Pawn);
        d.aim(DuelRole::Attacker, &frame(PI, chest(40.0), true), false);
        assert!(!d.tick(1, WHITE, BLACK, &blocker, &[]).shots[0].hit);
        assert_eq!(
            d.shot_count(DuelRole::Attacker),
            ShotCount { shots: 1, hits: 0 }
        );
    }

    #[test]
    fn a_shotgun_pull_counts_every_pellet_and_every_pellet_that_lands() {
        let (a, b) = close(3.0);
        let mut d = duel(Knight, Knight);
        d.yaw[1] = PI / 2.0; // side-on: every pellet lands
        d.aim(DuelRole::Attacker, &frame(0.0, chest(3.0), true), false);
        d.tick(1, a, b, &[], &[]);
        assert_eq!(
            d.shot_count(DuelRole::Attacker),
            ShotCount { shots: 8, hits: 8 }
        );

        let mut d = duel(Knight, Pawn);
        d.aim(DuelRole::Attacker, &frame(PI, chest(40.0), true), false);
        d.tick(1, WHITE, BLACK, &[], &[]);
        assert_eq!(
            d.shot_count(DuelRole::Attacker),
            ShotCount { shots: 8, hits: 1 }
        );
    }

    #[test]
    fn the_fatal_ticks_shots_are_counted_for_both_duelists() {
        let (a, b) = close(5.0);
        let mut d = duel(Queen, Queen);
        d.aim(DuelRole::Attacker, &frame(0.0, chest(5.0), true), false);
        d.aim(DuelRole::Defender, &frame(PI, chest(5.0), true), false);
        let outcome = (0..10 * rifle()).find_map(|_| d.tick(1, a, b, &[], &[]).outcome);
        assert_eq!(outcome.map(|o| o.winner), Some(DuelRole::Defender));
        // 18 a shot: the 6th pull of each is the fatal one.
        assert_eq!(
            d.shot_count(DuelRole::Attacker),
            ShotCount { shots: 6, hits: 6 }
        );
        assert_eq!(
            d.shot_count(DuelRole::Defender),
            ShotCount { shots: 6, hits: 6 }
        );
    }
}
