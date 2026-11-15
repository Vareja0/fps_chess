//! Wire protocol between browser and server. JSON over WebSocket for now,
//! every message tagged by a `type` field.

use serde::{Deserialize, Serialize};

use crate::chess::{Board, ChessMove, Color, GameResult, Piece};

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
    /// Chess phase: the side to move proposes a move.
    ProposeMove {
        #[serde(rename = "move")]
        mv: ChessMove,
    },
    OfferDraw,
    AcceptDraw,
    DeclineDraw,
    Resign,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EntityKind {
    Player { name: String },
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
    /// Paired with an opponent: which side you play.
    MatchStarted {
        match_id: String,
        side: Color,
        opponent_name: String,
    },
    /// The match changed: phase, board, turn, clocks, your legal moves.
    MatchState {
        phase: PhaseView,
        board: Board,
        side_to_move: Color,
        clocks: Clocks,
        /// Yours; empty when it is not your turn or not the chess phase.
        legal_moves: Vec<ChessMove>,
        draw_offer: Option<Color>,
        /// The side to move, if it is in check.
        check: Option<Color>,
        /// The last move applied to the board.
        last_move: Option<ChessMove>,
    },
    /// Your proposed move was not applied.
    MoveRejected {
        reason: RejectReason,
    },
    /// Your match is over; send `Join` to queue again.
    MatchEnded {
        result: GameResult,
    },
    Pong {
        t: f64,
    },
    Error {
        message: String,
    },
}

/// The match phase as one recipient sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PhaseView {
    Chess,
    /// A capture is being fought out; your own first-person details.
    Duel {
        attacker: Piece,
        defender: Piece,
        entity_id: NetId,
        spawn_pos: [f32; 3],
        spawn_yaw: f32,
    },
}

/// Remaining chess clock time, in whole milliseconds (floored).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clocks {
    pub white_ms: u64,
    pub black_ms: u64,
    /// Whose clock is running; none during a duel or after the game.
    pub running: Option<Color>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectReason {
    Illegal,
    NotYourTurn,
    WrongPhase,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chess::{PieceKind, ResultReason, Square};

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

    fn json(s: &str) -> serde_json::Value {
        serde_json::from_str(s).unwrap()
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
    fn chess_commands_parse() {
        let propose: ClientMessage = serde_json::from_str(
            r#"{"type":"propose_move","move":{"from":{"file":4,"rank":1},"to":{"file":4,"rank":3},"promotion":null}}"#,
        )
        .unwrap();
        let e2e4 = ChessMove {
            from: Square::new(4, 1).unwrap(),
            to: Square::new(4, 3).unwrap(),
            promotion: None,
        };
        assert_eq!(propose, ClientMessage::ProposeMove { mv: e2e4 });
        for (text, msg) in [
            (r#"{"type":"offer_draw"}"#, ClientMessage::OfferDraw),
            (r#"{"type":"accept_draw"}"#, ClientMessage::AcceptDraw),
            (r#"{"type":"decline_draw"}"#, ClientMessage::DeclineDraw),
            (r#"{"type":"resign"}"#, ClientMessage::Resign),
        ] {
            assert_eq!(serde_json::from_str::<ClientMessage>(text).unwrap(), msg);
        }
    }

    #[test]
    fn match_state_json_shape() {
        let msg = ServerMessage::MatchState {
            phase: PhaseView::Chess,
            board: Board::standard(),
            side_to_move: Color::White,
            clocks: Clocks {
                white_ms: 600_000,
                black_ms: 600_000,
                running: Some(Color::White),
            },
            legal_moves: vec![],
            draw_offer: None,
            check: None,
            last_move: None,
        };
        let v = serde_json::to_value(&msg).unwrap();
        assert_eq!(v["check"], serde_json::Value::Null);
        assert_eq!(v["last_move"], serde_json::Value::Null);
        assert_eq!(v["type"], "match_state");
        assert_eq!(v["phase"], json(r#"{"type":"chess"}"#));
        assert_eq!(
            v["clocks"],
            json(r#"{"white_ms":600000,"black_ms":600000,"running":"white"}"#)
        );
        assert_eq!(v["draw_offer"], serde_json::Value::Null);
        assert_eq!(v["side_to_move"], "white");
        assert_eq!(v["legal_moves"], json("[]"));
        assert_eq!(v["board"].as_array().unwrap().len(), 8);
        assert_eq!(v["board"][0][4], json(r#"{"color":"white","kind":"king"}"#));
        assert_eq!(v["board"][3][3], serde_json::Value::Null);
    }

    #[test]
    fn duel_phase_json_shape() {
        let phase = PhaseView::Duel {
            attacker: Piece {
                color: Color::White,
                kind: PieceKind::Pawn,
            },
            defender: Piece {
                color: Color::Black,
                kind: PieceKind::Pawn,
            },
            entity_id: 7,
            spawn_pos: [0.0, 0.0, -20.0],
            spawn_yaw: 0.5,
        };
        assert_eq!(
            serde_json::to_value(&phase).unwrap(),
            json(
                r#"{"type":"duel","attacker":{"color":"white","kind":"pawn"},
                    "defender":{"color":"black","kind":"pawn"},"entity_id":7,
                    "spawn_pos":[0.0,0.0,-20.0],"spawn_yaw":0.5}"#
            )
        );
    }

    #[test]
    fn move_rejected_json_shape() {
        let msg = ServerMessage::MoveRejected {
            reason: RejectReason::NotYourTurn,
        };
        assert_eq!(
            serde_json::to_value(&msg).unwrap(),
            json(r#"{"type":"move_rejected","reason":"not_your_turn"}"#)
        );
    }

    #[test]
    fn match_ended_json_shape() {
        let msg = ServerMessage::MatchEnded {
            result: GameResult {
                winner: Some(Color::White),
                reason: ResultReason::Resignation,
            },
        };
        assert_eq!(
            serde_json::to_value(&msg).unwrap(),
            json(r#"{"type":"match_ended","result":{"winner":"white","reason":"resignation"}}"#)
        );
    }

    #[test]
    fn match_started_json_shape() {
        let msg = ServerMessage::MatchStarted {
            match_id: "m".into(),
            side: Color::Black,
            opponent_name: "alice".into(),
        };
        assert_eq!(
            serde_json::to_value(&msg).unwrap(),
            json(
                r#"{"type":"match_started","match_id":"m","side":"black","opponent_name":"alice"}"#
            )
        );
    }

    #[test]
    fn match_state_check_and_last_move_json_shape() {
        let e2e4 = ChessMove {
            from: Square::new(4, 1).unwrap(),
            to: Square::new(4, 3).unwrap(),
            promotion: None,
        };
        let msg = ServerMessage::MatchState {
            phase: PhaseView::Chess,
            board: Board::standard(),
            side_to_move: Color::Black,
            clocks: Clocks {
                white_ms: 1,
                black_ms: 1,
                running: None,
            },
            legal_moves: vec![],
            draw_offer: None,
            check: Some(Color::White),
            last_move: Some(e2e4),
        };
        let v = serde_json::to_value(&msg).unwrap();
        assert_eq!(v["check"], "white");
        assert_eq!(v["last_move"], serde_json::to_value(e2e4).unwrap());
    }
}
