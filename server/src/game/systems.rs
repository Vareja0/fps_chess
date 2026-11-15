//! Systems run once per tick over the ECS world.

use std::collections::VecDeque;

use shared::{
    movement,
    protocol::{EntityKind, EntityState, InputFrame},
};

use super::components::{ChessPiece, NetId, Player, Transform};

/// Apply every queued input for one player, in order.
pub fn apply_inputs(
    world: &mut hecs::World,
    entity: hecs::Entity,
    pending: &mut VecDeque<InputFrame>,
    ack: &mut u32,
    dt: f32,
) {
    let Ok(mut t) = world.get::<&mut Transform>(entity) else {
        pending.clear();
        return;
    };
    while let Some(input) = pending.pop_front() {
        t.pos = movement::step(t.pos, &input, dt);
        t.yaw = input.yaw;
        *ack = input.seq;
    }
}

/// Serialisable state of every networked entity.
pub fn snapshot(world: &hecs::World) -> Vec<EntityState> {
    let mut out = Vec::new();
    for (_, (id, t, player)) in world.query::<(&NetId, &Transform, &Player)>().iter() {
        out.push(EntityState {
            id: id.0,
            kind: EntityKind::Player {
                name: player.name.clone(),
            },
            pos: t.pos,
            yaw: t.yaw,
        });
    }
    for (_, (id, t, cp)) in world.query::<(&NetId, &Transform, &ChessPiece)>().iter() {
        out.push(EntityState {
            id: id.0,
            kind: EntityKind::Piece {
                color: cp.piece.color,
                piece: cp.piece.kind,
            },
            pos: t.pos,
            yaw: t.yaw,
        });
    }
    out
}
