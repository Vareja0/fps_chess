//! The binary hot path (plan binary-wire, ADR-0010): `Snapshot` and `Input`
//! as compact little-endian WebSocket binary frames; every other message
//! stays JSON. Mirrored by hand in `client/src/net/wire.ts`; both are checked
//! against the golden bytes in `shared/wire/fixtures.json`.

use crate::{
    movement::AbilityState,
    protocol::{EntityKind, EntityState, InputFrame, ServerMessage, ShotEvent},
};

/// Why a frame could not be encoded or decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireError {
    /// A value does not fit its field (plan D4); send the JSON form instead.
    TooLarge,
    /// Unknown version or kind, truncated or extra bytes, bad UTF-8, unknown
    /// flag bits or entity kind (plan D6).
    Malformed,
}

/// First byte of every binary frame.
pub const VERSION: u8 = 2;
/// Second byte: what the frame holds.
const KIND_SNAPSHOT: u8 = 1;
const KIND_INPUT: u8 = 2;
/// The only entity kind so far: a player.
const ENTITY_PLAYER: u8 = 0;

/// Entity flag bits (plan D3).
const RELOADING: u8 = 1;
const ON_GROUND: u8 = 2;
const AIR_JUMP_USED: u8 = 4;
const HELD: u8 = 8;
const ENTITY_FLAGS: u8 = RELOADING | ON_GROUND | AIR_JUMP_USED | HELD;
/// Input flag bits.
const FIRE: u8 = 1;
const RELOAD: u8 = 2;
const JUMP: u8 = 4;
const ABILITY: u8 = 8;
const INPUT_FLAGS: u8 = FIRE | RELOAD | JUMP | ABILITY;

/// `msg` (a `ServerMessage::Snapshot`) as a binary frame; `TooLarge` when a
/// value does not fit its field, `Malformed` for any other message.
pub fn encode_snapshot(msg: &ServerMessage) -> Result<Vec<u8>, WireError> {
    let ServerMessage::Snapshot {
        tick,
        ack_input_seq,
        entities,
        shots,
    } = msg
    else {
        return Err(WireError::Malformed);
    };
    let mut w = Writer(vec![VERSION, KIND_SNAPSHOT]);
    w.u32(narrow(*tick)?);
    w.u32(*ack_input_seq);
    w.u8(narrow(entities.len())?);
    for e in entities {
        let EntityKind::Player {
            name,
            health,
            ammo,
            reloading,
        } = &e.kind;
        w.u32(narrow(e.id)?);
        w.u8(ENTITY_PLAYER);
        w.u8(narrow(name.len())?);
        w.0.extend_from_slice(name.as_bytes());
        w.u16(narrow(*health)?);
        w.u16(narrow(*ammo)?);
        let flags = flag(*reloading, RELOADING)
            | flag(e.on_ground, ON_GROUND)
            | flag(e.ability.air_jump_used, AIR_JUMP_USED)
            | flag(e.ability.held, HELD);
        w.u8(flags);
        w.f32s(&e.pos);
        w.f32s(&e.vel);
        w.f32(e.yaw);
        // The body pose, quantized (plan hitbox-pose D6).
        w.u8(e.pose.hop);
        w.i8(e.pose.forward);
        w.i8(e.pose.right);
        w.i8(e.pose.squash);
        w.u16(e.ability.cooldown);
        w.u8(e.ability.active);
        w.f32s(&e.ability.dir);
    }
    w.u8(narrow(shots.len())?);
    for s in shots {
        w.u32(narrow(s.shooter)?);
        w.u8(u8::from(s.hit.is_some()));
        w.u32(narrow(s.hit.unwrap_or(0))?);
        w.f32s(&s.origin);
        w.f32s(&s.dir);
        w.u16(narrow(s.damage)?);
        w.f32(s.length);
    }
    Ok(w.0)
}

/// A binary snapshot frame back into `ServerMessage::Snapshot`.
pub fn decode_snapshot(bytes: &[u8]) -> Result<ServerMessage, WireError> {
    let mut r = Reader::new(bytes, KIND_SNAPSHOT)?;
    let tick = u64::from(r.u32()?);
    let ack_input_seq = r.u32()?;
    let entities = (0..r.u8()?)
        .map(|_| {
            let id = u64::from(r.u32()?);
            if r.u8()? != ENTITY_PLAYER {
                return Err(WireError::Malformed);
            }
            let len = usize::from(r.u8()?);
            let name = std::str::from_utf8(r.take(len)?)
                .map_err(|_| WireError::Malformed)?
                .to_string();
            let health = u32::from(r.u16()?);
            let ammo = u32::from(r.u16()?);
            let flags = r.flags(ENTITY_FLAGS)?;
            let pos = r.f32s()?;
            let vel = r.f32s()?;
            let yaw = r.f32()?;
            let pose = crate::pose::Pose {
                hop: r.u8()?,
                forward: r.i8()?,
                right: r.i8()?,
                squash: r.i8()?,
            };
            let ability = AbilityState {
                cooldown: r.u16()?,
                active: r.u8()?,
                dir: r.f32s()?,
                air_jump_used: flags & AIR_JUMP_USED != 0,
                held: flags & HELD != 0,
            };
            Ok(EntityState {
                id,
                kind: EntityKind::Player {
                    name,
                    health,
                    ammo,
                    reloading: flags & RELOADING != 0,
                },
                pos,
                vel,
                on_ground: flags & ON_GROUND != 0,
                ability,
                yaw,
                pose,
            })
        })
        .collect::<Result<_, _>>()?;
    let shots = (0..r.u8()?)
        .map(|_| {
            let shooter = u64::from(r.u32()?);
            let has_hit = match r.u8()? {
                0 => false,
                1 => true,
                _ => return Err(WireError::Malformed),
            };
            let hit = u64::from(r.u32()?);
            if !has_hit && hit != 0 {
                return Err(WireError::Malformed);
            }
            Ok(ShotEvent {
                shooter,
                hit: has_hit.then_some(hit),
                origin: r.f32s()?,
                dir: r.f32s()?,
                damage: u32::from(r.u16()?),
                length: r.f32()?,
            })
        })
        .collect::<Result<_, _>>()?;
    r.end()?;
    Ok(ServerMessage::Snapshot {
        tick,
        ack_input_seq,
        entities,
        shots,
    })
}

/// An input frame as a binary frame (27 bytes).
pub fn encode_input(frame: &InputFrame) -> Result<Vec<u8>, WireError> {
    let mut w = Writer(vec![VERSION, KIND_INPUT]);
    w.u32(frame.seq);
    w.f32s(&[frame.move_x, frame.move_z, frame.yaw, frame.pitch]);
    let flags = flag(frame.fire, FIRE)
        | flag(frame.reload, RELOAD)
        | flag(frame.jump, JUMP)
        | flag(frame.ability, ABILITY);
    w.u8(flags);
    w.u32(narrow(frame.view_tick)?);
    Ok(w.0)
}

/// A binary input frame back into an `InputFrame`.
pub fn decode_input(bytes: &[u8]) -> Result<InputFrame, WireError> {
    let mut r = Reader::new(bytes, KIND_INPUT)?;
    let seq = r.u32()?;
    let [move_x, move_z, yaw, pitch] = r.f32s()?;
    let flags = r.flags(INPUT_FLAGS)?;
    let view_tick = u64::from(r.u32()?);
    r.end()?;
    Ok(InputFrame {
        seq,
        move_x,
        move_z,
        yaw,
        pitch,
        fire: flags & FIRE != 0,
        reload: flags & RELOAD != 0,
        jump: flags & JUMP != 0,
        ability: flags & ABILITY != 0,
        view_tick,
    })
}

fn flag(on: bool, bit: u8) -> u8 {
    u8::from(on) * bit
}

/// `v` in a narrower field, or `TooLarge` (plan D4: never truncated).
fn narrow<T: TryFrom<U>, U>(v: U) -> Result<T, WireError> {
    T::try_from(v).map_err(|_| WireError::TooLarge)
}

struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn i8(&mut self, v: i8) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32s(&mut self, vs: &[f32]) {
        for v in vs {
            self.f32(*v);
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    /// Past the header, which must be this version and `kind`.
    fn new(bytes: &'a [u8], kind: u8) -> Result<Self, WireError> {
        match bytes {
            [VERSION, k, rest @ ..] if *k == kind => Ok(Self { bytes: rest }),
            _ => Err(WireError::Malformed),
        }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], WireError> {
        if self.bytes.len() < n {
            return Err(WireError::Malformed);
        }
        let (head, rest) = self.bytes.split_at(n);
        self.bytes = rest;
        Ok(head)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N], WireError> {
        Ok(self.take(N)?.try_into().expect("took N bytes"))
    }
    fn u8(&mut self) -> Result<u8, WireError> {
        Ok(self.array::<1>()?[0])
    }
    fn i8(&mut self) -> Result<i8, WireError> {
        Ok(i8::from_le_bytes(self.array()?))
    }
    fn u16(&mut self) -> Result<u16, WireError> {
        Ok(u16::from_le_bytes(self.array()?))
    }
    fn u32(&mut self) -> Result<u32, WireError> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    fn f32(&mut self) -> Result<f32, WireError> {
        Ok(f32::from_le_bytes(self.array()?))
    }
    fn f32s<const N: usize>(&mut self) -> Result<[f32; N], WireError> {
        let mut out = [0.0; N];
        for v in &mut out {
            *v = self.f32()?;
        }
        Ok(out)
    }
    /// A flags byte with no bits outside `known`.
    fn flags(&mut self, known: u8) -> Result<u8, WireError> {
        let f = self.u8()?;
        if f & !known != 0 {
            return Err(WireError::Malformed);
        }
        Ok(f)
    }
    /// Nothing may follow the message.
    fn end(&self) -> Result<(), WireError> {
        if self.bytes.is_empty() {
            Ok(())
        } else {
            Err(WireError::Malformed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn fixtures() -> Vec<Value> {
        let text = include_str!("../wire/fixtures.json");
        let v: Value = serde_json::from_str(text).unwrap();
        v["cases"].as_array().unwrap().clone()
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    fn snapshot_case(name: &str) -> (ServerMessage, Vec<u8>) {
        let case = fixtures().into_iter().find(|c| c["name"] == name).unwrap();
        (
            serde_json::from_value(case["message"].clone()).unwrap(),
            unhex(case["hex"].as_str().unwrap()),
        )
    }

    #[test]
    fn w1_every_fixture_encodes_to_its_bytes_and_decodes_back() {
        for case in fixtures() {
            let bytes = unhex(case["hex"].as_str().unwrap());
            let name = case["name"].as_str().unwrap();
            match case["kind"].as_str().unwrap() {
                "snapshot" => {
                    let msg: ServerMessage =
                        serde_json::from_value(case["message"].clone()).unwrap();
                    assert_eq!(hex(&encode_snapshot(&msg).unwrap()), hex(&bytes), "{name}");
                    assert_eq!(decode_snapshot(&bytes).unwrap(), msg, "{name}");
                }
                "input" => {
                    let frame: InputFrame =
                        serde_json::from_value(case["message"].clone()).unwrap();
                    assert_eq!(hex(&encode_input(&frame).unwrap()), hex(&bytes), "{name}");
                    assert_eq!(decode_input(&bytes).unwrap(), frame, "{name}");
                }
                other => panic!("unknown kind {other}"),
            }
        }
    }

    #[test]
    fn w2_malformed_frames_are_rejected() {
        let (_, good) = snapshot_case("snapshot with 2 players and 2 shots");
        let bad = |edit: &dyn Fn(&mut Vec<u8>)| {
            let mut b = good.clone();
            edit(&mut b);
            decode_snapshot(&b)
        };
        assert_eq!(decode_snapshot(&[]), Err(WireError::Malformed), "empty");
        assert_eq!(bad(&|b| b[0] = 3), Err(WireError::Malformed), "version 3");
        // Version 1 had no body pose (plan hitbox-pose D6).
        assert_eq!(bad(&|b| b[0] = 1), Err(WireError::Malformed), "version 1");
        assert_eq!(bad(&|b| b[1] = 3), Err(WireError::Malformed), "kind 3");
        assert_eq!(
            bad(&|b| {
                b.pop();
            }),
            Err(WireError::Malformed),
            "short"
        );
        assert_eq!(bad(&|b| b.push(0)), Err(WireError::Malformed), "extra byte");
        // First entity: header 2 + tick 4 + ack 4 + count 1 = offset 11.
        assert_eq!(
            bad(&|b| b[11 + 4] = 1),
            Err(WireError::Malformed),
            "entity kind 1"
        );
        assert_eq!(
            bad(&|b| b[11 + 6] = 0xff),
            Err(WireError::Malformed),
            "bad UTF-8"
        );
        // Flags after id 4, kind 1, len 1, "alice" 5, health 2, ammo 2.
        assert_eq!(
            bad(&|b| b[11 + 15] |= 0x10),
            Err(WireError::Malformed),
            "flag bit 4"
        );
        let input = encode_input(&InputFrame::neutral(1, 0.0, 0.0)).unwrap();
        assert_eq!(
            decode_input(&input[..26]),
            Err(WireError::Malformed),
            "short input"
        );
        let mut v2 = input.clone();
        v2[0] = 3;
        assert_eq!(
            decode_input(&v2),
            Err(WireError::Malformed),
            "input version 3"
        );
        let mut flag4 = input.clone();
        flag4[22] = 0x10;
        assert_eq!(
            decode_input(&flag4),
            Err(WireError::Malformed),
            "input flag bit 4"
        );
        // The second shot (a miss): has-hit flag, then its hit id.
        let miss = good.len() - 39 + 4;
        assert_eq!(
            bad(&|b| b[miss] = 2),
            Err(WireError::Malformed),
            "has-hit 2"
        );
        assert_eq!(
            bad(&|b| b[miss + 1] = 9),
            Err(WireError::Malformed),
            "a miss with a hit id"
        );
        assert_eq!(
            decode_snapshot(&input),
            Err(WireError::Malformed),
            "an input is no snapshot"
        );
    }

    fn player(id: u64, name: &str, health: u32) -> EntityState {
        EntityState {
            id,
            kind: EntityKind::Player {
                name: name.into(),
                health,
                ammo: 8,
                reloading: false,
            },
            pos: [0.0; 3],
            vel: [0.0; 3],
            on_ground: true,
            ability: Default::default(),
            yaw: 0.0,
            pose: crate::pose::Pose::default(),
        }
    }

    fn snapshot(tick: u64, entities: Vec<EntityState>, shots: Vec<ShotEvent>) -> ServerMessage {
        ServerMessage::Snapshot {
            tick,
            ack_input_seq: 0,
            entities,
            shots,
        }
    }

    #[test]
    fn w3_values_that_do_not_fit_are_refused_not_truncated() {
        let shot = ShotEvent {
            shooter: 1,
            origin: [0.0; 3],
            dir: [0.0, 0.0, 1.0],
            hit: None,
            damage: 0,
            length: 1.0,
        };
        let too_large = |m: ServerMessage| encode_snapshot(&m);
        assert_eq!(
            too_large(snapshot(0, vec![player(1 << 32, "a", 1)], vec![])),
            Err(WireError::TooLarge)
        );
        assert_eq!(
            too_large(snapshot(1 << 32, vec![], vec![])),
            Err(WireError::TooLarge)
        );
        assert_eq!(
            too_large(snapshot(0, vec![], vec![shot; 256])),
            Err(WireError::TooLarge)
        );
        let long = "x".repeat(256);
        assert_eq!(
            too_large(snapshot(0, vec![player(1, &long, 1)], vec![])),
            Err(WireError::TooLarge)
        );
        assert_eq!(
            too_large(snapshot(0, vec![player(1, "a", 70_000)], vec![])),
            Err(WireError::TooLarge)
        );
        let mut input = InputFrame::neutral(1, 0.0, 0.0);
        input.view_tick = 1 << 32;
        assert_eq!(encode_input(&input), Err(WireError::TooLarge));
    }

    #[test]
    fn w3b_values_at_the_limits_round_trip() {
        let shot = ShotEvent {
            shooter: u64::from(u32::MAX),
            origin: [0.0; 3],
            dir: [0.0, 0.0, 1.0],
            hit: Some(u64::from(u32::MAX)),
            damage: u32::from(u16::MAX),
            length: 1.0,
        };
        let mut entities: Vec<_> = (0..255).map(|i| player(i, "a", 1)).collect();
        entities[0] = player(u64::from(u32::MAX), &"é".repeat(127), u32::from(u16::MAX));
        let msg = snapshot(u64::from(u32::MAX), entities, vec![shot; 255]);
        assert_eq!(
            decode_snapshot(&encode_snapshot(&msg).unwrap()).unwrap(),
            msg
        );
        let many = (0..256).map(|i| player(i, "a", 1)).collect();
        assert_eq!(
            encode_snapshot(&snapshot(0, many, vec![])),
            Err(WireError::TooLarge)
        );
    }

    #[test]
    fn w5_non_finite_input_values_pass_through_for_the_duel_to_drop() {
        // JSON could not carry them; the binary path can. The duel steps such
        // a frame as neutral (server/src/game/duel/mod.rs `apply_inputs`).
        let mut frame = InputFrame::neutral(1, 0.0, 0.0);
        frame.move_z = f32::NAN;
        frame.yaw = f32::INFINITY;
        let back = decode_input(&encode_input(&frame).unwrap()).unwrap();
        assert!(back.move_z.is_nan());
        assert_eq!(back.yaw, f32::INFINITY);
    }

    #[test]
    fn w4_a_two_player_snapshot_is_small() {
        let msg = snapshot(
            9,
            vec![player(1, "alice", 100), player(2, "bob", 100)],
            vec![],
        );
        // + 4 pose bytes per entity (plan hitbox-pose D6).
        assert!(encode_snapshot(&msg).unwrap().len() <= 138);
        assert_eq!(
            encode_input(&InputFrame::neutral(1, 0.0, 0.0))
                .unwrap()
                .len(),
            27
        );
    }
}
