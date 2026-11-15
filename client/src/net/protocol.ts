// Mirror of `shared/src/protocol.rs` and constants in `shared/src/lib.rs`
// and `shared/src/chess.rs`. Change both sides together.

export const TICK_RATE_HZ = 30;
export const TICK_DT = 1 / TICK_RATE_HZ;
export const SQUARE_SIZE = 4;

export type NetId = number;
export type Color = "white" | "black";
export type PieceKind = "pawn" | "knight" | "bishop" | "rook" | "queen" | "king";
export type Vec3 = [number, number, number];

export interface InputFrame {
  seq: number;
  move_x: number;
  move_z: number;
  yaw: number;
  pitch: number;
  fire: boolean;
}

export type ClientMessage =
  | { type: "join"; name: string }
  | ({ type: "input" } & InputFrame)
  | { type: "ping"; t: number };

export type EntityKind =
  | { type: "player"; name: string }
  | { type: "piece"; color: Color; piece: PieceKind };

export interface EntityState {
  id: NetId;
  kind: EntityKind;
  pos: Vec3;
  yaw: number;
}

export type MatchEndReason = "opponent_left";

export type ServerMessage =
  | { type: "welcome"; session_id: string; entity_id: NetId; tick_rate: number }
  | { type: "snapshot"; tick: number; ack_input_seq: number; entities: EntityState[] }
  | {
      type: "match_started";
      match_id: string;
      side: Color;
      opponent_name: string;
      entity_id: NetId;
      spawn_pos: Vec3;
      spawn_yaw: number;
    }
  | { type: "match_ended"; reason: MatchEndReason }
  | { type: "pong"; t: number }
  | { type: "error"; message: string };
