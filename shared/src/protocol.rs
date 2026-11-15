//! Wire protocol between browser and server. JSON over WebSocket for now,
//! every message tagged by a `type` field.

use serde::{Deserialize, Serialize};

use crate::chess::{Color, PieceKind};

/// Stable id for a networked entity, unique within a match.
pub type NetId = u64;

/// One tick of player input, sent client -> server every tick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InputFrame {
    /// Monotonic per-session sequence number, used for reconciliation.
    pub seq: u32,
    /// Strafe axis, -1 (left) .. 1 (right).
    pub move_x: f32,
    /// Forward axis, -1 (back) .. 1 (forward).
    pub move_z: f32,
    /// Radians around Y.
    pub yaw: f32,
    /// Radians around X.
    pub pitch: f32,
    pub fire: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// First message on a new socket.
    Join {
        name: String,
    },
    Input(InputFrame),
    Ping {
        t: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EntityKind {
    Player { name: String },
    Piece { color: Color, piece: PieceKind },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntityState {
    pub id: NetId,
    pub kind: EntityKind,
    pub pos: [f32; 3],
    pub yaw: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    /// Reply to `Join`: you are queued for a match. Who you are and how
    /// fast the server ticks.
    Welcome {
        session_id: String,
        tick_rate: u32,
    },
    /// Full world state after a tick. `ack_input_seq` is the last input
    /// from *this* recipient the server has applied.
    Snapshot {
        tick: u64,
        ack_input_seq: u32,
        entities: Vec<EntityState>,
    },
    /// Paired with an opponent: which side you play and where you start.
    MatchStarted {
        match_id: String,
        side: Color,
        opponent_name: String,
        entity_id: NetId,
        spawn_pos: [f32; 3],
        spawn_yaw: f32,
    },
    /// Your match is over; send `Join` to queue again.
    MatchEnded {
        reason: MatchEndReason,
    },
    Pong {
        t: f64,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchEndReason {
    OpponentLeft,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_input_json_shape() {
        let json =
            r#"{"type":"input","seq":7,"move_x":0,"move_z":1,"yaw":0,"pitch":0,"fire":false}"#;
        let msg: ClientMessage = serde_json::from_str(json).unwrap();
        assert!(matches!(
            msg,
            ClientMessage::Input(InputFrame { seq: 7, .. })
        ));
    }

    #[test]
    fn piece_entity_json_shape() {
        let e = EntityState {
            id: 1,
            kind: EntityKind::Piece {
                color: Color::White,
                piece: PieceKind::Knight,
            },
            pos: [0.0; 3],
            yaw: 0.0,
        };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["kind"]["type"], "piece");
        assert_eq!(v["kind"]["color"], "white");
        assert_eq!(v["kind"]["piece"], "knight");
    }

    fn json(s: &str) -> serde_json::Value {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn match_started_json_shape() {
        let msg = ServerMessage::MatchStarted {
            match_id: "m".into(),
            side: Color::White,
            opponent_name: "bob".into(),
            entity_id: 3,
            spawn_pos: [0.0, 0.0, -20.0],
            spawn_yaw: 0.0,
        };
        assert_eq!(
            serde_json::to_value(&msg).unwrap(),
            json(
                r#"{"type":"match_started","match_id":"m","side":"white","opponent_name":"bob",
                    "entity_id":3,"spawn_pos":[0.0,0.0,-20.0],"spawn_yaw":0.0}"#
            )
        );
    }

    #[test]
    fn welcome_json_shape() {
        let msg = ServerMessage::Welcome {
            session_id: "s".into(),
            tick_rate: 30,
        };
        assert_eq!(
            serde_json::to_value(&msg).unwrap(),
            json(r#"{"type":"welcome","session_id":"s","tick_rate":30}"#)
        );
    }

    #[test]
    fn match_ended_json_shape() {
        let msg = ServerMessage::MatchEnded {
            reason: MatchEndReason::OpponentLeft,
        };
        assert_eq!(
            serde_json::to_value(&msg).unwrap(),
            json(r#"{"type":"match_ended","reason":"opponent_left"}"#)
        );
    }
}
