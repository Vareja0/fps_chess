//! The bot's duelist (plan bot D6–D8b): from the snapshots a player gets to
//! the input frames a player sends.

use rand::{rngs::StdRng, SeedableRng};
use shared::{
    arena::Arena,
    chess::PieceKind,
    protocol::{Difficulty, EntityKind, EntityState, InputFrame, NetId, ShotEvent, WeaponView},
    ticks,
};

pub mod sight;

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
    #[allow(dead_code)]
    level: Difficulty,
    #[allow(dead_code)]
    rng: StdRng,
    /// Snapshots left in the countdown, when it only aims.
    countdown: u32,
    /// Where it last saw or heard the enemy (feet), and whether it sees them now.
    last_known: Option<[f32; 3]>,
    seeing: bool,
    yaw: f32,
    pitch: f32,
}

impl DuelBrain {
    pub fn new(setup: DuelSetup, level: Difficulty, seed: u64) -> Self {
        let countdown = ticks(setup.countdown_ms as u32);
        let yaw = setup.spawn_yaw;
        Self {
            setup,
            level,
            rng: StdRng::seed_from_u64(seed),
            countdown,
            last_known: None,
            seeing: false,
            yaw,
            pitch: 0.0,
        }
    }

    /// A resent duel state (a pause, a rejoin): the countdown it will run.
    pub fn countdown(&mut self, ms: u64) {
        self.countdown = ticks(ms as u32);
    }

    /// Where it believes the enemy is (feet), if anywhere.
    pub fn last_known(&self) -> Option<[f32; 3]> {
        self.last_known
    }

    pub fn sees_enemy(&self) -> bool {
        self.seeing
    }

    /// The frame to send for this snapshot (`seq` and `view_tick` are the
    /// caller's).
    pub fn on_snapshot(&mut self, entities: &[EntityState], shots: &[ShotEvent]) -> InputFrame {
        let me = entities.iter().find(|e| e.id == self.setup.me);
        let enemy = entities
            .iter()
            .find(|e| e.id != self.setup.me && matches!(e.kind, EntityKind::Player { .. }));
        let my_pos = me.map_or(self.setup.spawn_pos, |e| e.pos);
        self.seeing = enemy.is_some_and(|e| sight::sees(&self.setup.arena, my_pos, e.pos));
        if let (true, Some(e)) = (self.seeing, enemy) {
            self.last_known = Some(e.pos);
        } else if let Some(shot) =
            enemy.and_then(|e| shots.iter().rev().find(|s| s.shooter == e.id))
        {
            self.last_known = Some(sight::feet_of_eye(shot.origin));
        }
        let aiming_only = self.countdown > 0;
        self.countdown = self.countdown.saturating_sub(1);
        if let Some(target) = self.last_known {
            let (yaw, pitch) = look_at(my_pos, target);
            self.yaw = yaw;
            self.pitch = pitch;
        }
        let frame = InputFrame::neutral(0, self.yaw, self.pitch);
        if aiming_only {
            return frame;
        }
        frame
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
