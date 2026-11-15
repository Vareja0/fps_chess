//! Systems run once per tick over the ECS world.

use std::collections::VecDeque;

use shared::{
    movement,
    protocol::{DuelRole, EntityKind, EntityState, InputFrame},
};

use super::components::{NetId, Player, Transform};

/// Apply every queued input for one player, in order. Returns the last
/// frame applied, if any. A frame with a non-finite value is acknowledged
/// but not applied, so it can never put a NaN into the world.
pub fn apply_inputs(
    world: &mut hecs::World,
    entity: hecs::Entity,
    pending: &mut VecDeque<InputFrame>,
    ack: &mut u32,
    dt: f32,
) -> Option<InputFrame> {
    let Ok(mut t) = world.get::<&mut Transform>(entity) else {
        pending.clear();
        return None;
    };
    let mut last = None;
    while let Some(input) = pending.pop_front() {
        *ack = input.seq;
        let values = [input.move_x, input.move_z, input.yaw, input.pitch];
        if !values.iter().all(|v| v.is_finite()) {
            continue;
        }
        t.pos = movement::step(t.pos, &input, dt);
        t.yaw = input.yaw;
        last = Some(input);
    }
    last
}

/// Serialisable state of every networked entity; `health` by duel role.
pub fn snapshot(world: &hecs::World, health: impl Fn(DuelRole) -> u32) -> Vec<EntityState> {
    let mut out = Vec::new();
    for (_, (id, t, player)) in world.query::<(&NetId, &Transform, &Player)>().iter() {
        out.push(EntityState {
            id: id.0,
            kind: EntityKind::Player {
                name: player.name.clone(),
                health: health(player.role),
                ammo: 0,
                reloading: false,
            },
            pos: t.pos,
            yaw: t.yaw,
        });
    }
    out
}
