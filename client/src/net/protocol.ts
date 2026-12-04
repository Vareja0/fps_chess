// Mirror of `shared/src/protocol.rs` and constants in `shared/src/lib.rs`
// and `shared/src/chess.rs`. Change both sides together.

export const TICK_RATE_HZ = 60;
export const TICK_DT = 1 / TICK_RATE_HZ;
/** `ms` as ticks at `hz`, rounded to the nearest (mirror of `shared::ticks_at`). */
export const ticksAt = (ms: number, hz: number): number => Math.floor((ms * hz + 500) / 1000);
/** `ms` as ticks at `TICK_RATE_HZ` (mirror of `shared::ticks`, plan tick-60 D1). */
export const ticks = (ms: number): number => ticksAt(ms, TICK_RATE_HZ);
export const SQUARE_SIZE = 4;
export const DUEL_HEALTH = 100;

export type NetId = number;
export type Color = "white" | "black";
export type PieceKind = "pawn" | "knight" | "bishop" | "rook" | "queen" | "king";
export type Vec3 = [number, number, number];

/** An axis-aligned box (arena walls and cover). */
export interface Aabb {
  min: Vec3;
  max: Vec3;
}

/** A duel's map: walls and cover; the floor is the plane y = 0. */
/** Mirror of `shared::arena::Rise`: which way a ramp goes up. */
export type Rise = "pos_x" | "neg_x" | "pos_z" | "neg_z";

/** Mirror of `shared::arena::Ramp` (plan ramps D1). */
export interface Ramp {
  min: Vec3;
  max: Vec3;
  rise: Rise;
}

export interface Arena {
  name: string;
  /** The two spawns' feet, [White's, Black's] (plan map-pool D5); the duel's own spawn comes as `spawn_pos`. */
  spawns: [Vec3, Vec3];
  boxes: Aabb[];
  ramps: Ramp[];
}

export interface InputFrame {
  seq: number;
  move_x: number;
  move_z: number;
  yaw: number;
  pitch: number;
  fire: boolean;
  reload: boolean;
  jump: boolean;
  /** The trait key (Shift) is held in this frame (plan traits D1). */
  ability: boolean;
  /** The server tick the interpolated view showed when sampled; 0 = none (mirror of InputFrame). */
  view_tick: number;
}

export interface Square {
  file: number;
  rank: number;
}

export interface Piece {
  color: Color;
  kind: PieceKind;
}

export interface ChessMove {
  from: Square;
  to: Square;
  promotion: PieceKind | null;
}

/** How a capture's duel went, from the attacker's side (a **Duel mark**, plan move-list D4). */
export type DuelMark = "won" | "lost";

/** One entry of the **Move list**: SAN with English piece letters, and its duel mark. */
export interface ListedMove {
  san: string;
  duel: DuelMark | null;
}

/** 8 ranks (1..8) of 8 files (a..h). */
export type Board = (Piece | null)[][];

export type ResultReason =
  | "checkmate"
  | "king_capture"
  | "king_lost_duel"
  | "stalemate"
  | "threefold_repetition"
  | "fifty_move_rule"
  | "bare_kings"
  | "opponent_left"
  | "resignation"
  | "timeout"
  | "draw_agreement";

export interface GameResult {
  winner: Color | null;
  reason: ResultReason;
}

export interface AccountSummary {
  username: string;
  matches_played: number;
  matches_won: number;
  rating: number;
  /** A **Provisional rating**, shown with "?" (plan glicko-ratings D6); absent from older servers: false. */
  provisional: boolean;
}

/** What the **Target dummy** does (plan practice-range D2). */
export type PracticeMode = "static" | "strafe";

/** Why a `join_invite` was refused (plan private-match D6). */
export type InviteRejectReason = "unavailable" | "own_invite";

/** A **Bot**'s **Difficulty** (plan bot D3). */
export type Difficulty = "easy" | "normal" | "hard";

export type ClientMessage =
  | { type: "join"; name: string; token?: string; time_control?: string }
  | ({ type: "input" } & InputFrame)
  | { type: "ping"; t: number }
  | { type: "propose_move"; move: ChessMove }
  | { type: "offer_draw" }
  | { type: "accept_draw" }
  | { type: "decline_draw" }
  | { type: "resign" }
  | { type: "offer_rematch" }
  | { type: "accept_rematch" }
  | { type: "decline_rematch" }
  | { type: "leave_rematch" }
  /** Host a **Private match** (plan private-match D9): a first message, like `join`. */
  | { type: "create_invite"; name: string; token?: string; time_control?: string }
  /** Play the host of an **Invite code** (case-insensitive): a first message, like `join`. */
  | { type: "join_invite"; name: string; token?: string; code: string }
  /** A **Practice range** session (plan practice-range D11): a first message, like `join`; `arena` null = random. */
  | { type: "start_practice"; name: string; token?: string; piece: PieceKind; arena: string | null }
  /** A match against a **Bot** (plan bot D9): a first message, like `join`. */
  | { type: "play_bot"; name: string; token?: string; time_control?: string; difficulty: Difficulty }
  | { type: "set_practice_mode"; mode: PracticeMode }
  | { type: "leave_practice" }
  | { type: "leave_queue" }
  | { type: "rejoin"; token: string };

export type EntityKind = { type: "player"; name: string; health: number; ammo: number; reloading: boolean };

export type WeaponKind = "pistol" | "shotgun" | "smg" | "assault_rifle" | "heavy";

export interface WeaponView {
  kind: WeaponKind;
  interval_ticks: number;
  magazine: number;
  reload_ticks: number;
}

export interface ShotEvent {
  shooter: NetId;
  origin: Vec3;
  dir: Vec3;
  hit: NetId | null;
  damage: number;
  /** How far the shot went (tracers end there). */
  length: number;
}

/** Mirror of `shared::pose::Pose`: hop 0..255, leans and squash -127..127 (fractional once interpolated). */
export interface PoseWire {
  hop: number;
  forward: number;
  right: number;
  squash: number;
}

export interface EntityState {
  id: NetId;
  kind: EntityKind;
  /** Feet position; with vel and on_ground the full motion state (ADR-0007). */
  pos: Vec3;
  vel: Vec3;
  on_ground: boolean;
  /** The trait's state, part of the motion state (plan traits D2). Real on our own entity only: the enemy's, and its
   * `ammo`/`reloading`, arrive as defaults (plan hide-enemy-state D1). */
  ability: AbilityWire;
  yaw: number;
  /** Its **Body pose**, quantized (mirror of `shared::pose::Pose`; plan hitbox-pose D6): drawn, and the hitbox takes it. */
  pose: PoseWire;
}

/** Mirror of `shared::movement::AbilityState` on the wire. */
export interface AbilityWire {
  cooldown: number;
  active: number;
  dir: [number, number];
  air_jump_used: boolean;
  held: boolean;
}

export type PhaseView =
  | { type: "chess" }
  | {
      type: "duel";
      attacker: Piece;
      defender: Piece;
      arena: Arena;
      entity_id: NetId;
      spawn_pos: Vec3;
      spawn_yaw: number;
      time_left_ms: number;
      /** Duel countdown left (ms) when sent; 0 once fought; while paused, the one the resume runs. */
      countdown_ms: number;
      waiting_for: Color | null;
      grace_ms: number | null;
      weapon: WeaponView;
      enemy_weapon: WeaponView;
      /** The square of the piece being captured (plan duel-board-animations D7); absent in a practice. */
      capture_square?: Square;
    };

export type DuelRole = "attacker" | "defender";
export type DuelEndReason = "eliminated" | "timeout" | "abandoned";

export interface Clocks {
  white_ms: number;
  black_ms: number;
  running: Color | null;
}

export type RejectReason = "illegal" | "not_your_turn" | "wrong_phase";

export type ServerMessage =
  | { type: "welcome"; session_id: string; tick_rate: number; account: AccountSummary | null }
  | { type: "snapshot"; tick: number; ack_input_seq: number; entities: EntityState[]; shots: ShotEvent[] }
  | { type: "match_started"; match_id: string; side: Color; opponent_name: string; rejoin_token: string; time_control: string; opponent_bot?: Difficulty }
  | {
      type: "match_state";
      phase: PhaseView;
      board: Board;
      side_to_move: Color;
      clocks: Clocks;
      legal_moves: ChessMove[];
      draw_offer: Color | null;
      check: Color | null;
      last_move: ChessMove | null;
      /** The opponent's Away budget left (ms) while they are away, else null (plan reconnect D8). */
      opponent_away_ms: number | null;
      /** The **Move list** so far (plan move-list D1); empty in practice. */
      moves: ListedMove[];
    }
  | { type: "move_rejected"; reason: RejectReason }
  | {
      type: "duel_ended";
      winner: DuelRole;
      reason: DuelEndReason;
      attacker_health: number;
      defender_health: number;
    }
  | { type: "rejoin_rejected" }
  | { type: "auth_failed" }
  | { type: "match_ended"; result: GameResult }
  | { type: "rematch_available" }
  | { type: "rematch_offered"; by: Color }
  | { type: "rematch_closed" }
  /** Your **Invite** is open under `code` (after `welcome`). */
  | { type: "invite_created"; code: string }
  /** A `join_invite` was refused, instead of `welcome`. */
  | { type: "invite_rejected"; reason: InviteRejectReason }
  /** Your **Invite** ran out unused; you are no longer waiting. */
  | { type: "invite_expired" }
  /** The practice runs; a duel-phase `match_state` and snapshots follow (plan practice-range D11). */
  | { type: "practice_started"; piece: PieceKind; arena: string }
  | { type: "practice_stats"; shots: number; hits: number; last_ttk_ms: number | null; best_ttk_ms: number | null }
  | { type: "practice_ended" }
  /** A **Server restart** began: finish within `ends_in_ms`; nothing new starts (plan server-restart D10). */
  | { type: "server_restarting"; ends_in_ms: number }
  /** Your match ended with **No result**: the server restarted. */
  | { type: "match_aborted" }
  | { type: "pong"; t: number }
  | { type: "error"; message: string };
