//! Systems run once per tick over the ECS world.

use std::collections::VecDeque;

use shared::{
    movement,
    protocol::{DuelRole, EntityKind, EntityState, InputFrame},
};

use super::{
    components::{NetId, Player, Transform},
    duel::DuelistView,
};

/// What one player's queued inputs did this tick.
#[derive(Debug, Default)]
pub struct Applied {
    /// The last frame applied, if any.
    pub last: Option<InputFrame>,
    /// Some applied frame asked for a reload.
    pub reload: bool,
}

/// Apply every queued input for one player, in order. A frame with a
/// non-finite value is acknowledged but not applied (nor its `reload`), so
/// it can never put a NaN into the world.
pub fn apply_inputs(
    world: &mut hecs::World,
    entity: hecs::Entity,
    pending: &mut VecDeque<InputFrame>,
    ack: &mut u32,
    dt: f32,
) -> Applied {
    let Ok(mut t) = world.get::<&mut Transform>(entity) else {
        pending.clear();
        return Applied::default();
    };
    let mut applied = Applied::default();
    while let Some(input) = pending.pop_front() {
        *ack = input.seq;
        let values = [input.move_x, input.move_z, input.yaw, input.pitch];
        if !values.iter().all(|v| v.is_finite()) {
            continue;
        }
        t.pos = movement::step(t.pos, &input, dt);
        t.yaw = input.yaw;
        applied.reload |= input.reload;
        applied.last = Some(input);
    }
    applied
}

/// Serialisable state of every networked entity; duelist state by role.
pub fn snapshot(world: &hecs::World, view: impl Fn(DuelRole) -> DuelistView) -> Vec<EntityState> {
    let mut out = Vec::new();
    for (_, (id, t, player)) in world.query::<(&NetId, &Transform, &Player)>().iter() {
        out.push(EntityState {
            id: id.0,
            kind: EntityKind::Player {
                name: player.name.clone(),
                health: view(player.role).health,
                ammo: view(player.role).ammo,
                reloading: view(player.role).reloading,
            },
            pos: t.pos,
            yaw: t.yaw,
        });
    }
    out
}
