//! Where the bot's duelist goes, and when it uses its trait (plan bot D8,
//! D8b): engage, seek, flank, cover, re-chosen every 200 ms.

use shared::{
    movement::{trait_for, Trait},
    ticks,
    weapons::WeaponKind,
    DUEL_HEALTH,
};

use super::{nav::Cell, sight, DuelBrain};
use crate::game::bot::difficulty::TraitUse;

/// What the duelist is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// It sees the enemy: strafe and keep its range.
    Engage,
    /// Walk to where the enemy was last seen or heard (or their spawn).
    Seek,
    /// Walk round to a new angle on an enemy unseen for a while.
    Flank,
    /// Get out of sight to reload or after being hurt.
    Cover,
}

/// Decisions are re-made this often, ticks (200 ms).
pub const DECIDE_EVERY: u32 = ticks(200);
/// Below this share of its health it is hurt (plan bot D8).
const HURT_PERCENT: u32 = 35;
/// Cover is sought this close, metres.
const COVER_RADIUS: f32 = 8.0;
/// Unseen this long, it flanks (Normal and Hard).
const FLANK_AFTER_MS: u32 = 2000;
/// A flank is at least this far to the side of the straight line.
const FLANK_SIDE: f32 = 4.0;
/// A waypoint is reached this close, metres.
const REACHED: f32 = 0.45;

/// The range a weapon fights best at, metres (plan bot D8).
pub fn preferred_range(w: WeaponKind) -> f32 {
    match w {
        WeaponKind::Pistol => 12.0,
        WeaponKind::Shotgun => 5.0,
        WeaponKind::Smg => 9.0,
        WeaponKind::AssaultRifle => 16.0,
        WeaponKind::Heavy => 14.0,
    }
}

fn flat(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn unit(v: [f32; 2]) -> [f32; 2] {
    let l = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if l < 1e-5 {
        [0.0, 0.0]
    } else {
        [v[0] / l, v[1] / l]
    }
}

impl DuelBrain {
    pub(super) fn hurt(health: u32) -> bool {
        health * 100 < DUEL_HEALTH * HURT_PERCENT
    }

    /// Pick a mode and, for the walking ones, a path.
    pub(super) fn decide(&mut self, my_pos: [f32; 3], health: u32, ammo: u32, reloading: bool) {
        let tactics = self.level.tactics;
        let hurt = Self::hurt(health);
        if self.seeing {
            self.unseen_since = self.tick;
        }
        let covering = self.mode == Mode::Cover && self.tick < self.cover_until;
        if covering && (reloading || !self.path_done()) {
            return;
        }
        if tactics && self.seeing && !covering && (ammo == 0 || (hurt && !self.hurt_cover_used)) {
            self.hurt_cover_used |= hurt;
            self.mode = Mode::Cover;
            self.cover_until = self.tick + ticks(3000);
            let path = self.cover_path(my_pos);
            self.set_path(path);
            return;
        }
        if self.seeing {
            self.mode = Mode::Engage;
            self.set_path(Vec::new());
            return;
        }
        let unseen_long = self.tick.saturating_sub(self.unseen_since) >= ticks(FLANK_AFTER_MS);
        if self.mode == Mode::Flank && !self.path_done() {
            return;
        }
        if tactics && unseen_long && self.mode != Mode::Flank {
            if let Some(path) = self.flank_path(my_pos) {
                self.mode = Mode::Flank;
                self.set_path(path);
                return;
            }
        }
        if self.mode == Mode::Seek && !self.path_done() {
            return;
        }
        self.mode = Mode::Seek;
        let target = self.last_known.unwrap_or(self.enemy_spawn);
        let path = self.grid.path(my_pos, target).unwrap_or_default();
        self.set_path(path);
    }

    fn set_path(&mut self, cells: Vec<Cell>) {
        self.path = cells.into_iter().map(|c| self.grid.centre(c)).collect();
        self.path_i = 0;
    }

    pub(super) fn path_done(&self) -> bool {
        self.path_i >= self.path.len()
    }

    #[cfg(test)]
    /// Where its current path ends.
    pub fn destination(&self) -> Option<[f32; 3]> {
        self.path.last().copied()
    }

    /// The nearest cell within `COVER_RADIUS` out of the enemy's sight.
    fn cover_path(&self, my_pos: [f32; 3]) -> Vec<Cell> {
        let Some(enemy) = self.last_known else {
            return Vec::new();
        };
        let best = self
            .grid
            .cells()
            .filter(|c| flat(self.grid.centre(*c), my_pos) <= COVER_RADIUS)
            .filter(|c| !sight::sees(&self.setup.arena, self.grid.centre(*c), enemy))
            .min_by(|a, b| {
                flat(self.grid.centre(*a), my_pos).total_cmp(&flat(self.grid.centre(*b), my_pos))
            });
        best.and_then(|c| self.grid.path(my_pos, self.grid.centre(c)))
            .unwrap_or_default()
    }

    /// The nearest cell (every other one, within 12 m of the enemy) with a
    /// view of where the enemy was, well off the straight line to them.
    fn flank_path(&self, my_pos: [f32; 3]) -> Option<Vec<Cell>> {
        let enemy = self.last_known?;
        let line = unit([my_pos[0] - enemy[0], my_pos[2] - enemy[2]]);
        let side = |p: [f32; 3]| {
            let (dx, dz) = (p[0] - enemy[0], p[2] - enemy[2]);
            (dx * line[1] - dz * line[0]).abs()
        };
        let best = self
            .grid
            .cells()
            .filter(|c| (c.0 + c.1) % 2 == 0)
            .map(|c| (c, self.grid.centre(c)))
            .filter(|(_, p)| flat(*p, enemy) <= 12.0 && side(*p) >= FLANK_SIDE)
            .filter(|(_, p)| sight::sees(&self.setup.arena, *p, enemy))
            .min_by(|a, b| flat(a.1, my_pos).total_cmp(&flat(b.1, my_pos)))?;
        self.grid.path(my_pos, best.1)
    }

    /// The world direction (x, z) it wants to move this tick.
    pub(super) fn steer(&mut self, my_pos: [f32; 3]) -> [f32; 2] {
        match self.mode {
            Mode::Engage => self.engage(my_pos),
            Mode::Cover if self.path.is_empty() => {
                // Nowhere to hide: back away.
                self.last_known
                    .map_or([0.0, 0.0], |e| unit([my_pos[0] - e[0], my_pos[2] - e[2]]))
            }
            _ => {
                while let Some(wp) = self.path.get(self.path_i) {
                    if flat(*wp, my_pos) > REACHED {
                        return unit([wp[0] - my_pos[0], wp[2] - my_pos[2]]);
                    }
                    self.path_i += 1;
                }
                [0.0, 0.0]
            }
        }
    }

    /// Strafe across the line to the enemy, switching side now and then,
    /// and close or open the range to its weapon's best.
    fn engage(&mut self, my_pos: [f32; 3]) -> [f32; 2] {
        let Some(enemy) = self.last_known else {
            return [0.0, 0.0];
        };
        if self.tick >= self.strafe_until {
            self.strafe = -self.strafe;
            let (lo, hi) = self.level.strafe_ms;
            self.strafe_until = self.tick + ticks(self.rng_ms(lo, hi));
            self.switched = true;
        }
        let to = unit([enemy[0] - my_pos[0], enemy[2] - my_pos[2]]);
        let across = [-to[1] * self.strafe, to[0] * self.strafe];
        let d = flat(enemy, my_pos);
        let want = preferred_range(self.setup.weapon.kind);
        let along = if d > want + 2.0 {
            0.7
        } else if d < want - 2.0 {
            -0.7
        } else {
            0.0
        };
        let wish = unit([across[0] + to[0] * along, across[1] + to[1] * along]);
        // A wall ahead on this side: go the other way.
        let ahead = [
            my_pos[0] + wish[0] * 0.8,
            my_pos[1],
            my_pos[2] + wish[1] * 0.8,
        ];
        if self
            .grid
            .cell_at(ahead)
            .is_none_or(|c| !self.grid.walkable(c))
        {
            self.strafe = -self.strafe;
            return unit([-across[0] + to[0] * along, -across[1] + to[1] * along]);
        }
        wish
    }

    /// The trait key this tick, and the jump key (plan bot D8): presses
    /// last one frame, the rook's sprint is held.
    pub(super) fn trait_keys(
        &mut self,
        my_pos: [f32; 3],
        health: u32,
        cooldown: u16,
        wish: [f32; 2],
    ) -> (bool, bool) {
        let use_ = self.level.traits;
        if use_ == TraitUse::Never {
            return (false, false);
        }
        let ready = cooldown == 0;
        let moving = wish != [0.0, 0.0];
        let enemy_far = self
            .last_known
            .is_some_and(|e| flat(e, my_pos) > preferred_range(self.setup.weapon.kind) + 5.0);
        let tactical = use_ == TraitUse::Tactical;
        let fleeing = tactical && self.seeing && Self::hurt(health) && moving && ready;
        let (mut ability, mut jump) = (false, false);
        match trait_for(self.setup.piece) {
            Trait::Sprint => {
                let far_walk = self.path.len().saturating_sub(self.path_i) > 16;
                return (!self.seeing && far_walk && moving, false);
            }
            Trait::Charge => ability = self.seeing && enemy_far && ready,
            Trait::DoubleJump => {
                if self.switched {
                    jump = true;
                    self.air_jump_at = Some(self.tick + ticks(250));
                } else if self.air_jump_at.is_some_and(|t| self.tick >= t) {
                    jump = true;
                    self.air_jump_at = None;
                }
            }
            Trait::Dash | Trait::DiagonalDash | Trait::Blink => ability = fleeing,
        }
        self.switched = false;
        let ability = ability && !self.pressed_ability;
        self.pressed_ability = ability;
        let jump = jump && !self.pressed_jump;
        self.pressed_jump = jump;
        (ability, jump)
    }
}
