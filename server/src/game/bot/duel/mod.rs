//! The bot's duelist (plan bot D6–D8b): from the snapshots a player gets to
//! the input frames a player sends.

use rand::{rngs::StdRng, Rng, SeedableRng};
use shared::{
    arena::Arena,
    chess::PieceKind,
    protocol::{Difficulty, EntityKind, EntityState, InputFrame, NetId, ShotEvent, WeaponView},
    ticks,
};

use super::difficulty::{self, DuelLevel};

pub mod nav;
pub mod sight;
mod tactics;

use nav::NavGrid;
use tactics::{Mode, DECIDE_EVERY};

/// Everything a duel's `match_state` tells the bot about its duel.
pub struct DuelSetup {
    pub arena: Arena,
    pub me: NetId,
    pub piece: PieceKind,
    pub weapon: WeaponView,
    pub spawn_pos: [f32; 3],
    pub spawn_yaw: f32,
    /// **Duel countdown** left when the state was sent.
    pub countdown_ms: u64,
}

/// One duel's worth of the bot's fighting.
pub struct DuelBrain {
    setup: DuelSetup,
    level: DuelLevel,
    rng: StdRng,
    /// Snapshots seen this duel.
    tick: u32,
    /// Snapshots left in the countdown, when it only aims.
    countdown: u32,
    /// Where it last saw or heard the enemy (feet), and whether it sees them now.
    last_known: Option<[f32; 3]>,
    seeing: bool,
    /// Snapshots of unbroken sight, and the tick its reaction to first sight ends.
    sight_ticks: u32,
    react_until: u32,
    /// The look it wanted last tick (for the target's angular speed) and the
    /// wandering direction of its aim error.
    last_wanted: Option<(f32, f32)>,
    error_phase: f32,
    on_target: bool,
    yaw: f32,
    pitch: f32,
    /// A press frame was sent last tick: never two in a row.
    pressed_reload: bool,
    pressed_ability: bool,
    pressed_jump: bool,
    /// Its map of the arena, and the enemy's spawn (where to look first).
    grid: NavGrid,
    enemy_spawn: [f32; 3],
    mode: Mode,
    /// The path it walks (cell centres) and the next waypoint.
    path: Vec<[f32; 3]>,
    path_i: usize,
    next_decision: u32,
    /// Strafe side (±1), until when, and whether it just switched.
    strafe: f32,
    strafe_until: u32,
    switched: bool,
    /// The last tick it saw the enemy.
    unseen_since: u32,
    cover_until: u32,
    /// It already hid once for being hurt (no healing: hiding again would only stall).
    hurt_cover_used: bool,
    /// The knight's second jump, in the air.
    air_jump_at: Option<u32>,
}

impl DuelBrain {
    pub fn new(setup: DuelSetup, level: Difficulty, seed: u64) -> Self {
        let countdown = ticks(setup.countdown_ms as u32);
        let yaw = setup.spawn_yaw;
        let mut rng = StdRng::seed_from_u64(seed);
        let error_phase = rng.gen_range(0.0..std::f32::consts::TAU);
        let grid = NavGrid::new(&setup.arena);
        let [a, b] = setup.arena.spawns;
        let near =
            |p: [f32; 3]| (p[0] - setup.spawn_pos[0]).powi(2) + (p[2] - setup.spawn_pos[2]).powi(2);
        let enemy_spawn = if near(a) <= near(b) { b } else { a };
        Self {
            setup,
            level: difficulty::duel(level),
            rng,
            tick: 0,
            countdown,
            last_known: None,
            seeing: false,
            sight_ticks: 0,
            react_until: 0,
            last_wanted: None,
            error_phase,
            on_target: false,
            yaw,
            pitch: 0.0,
            pressed_reload: false,
            pressed_ability: false,
            pressed_jump: false,
            grid,
            enemy_spawn,
            mode: Mode::Seek,
            path: Vec::new(),
            path_i: 0,
            next_decision: 1,
            strafe: 1.0,
            strafe_until: 0,
            switched: false,
            unseen_since: 0,
            cover_until: 0,
            hurt_cover_used: false,
            air_jump_at: None,
        }
    }

    /// A resent duel state (a pause, a rejoin): the countdown it will run.
    pub fn countdown(&mut self, ms: u64) {
        self.countdown = ticks(ms as u32);
    }

    #[cfg(test)]
    /// Where it believes the enemy is (feet), if anywhere.
    pub fn last_known(&self) -> Option<[f32; 3]> {
        self.last_known
    }

    #[cfg(test)]
    pub fn sees_enemy(&self) -> bool {
        self.seeing
    }

    /// The frame to send for this snapshot (`seq` and `view_tick` are the
    /// caller's).
    pub fn on_snapshot(&mut self, entities: &[EntityState], shots: &[ShotEvent]) -> InputFrame {
        self.tick += 1;
        let me = entities.iter().find(|e| e.id == self.setup.me);
        let enemy = entities.iter().find(|e| e.id != self.setup.me);
        let my_pos = me.map_or(self.setup.spawn_pos, |e| e.pos);
        let (health, ammo, reloading) = match me.map(|e| &e.kind) {
            Some(EntityKind::Player {
                health,
                ammo,
                reloading,
                ..
            }) => (*health, *ammo, *reloading),
            None => (0, 0, false),
        };
        let cooldown = me.map_or(0, |e| e.ability.cooldown);
        self.perceive(my_pos, enemy, shots);
        let aiming_only = self.countdown > 0;
        self.countdown = self.countdown.saturating_sub(1);
        self.aim(my_pos);
        let mut frame = InputFrame::neutral(0, self.yaw, self.pitch);
        if aiming_only {
            return frame;
        }
        let reacting = self.tick < self.react_until;
        frame.fire = self.seeing && !reacting && self.on_target && ammo > 0 && !reloading;
        frame.reload = self.reload_press(ammo, reloading);
        if self.tick >= self.next_decision {
            self.decide(my_pos, health, ammo, reloading);
            self.next_decision = self.tick + DECIDE_EVERY;
        }
        let wish = self.steer(my_pos);
        // The wish in the bot's own axes: forward is (-sin, -cos) of its yaw.
        let (s, c) = self.yaw.sin_cos();
        frame.move_z = -wish[0] * s - wish[1] * c;
        frame.move_x = wish[0] * c - wish[1] * s;
        let (ability, jump) = self.trait_keys(my_pos, health, cooldown, wish);
        frame.ability = ability;
        frame.jump = jump;
        frame
    }

    /// A random duration in [lo, hi] ms.
    fn rng_ms(&mut self, lo: u32, hi: u32) -> u32 {
        self.rng.gen_range(lo..=hi)
    }

    /// Sight, then hearing (plan bot D7).
    fn perceive(&mut self, my_pos: [f32; 3], enemy: Option<&EntityState>, shots: &[ShotEvent]) {
        let was_seeing = self.seeing;
        self.seeing = enemy.is_some_and(|e| sight::sees(&self.setup.arena, my_pos, e.pos));
        match (self.seeing, enemy) {
            (true, Some(e)) => self.last_known = Some(e.pos),
            _ => {
                if let Some(shot) =
                    enemy.and_then(|e| shots.iter().rev().find(|s| s.shooter == e.id))
                {
                    self.last_known = Some(sight::feet_of_eye(shot.origin));
                }
            }
        }
        if self.seeing && !was_seeing {
            self.react_until = self.tick + ticks(self.level.reaction_ms);
            self.sight_ticks = 0;
        }
        self.sight_ticks = if self.seeing { self.sight_ticks + 1 } else { 0 };
    }

    /// Turn toward the aim point: the enemy plus an error that settles with
    /// sight and grows with the target's angular speed; nothing while it
    /// reacts (plan bot D8).
    fn aim(&mut self, my_pos: [f32; 3]) {
        let Some(target) = self.last_known else {
            self.on_target = false;
            return;
        };
        if self.tick < self.react_until {
            return;
        }
        let (want_yaw, want_pitch) = look_at(my_pos, target);
        let speed_deg_s = self.last_wanted.map_or(0.0, |(y, p)| {
            (wrap(want_yaw - y).abs() + (want_pitch - p).abs()).to_degrees() * TICK_HZ
        });
        self.last_wanted = Some((want_yaw, want_pitch));
        let l = self.level;
        let error_deg = if self.seeing {
            let settled = (self.sight_ticks as f32 / TICK_HZ).min(1.0);
            let base = l.aim_start_deg + (l.aim_end_deg - l.aim_start_deg) * settled;
            (base + 0.15 * speed_deg_s).min(l.aim_start_deg)
        } else {
            l.aim_start_deg
        };
        self.error_phase += self.rng.gen_range(-0.25..0.25);
        let e = error_deg.to_radians();
        let aim_yaw = want_yaw + e * self.error_phase.cos();
        let aim_pitch = want_pitch + 0.5 * e * self.error_phase.sin();
        let step = (l.turn_deg_s / TICK_HZ).to_radians();
        let dy = wrap(aim_yaw - self.yaw);
        let dp = aim_pitch - self.pitch;
        self.yaw = wrap(self.yaw + dy.clamp(-step, step));
        self.pitch = (self.pitch + dp.clamp(-step, step)).clamp(-1.4, 1.4);
        let off = wrap(aim_yaw - self.yaw)
            .abs()
            .max((aim_pitch - self.pitch).abs());
        self.on_target = off.to_degrees() < ON_TARGET_DEG;
    }

    /// Reload when empty; with tactics, also below 30 % out of sight. A press
    /// lasts one frame.
    fn reload_press(&mut self, ammo: u32, reloading: bool) -> bool {
        let low = ammo * 10 < self.setup.weapon.magazine * 3;
        let want = !reloading && (ammo == 0 || (self.level.tactics && low && !self.seeing));
        let press = want && !self.pressed_reload;
        self.pressed_reload = press;
        press
    }
}

const TICK_HZ: f32 = shared::TICK_RATE_HZ as f32;

/// It fires when its aim is this close to its aim point, degrees.
const ON_TARGET_DEG: f32 = 1.5;

/// An angle in (-PI, PI].
fn wrap(a: f32) -> f32 {
    let t = std::f32::consts::TAU;
    let r = (a + std::f32::consts::PI).rem_euclid(t) - std::f32::consts::PI;
    if r <= -std::f32::consts::PI {
        r + t
    } else {
        r
    }
}

/// Yaw and pitch from an eye over `from` to the chest over `to` (feet).
pub fn look_at(from: [f32; 3], to: [f32; 3]) -> (f32, f32) {
    let eye = from[1] + crate::game::duel::EYE_HEIGHT;
    let chest = to[1] + 1.2;
    let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
    let yaw = (-dx).atan2(-dz);
    let pitch = (chest - eye).atan2((dx * dx + dz * dz).sqrt());
    (yaw, pitch)
}

#[cfg(test)]
mod tests;
