//! Wire protocol between browser and server. JSON over WebSocket for now,
//! every message tagged by a `type` field.

use serde::{Deserialize, Serialize};

use crate::{
    arena::Arena,
    chess::{Board, ChessMove, Color, GameResult, ListedMove, Piece, PieceKind, Square},
    time_control::TimeControl,
    weapons::{stats, WeaponKind},
};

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
    /// Asks for a reload; sent on one frame per key press.
    #[serde(default)]
    pub reload: bool,
    /// Asks for a jump; sent on one frame per key press.
    #[serde(default)]
    pub jump: bool,
    /// The trait key (Shift) is held in this frame (plan traits D1); press
    /// traits start on its press edge, the rook's sprint while it is held.
    #[serde(default)]
    pub ability: bool,
    /// The server tick the client's interpolated view showed when this frame
    /// was sampled; the server rewinds hit detection to it, capped (plan
    /// lag-compensation D3). 0 = no information (present).
    #[serde(default)]
    pub view_tick: u64,
}

impl InputFrame {
    /// A frame that moves nothing and asks for nothing, looking along `yaw`
    /// (movement-feel D6, D11; mirror: `neutralFrame` in `client/src/game/movement.ts`).
    pub fn neutral(seq: u32, yaw: f32, pitch: f32) -> Self {
        Self {
            seq,
            move_x: 0.0,
            move_z: 0.0,
            yaw,
            pitch,
            fire: false,
            reload: false,
            jump: false,
            ability: false,
            view_tick: 0,
        }
    }
}

/// An account's persistent headline stats, shown to its owner in the menu
/// (D10: as fresh as the last login, because the session caches it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountSummary {
    pub username: String,
    pub matches_played: u32,
    pub matches_won: u32,
    pub rating: i32,
    /// A **Provisional rating** (its deviation still high): shown with "?"
    /// (plan glicko-ratings D6). Absent from older servers: settled.
    #[serde(default)]
    pub provisional: bool,
}

/// A **Bot**'s **Difficulty**: its chess strength and duel skill together
/// (plan bot D3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// First message on a new socket. `token` is a session token (D8): when
    /// present and valid, the player joins as that account and `name` is
    /// ignored; when absent they join as a guest under `name`.
    Join {
        name: String,
        #[serde(default)]
        token: Option<String>,
        /// The queue to wait in (plan time-controls D8); missing = 10+0.
        #[serde(default)]
        time_control: TimeControl,
    },
    /// First message on a new socket, instead of `Join`: host a **Private
    /// match** and wait for a friend (plan private-match D9). Fields as `Join`.
    CreateInvite {
        name: String,
        #[serde(default)]
        token: Option<String>,
        #[serde(default)]
        time_control: TimeControl,
    },
    /// First message on a new socket, instead of `Join`: play the host of
    /// **Invite code** `code` (case-insensitive).
    JoinInvite {
        name: String,
        #[serde(default)]
        token: Option<String>,
        code: String,
    },
    /// First message on a new socket, instead of `Join`: a **Practice range**
    /// session as `piece` in arena `arena` (a pool name; `None` = random),
    /// plan practice-range D11. `name` and `token` as `Join`.
    StartPractice {
        name: String,
        #[serde(default)]
        token: Option<String>,
        piece: PieceKind,
        #[serde(default)]
        arena: Option<String>,
    },
    /// First message on a new socket, instead of `Join`: a match against a
    /// **Bot** of this **Difficulty** (plan bot D9). Fields as `Join`.
    PlayBot {
        name: String,
        #[serde(default)]
        token: Option<String>,
        #[serde(default)]
        time_control: TimeControl,
        difficulty: Difficulty,
    },
    /// The **Target dummy** stands still or strafes (practice-range D2).
    SetPracticeMode {
        mode: PracticeMode,
    },
    /// End the practice session (practice-range D5).
    LeavePractice,
    /// Leave the queue before being paired (menu Cancel, plan interface D1);
    /// also cancels a hosted invite (plan private-match D4).
    LeaveQueue,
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
    OfferRematch,
    AcceptRematch,
    DeclineRematch,
    LeaveRematch,
    /// First message on a new socket: take back your seat in a duel
    /// (ADR-0006), instead of `Join`.
    Rejoin {
        token: String,
    },
}

/// What the **Target dummy** does (plan practice-range D2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PracticeMode {
    #[default]
    Static,
    Strafe,
}

/// Why a `join_invite` was refused (plan private-match D6): `Unavailable`
/// covers an unknown, expired, used or cancelled code alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InviteRejectReason {
    Unavailable,
    OwnInvite,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EntityKind {
    Player {
        name: String,
        health: u32,
        /// `ammo` and `reloading`: real on the recipient's own entity only,
        /// 0 / false on the enemy's (plan hide-enemy-state D1).
        ammo: u32,
        reloading: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntityState {
    pub id: NetId,
    pub kind: EntityKind,
    /// Feet position.
    pub pos: [f32; 3],
    /// With `pos` and `on_ground`: the full motion state, so the owning
    /// client reconciles exactly (ADR-0007).
    pub vel: [f32; 3],
    pub on_ground: bool,
    /// The trait's state, part of the motion state (plan traits D2). Only
    /// the recipient's own entity carries it; the enemy's is a default
    /// (plan hide-enemy-state D1), as are its `ammo` and `reloading`.
    pub ability: crate::movement::AbilityState,
    pub yaw: f32,
    /// Its **Body pose** (plan hitbox-pose D6): the client draws it, the
    /// hitbox takes it. Absent in older JSON: at rest.
    #[serde(default)]
    pub pose: crate::pose::Pose,
}

// Messages are built, serialised once and dropped; boxing the big
// `MatchState` would only add allocations.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    /// Reply to `join`, `create_invite` or a successful `join_invite`: you are
    /// waiting for a match. Who you are and how
    /// fast the server ticks. `account` is `Some` when the join carried a
    /// valid session token — the cached summary, stale until the next login
    /// (D10); `None` for guests.
    Welcome {
        session_id: String,
        tick_rate: u32,
        #[serde(default)]
        account: Option<AccountSummary>,
    },
    /// Full world state after a tick. `ack_input_seq` is the last input
    /// from *this* recipient the server has applied.
    Snapshot {
        tick: u64,
        ack_input_seq: u32,
        entities: Vec<EntityState>,
        /// Every shot fired this tick.
        shots: Vec<ShotEvent>,
    },
    /// Paired with an opponent: which side you play.
    MatchStarted {
        match_id: String,
        side: Color,
        opponent_name: String,
        /// Yours only: send it in `Rejoin` to take your seat back (ADR-0006).
        rejoin_token: String,
        /// The match's **Time control** (plan time-controls D9).
        time_control: TimeControl,
        /// The opponent is a **Bot** of this **Difficulty** (plan bot D9);
        /// absent for a human.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opponent_bot: Option<Difficulty>,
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
        /// The opponent's **Away budget** left in ms while they are away, else
        /// null (plan reconnect D8, D10).
        #[serde(default)]
        opponent_away_ms: Option<u64>,
        /// The **Move list** so far (plan move-list D1); empty outside a
        /// match's chess game (practice).
        #[serde(default)]
        moves: Vec<ListedMove>,
    },
    /// Your proposed move was not applied.
    MoveRejected {
        reason: RejectReason,
    },
    /// A duel is over; the next `MatchState` shows its effect on the board.
    DuelEnded {
        winner: DuelRole,
        reason: DuelEndReason,
        attacker_health: u32,
        defender_health: u32,
    },
    /// Your `Rejoin` was refused; send `Join` to queue again.
    RejoinRejected,
    /// Your `Join` carried a session token the server does not recognise
    /// (expired, logged out, or no Redis to check); it was not queued. Clear
    /// the token and join again as a guest (D2).
    AuthFailed,
    /// Your match is over; send `Join` to queue again.
    MatchEnded {
        result: GameResult,
    },
    RematchAvailable,
    RematchOffered {
        by: Color,
    },
    RematchClosed,
    /// Your **Invite** is open under `code` (after `Welcome`, plan private-match D9).
    InviteCreated {
        code: String,
    },
    /// A `join_invite` was refused, instead of `Welcome`.
    InviteRejected {
        reason: InviteRejectReason,
    },
    /// Your **Invite** ran out (10 min) unused; you are no longer waiting.
    InviteExpired,
    /// The practice session runs (plan practice-range D11); a duel-phase
    /// `MatchState` and snapshots follow.
    PracticeStarted {
        piece: PieceKind,
        arena: String,
    },
    /// The session's shots, hits and times to kill (ms) so far.
    PracticeStats {
        shots: u32,
        hits: u32,
        last_ttk_ms: Option<u64>,
        best_ttk_ms: Option<u64>,
    },
    /// The practice session is over (`LeavePractice`, or its task stopped).
    PracticeEnded,
    /// A **Server restart** began: running matches may finish within
    /// `ends_in_ms`; nothing new starts (plan server-restart D6, D10).
    ServerRestarting {
        ends_in_ms: u64,
    },
    /// Your match ended with **No result**: the server restarted (D9).
    MatchAborted,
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
        /// The map the duel is fought in: its walls and cover.
        arena: Arena,
        entity_id: NetId,
        spawn_pos: [f32; 3],
        spawn_yaw: f32,
        /// Time limit left, whole ms (floored), when this was sent; the full
        /// limit while the countdown runs (it starts after it).
        time_left_ms: u64,
        /// **Duel countdown** left, whole ms (floored), when this was sent; 0
        /// once fought. While paused, the countdown the resume will run
        /// (plan duel-countdown D6).
        countdown_ms: u64,
        /// The side the paused duel waits for; none while it runs.
        waiting_for: Option<Color>,
        /// That side's grace left, whole ms (floored), when this was sent.
        grace_ms: Option<u64>,
        /// Your weapon and your opponent's.
        weapon: WeaponView,
        enemy_weapon: WeaponView,
        /// The square of the piece being captured (plan duel-board-animations D7: the **Duel intro** tips it
        /// over); none in a **Practice range**.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        capture_square: Option<Square>,
    },
}

/// What a client needs to know about a weapon (the stats table stays on
/// the server).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeaponView {
    pub kind: WeaponKind,
    pub interval_ticks: u32,
    pub magazine: u32,
    pub reload_ticks: u32,
}

impl WeaponView {
    pub fn of(kind: WeaponKind) -> Self {
        let w = stats(kind);
        Self {
            kind,
            interval_ticks: w.interval_ticks,
            magazine: w.magazine,
            reload_ticks: w.reload_ticks,
        }
    }
}

/// One shot (bullet or pellet) fired in a tick, decided by the server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShotEvent {
    pub shooter: NetId,
    /// The shooter's eye.
    pub origin: [f32; 3],
    /// Unit direction.
    pub dir: [f32; 3],
    /// The entity it hit, if any.
    pub hit: Option<NetId>,
    /// Damage dealt; 0 on a miss.
    pub damage: u32,
    /// How far it went: to the target, the cover or floor it met, or the
    /// maximum range (tracers end there).
    pub length: f32,
}

/// A duelist's role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DuelRole {
    Attacker,
    Defender,
}

impl DuelRole {
    /// The other duelist's role.
    pub fn opposite(self) -> Self {
        match self {
            DuelRole::Attacker => DuelRole::Defender,
            DuelRole::Defender => DuelRole::Attacker,
        }
    }

    /// 0 for the attacker, 1 for the defender (array index).
    pub fn index(self) -> usize {
        match self {
            DuelRole::Attacker => 0,
            DuelRole::Defender => 1,
        }
    }
}

/// Why a duel ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DuelEndReason {
    /// A duelist reached 0 health.
    Eliminated,
    /// The time limit ran out.
    Timeout,
    /// A duelist's grace period ran out.
    Abandoned,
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
    use crate::arena::{Aabb, Arena};
    use crate::chess::ResultReason;
    use crate::weapons::WeaponKind;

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
    fn reload_defaults_to_false() {
        let without: ClientMessage = serde_json::from_str(
            r#"{"type":"input","seq":1,"move_x":0,"move_z":0,"yaw":0,"pitch":0,"fire":false}"#,
        )
        .unwrap();
        assert!(matches!(
            without,
            ClientMessage::Input(InputFrame { reload: false, .. })
        ));
        let with: ClientMessage = serde_json::from_str(
            r#"{"type":"input","seq":1,"move_x":0,"move_z":0,"yaw":0,"pitch":0,"fire":false,"reload":true}"#,
        )
        .unwrap();
        assert!(matches!(
            with,
            ClientMessage::Input(InputFrame { reload: true, .. })
        ));
    }

    #[test]
    fn ability_defaults_to_false() {
        let without: ClientMessage = serde_json::from_str(
            r#"{"type":"input","seq":1,"move_x":0,"move_z":0,"yaw":0,"pitch":0,"fire":false}"#,
        )
        .unwrap();
        assert!(matches!(
            without,
            ClientMessage::Input(InputFrame { ability: false, .. })
        ));
        let with: ClientMessage = serde_json::from_str(
            r#"{"type":"input","seq":1,"move_x":0,"move_z":0,"yaw":0,"pitch":0,"fire":false,"ability":true}"#,
        )
        .unwrap();
        assert!(matches!(
            with,
            ClientMessage::Input(InputFrame { ability: true, .. })
        ));
    }

    #[test]
    fn jump_defaults_to_false() {
        let without: ClientMessage = serde_json::from_str(
            r#"{"type":"input","seq":1,"move_x":0,"move_z":0,"yaw":0,"pitch":0,"fire":false}"#,
        )
        .unwrap();
        assert!(matches!(
            without,
            ClientMessage::Input(InputFrame { jump: false, .. })
        ));
        let with: ClientMessage = serde_json::from_str(
            r#"{"type":"input","seq":1,"move_x":0,"move_z":0,"yaw":0,"pitch":0,"fire":false,"jump":true}"#,
        )
        .unwrap();
        assert!(matches!(
            with,
            ClientMessage::Input(InputFrame { jump: true, .. })
        ));
    }

    #[test]
    fn view_tick_defaults_to_zero_and_parses() {
        let without: ClientMessage = serde_json::from_str(
            r#"{"type":"input","seq":1,"move_x":0,"move_z":0,"yaw":0,"pitch":0,"fire":false}"#,
        )
        .unwrap();
        assert!(matches!(
            without,
            ClientMessage::Input(InputFrame { view_tick: 0, .. })
        ));
        let with: ClientMessage = serde_json::from_str(
            r#"{"type":"input","seq":1,"move_x":0,"move_z":0,"yaw":0,"pitch":0,"fire":false,"view_tick":41}"#,
        )
        .unwrap();
        assert!(matches!(
            with,
            ClientMessage::Input(InputFrame { view_tick: 41, .. })
        ));
    }

    #[test]
    fn neutral_frames_carry_no_view_tick() {
        assert_eq!(InputFrame::neutral(3, 0.5, 0.1).view_tick, 0);
    }

    #[test]
    fn snapshot_carries_shots_and_ammo() {
        let msg = ServerMessage::Snapshot {
            tick: 3,
            ack_input_seq: 1,
            entities: vec![EntityState {
                id: 1,
                kind: EntityKind::Player {
                    name: "w".into(),
                    health: 92,
                    ammo: 7,
                    reloading: false,
                },
                pos: [0.0; 3],
                vel: [0.0; 3],
                on_ground: true,
                ability: Default::default(),
                yaw: 0.0,
                pose: crate::pose::Pose::default(),
            }],
            shots: vec![ShotEvent {
                shooter: 1,
                origin: [0.0, 1.5, 0.0],
                dir: [0.0, 0.0, 1.0],
                hit: Some(2),
                damage: 8,
                length: 39.5,
            }],
        };
        let v = serde_json::to_value(&msg).unwrap();
        assert_eq!(
            v["entities"][0]["kind"],
            json(r#"{"type":"player","name":"w","health":92,"ammo":7,"reloading":false}"#)
        );
        assert_eq!(
            v["shots"],
            json(
                r#"[{"shooter":1,"origin":[0.0,1.5,0.0],"dir":[0.0,0.0,1.0],"hit":2,"damage":8,"length":39.5}]"#
            )
        );
    }

    /// Clients send inputs only, never hits or damage (G5): adding a client
    /// message fails to compile here until it is reviewed.
    #[test]
    fn clients_cannot_report_hits() {
        fn variant(m: &ClientMessage) -> &'static str {
            match m {
                ClientMessage::Join { .. } => "join",
                ClientMessage::LeaveQueue => "leave_queue",
                ClientMessage::CreateInvite { .. } => "create_invite",
                ClientMessage::JoinInvite { .. } => "join_invite",
                ClientMessage::StartPractice { .. } => "start_practice",
                ClientMessage::PlayBot { .. } => "play_bot",
                ClientMessage::SetPracticeMode { .. } => "set_practice_mode",
                ClientMessage::LeavePractice => "leave_practice",
                ClientMessage::Input(InputFrame {
                    seq: _,
                    move_x: _,
                    move_z: _,
                    yaw: _,
                    pitch: _,
                    fire: _,
                    reload: _,
                    jump: _,
                    ability: _,
                    view_tick: _,
                }) => "input",
                ClientMessage::Ping { .. } => "ping",
                ClientMessage::ProposeMove { .. } => "propose_move",
                ClientMessage::OfferDraw => "offer_draw",
                ClientMessage::AcceptDraw => "accept_draw",
                ClientMessage::DeclineDraw => "decline_draw",
                ClientMessage::Resign => "resign",
                ClientMessage::OfferRematch => "offer_rematch",
                ClientMessage::AcceptRematch => "accept_rematch",
                ClientMessage::DeclineRematch => "decline_rematch",
                ClientMessage::LeaveRematch => "leave_rematch",
                ClientMessage::Rejoin { .. } => "rejoin",
            }
        }
        assert_eq!(variant(&ClientMessage::Resign), "resign");
    }

    #[test]
    fn welcome_json_shape() {
        let msg = ServerMessage::Welcome {
            session_id: "s".into(),
            tick_rate: 30,
            account: None,
        };
        assert_eq!(
            serde_json::to_value(&msg).unwrap(),
            json(r#"{"type":"welcome","session_id":"s","tick_rate":30,"account":null}"#)
        );
    }

    /// Accounts on the wire (D11): `join` may carry a session token, and the
    /// server answers with who you are or an explicit auth failure.
    #[test]
    fn accounts_wire_shapes() {
        let guest: ClientMessage = serde_json::from_str(r#"{"type":"join","name":"x"}"#).unwrap();
        assert_eq!(
            guest,
            ClientMessage::Join {
                name: "x".into(),
                token: None,
                time_control: TimeControl::DEFAULT,
            }
        );
        let authed: ClientMessage =
            serde_json::from_str(r#"{"type":"join","name":"","token":"abc"}"#).unwrap();
        assert_eq!(
            authed,
            ClientMessage::Join {
                name: "".into(),
                token: Some("abc".into()),
                time_control: TimeControl::DEFAULT,
            }
        );
        let welcome = ServerMessage::Welcome {
            session_id: "s".into(),
            tick_rate: 30,
            account: Some(AccountSummary {
                username: "neo".into(),
                matches_played: 3,
                matches_won: 2,
                rating: 1216,
                provisional: true,
            }),
        };
        let text = serde_json::to_string(&welcome).unwrap();
        let back: ServerMessage = serde_json::from_str(&text).unwrap();
        assert_eq!(welcome, back);
        let failed: ServerMessage = serde_json::from_str(r#"{"type":"auth_failed"}"#).unwrap();
        assert_eq!(failed, ServerMessage::AuthFailed);
        // A summary without `provisional` (an older server) reads as settled (plan glicko-ratings A1).
        let old: AccountSummary = serde_json::from_str(
            r#"{"username":"neo","matches_played":3,"matches_won":2,"rating":1216}"#,
        )
        .unwrap();
        assert!(!old.provisional);
        // A welcome without the field (an older server) still parses as a guest's.
        let old: ServerMessage =
            serde_json::from_str(r#"{"type":"welcome","session_id":"s","tick_rate":30}"#).unwrap();
        assert!(matches!(old, ServerMessage::Welcome { account: None, .. }));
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
    fn rematch_messages_have_exact_json_shapes() {
        for (text, msg) in [
            (r#"{"type":"offer_rematch"}"#, ClientMessage::OfferRematch),
            (r#"{"type":"accept_rematch"}"#, ClientMessage::AcceptRematch),
            (
                r#"{"type":"decline_rematch"}"#,
                ClientMessage::DeclineRematch,
            ),
            (r#"{"type":"leave_rematch"}"#, ClientMessage::LeaveRematch),
        ] {
            assert_eq!(serde_json::from_str::<ClientMessage>(text).unwrap(), msg);
        }
        for (msg, expected) in [
            (
                ServerMessage::RematchAvailable,
                json(r#"{"type":"rematch_available"}"#),
            ),
            (
                ServerMessage::RematchOffered { by: Color::White },
                json(r#"{"type":"rematch_offered","by":"white"}"#),
            ),
            (
                ServerMessage::RematchOffered { by: Color::Black },
                json(r#"{"type":"rematch_offered","by":"black"}"#),
            ),
            (
                ServerMessage::RematchClosed,
                json(r#"{"type":"rematch_closed"}"#),
            ),
        ] {
            assert_eq!(serde_json::to_value(msg).unwrap(), expected);
        }
    }

    /// Private match invites (plan private-match D9, W1).
    #[test]
    fn invite_messages_have_exact_json_shapes() {
        let tc: TimeControl = "3+2".parse().unwrap();
        for (text, msg) in [
            (
                r#"{"type":"create_invite","name":"neo","time_control":"3+2"}"#,
                ClientMessage::CreateInvite {
                    name: "neo".into(),
                    token: None,
                    time_control: tc,
                },
            ),
            (
                r#"{"type":"create_invite","name":"","token":"abc"}"#,
                ClientMessage::CreateInvite {
                    name: "".into(),
                    token: Some("abc".into()),
                    time_control: TimeControl::DEFAULT,
                },
            ),
            (
                r#"{"type":"join_invite","name":"bob","code":"ABCD2345"}"#,
                ClientMessage::JoinInvite {
                    name: "bob".into(),
                    token: None,
                    code: "ABCD2345".into(),
                },
            ),
            (
                r#"{"type":"join_invite","name":"","token":"t","code":"ABCD2345"}"#,
                ClientMessage::JoinInvite {
                    name: "".into(),
                    token: Some("t".into()),
                    code: "ABCD2345".into(),
                },
            ),
        ] {
            assert_eq!(serde_json::from_str::<ClientMessage>(text).unwrap(), msg);
        }
        for (msg, expected) in [
            (
                ServerMessage::InviteCreated {
                    code: "ABCD2345".into(),
                },
                json(r#"{"type":"invite_created","code":"ABCD2345"}"#),
            ),
            (
                ServerMessage::InviteRejected {
                    reason: InviteRejectReason::Unavailable,
                },
                json(r#"{"type":"invite_rejected","reason":"unavailable"}"#),
            ),
            (
                ServerMessage::InviteRejected {
                    reason: InviteRejectReason::OwnInvite,
                },
                json(r#"{"type":"invite_rejected","reason":"own_invite"}"#),
            ),
            (
                ServerMessage::InviteExpired,
                json(r#"{"type":"invite_expired"}"#),
            ),
        ] {
            assert_eq!(serde_json::to_value(msg).unwrap(), expected);
        }
    }

    /// Practice range messages (plan practice-range D11, W1).
    #[test]
    fn practice_messages_have_exact_json_shapes() {
        for (text, msg) in [
            (
                r#"{"type":"start_practice","name":"neo","piece":"rook","arena":"crossroads"}"#,
                ClientMessage::StartPractice {
                    name: "neo".into(),
                    token: None,
                    piece: PieceKind::Rook,
                    arena: Some("crossroads".into()),
                },
            ),
            (
                r#"{"type":"start_practice","name":"","token":"t","piece":"pawn","arena":null}"#,
                ClientMessage::StartPractice {
                    name: "".into(),
                    token: Some("t".into()),
                    piece: PieceKind::Pawn,
                    arena: None,
                },
            ),
            (
                r#"{"type":"set_practice_mode","mode":"strafe"}"#,
                ClientMessage::SetPracticeMode {
                    mode: PracticeMode::Strafe,
                },
            ),
            (
                r#"{"type":"set_practice_mode","mode":"static"}"#,
                ClientMessage::SetPracticeMode {
                    mode: PracticeMode::Static,
                },
            ),
            (r#"{"type":"leave_practice"}"#, ClientMessage::LeavePractice),
        ] {
            assert_eq!(serde_json::from_str::<ClientMessage>(text).unwrap(), msg);
        }
        for (msg, expected) in [
            (
                ServerMessage::PracticeStarted {
                    piece: PieceKind::Rook,
                    arena: "crossroads".into(),
                },
                json(r#"{"type":"practice_started","piece":"rook","arena":"crossroads"}"#),
            ),
            (
                ServerMessage::PracticeStats {
                    shots: 12,
                    hits: 7,
                    last_ttk_ms: Some(1240),
                    best_ttk_ms: None,
                },
                json(
                    r#"{"type":"practice_stats","shots":12,"hits":7,"last_ttk_ms":1240,"best_ttk_ms":null}"#,
                ),
            ),
            (
                ServerMessage::PracticeEnded,
                json(r#"{"type":"practice_ended"}"#),
            ),
            // Plan server-restart D10.
            (
                ServerMessage::ServerRestarting {
                    ends_in_ms: 299_000,
                },
                json(r#"{"type":"server_restarting","ends_in_ms":299000}"#),
            ),
            (
                ServerMessage::MatchAborted,
                json(r#"{"type":"match_aborted"}"#),
            ),
        ] {
            assert_eq!(serde_json::to_value(msg).unwrap(), expected);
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
            opponent_away_ms: None,
            moves: vec![],
        };
        let v = serde_json::to_value(&msg).unwrap();
        assert_eq!(v["opponent_away_ms"], serde_json::Value::Null);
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

    fn duel_phase(waiting_for: Option<Color>, grace_ms: Option<u64>) -> PhaseView {
        PhaseView::Duel {
            attacker: Piece {
                color: Color::White,
                kind: PieceKind::Pawn,
            },
            defender: Piece {
                color: Color::Black,
                kind: PieceKind::Pawn,
            },
            arena: Arena {
                name: "placeholder".into(),
                spawns: [[0.0, 0.0, -20.0], [0.0, 0.0, 20.0]],
                boxes: vec![Aabb {
                    min: [0.0, 0.0, 0.0],
                    max: [1.0, 2.0, 3.0],
                }],
                ramps: vec![],
            },
            entity_id: 7,
            spawn_pos: [0.0, 0.0, -20.0],
            spawn_yaw: 0.5,
            time_left_ms: 60_000,
            countdown_ms: 3_000,
            waiting_for,
            grace_ms,
            weapon: WeaponView::of(WeaponKind::Pistol),
            enemy_weapon: WeaponView::of(WeaponKind::Heavy),
            capture_square: Some(Square { file: 3, rank: 4 }),
        }
    }

    #[test]
    fn duel_phase_json_shape() {
        // Tick counts follow the rate (plan tick-60 D4): 400/1500 ms, 133/3500 ms.
        let t = crate::ticks;
        let expected = format!(
            r#"{{"type":"duel","attacker":{{"color":"white","kind":"pawn"}},
                "defender":{{"color":"black","kind":"pawn"}},
                "arena":{{"name":"placeholder","spawns":[[0.0,0.0,-20.0],[0.0,0.0,20.0]],"boxes":[{{"min":[0.0,0.0,0.0],"max":[1.0,2.0,3.0]}}],"ramps":[]}},
                "entity_id":7,"spawn_pos":[0.0,0.0,-20.0],"spawn_yaw":0.5,
                "time_left_ms":60000,"countdown_ms":3000,"waiting_for":null,"grace_ms":null,
                "weapon":{{"kind":"pistol","interval_ticks":{},"magazine":8,"reload_ticks":{}}},
                "enemy_weapon":{{"kind":"heavy","interval_ticks":{},"magazine":60,"reload_ticks":{}}},
                "capture_square":{{"file":3,"rank":4}}}}"#,
            t(400),
            t(1500),
            t(133),
            t(3500)
        );
        assert_eq!(
            serde_json::to_value(duel_phase(None, None)).unwrap(),
            json(&expected)
        );
    }

    #[test]
    fn a_practice_duel_has_no_capture_square() {
        let mut p = duel_phase(None, None);
        if let PhaseView::Duel { capture_square, .. } = &mut p {
            *capture_square = None;
        }
        let v = serde_json::to_value(p).unwrap();
        assert!(v.get("capture_square").is_none(), "{v}");
    }

    #[test]
    fn a_paused_duel_names_who_it_waits_for() {
        let v = serde_json::to_value(duel_phase(Some(Color::White), Some(15_000))).unwrap();
        assert_eq!(v["waiting_for"], "white");
        assert_eq!(v["grace_ms"], 15_000);
    }

    #[test]
    fn leave_queue_parses() {
        let msg: ClientMessage = serde_json::from_str(r#"{"type":"leave_queue"}"#).unwrap();
        assert_eq!(msg, ClientMessage::LeaveQueue);
    }

    #[test]
    fn rejoin_parses() {
        let msg: ClientMessage = serde_json::from_str(r#"{"type":"rejoin","token":"t"}"#).unwrap();
        assert_eq!(msg, ClientMessage::Rejoin { token: "t".into() });
    }

    #[test]
    fn duel_ended_json_shape() {
        let msg = ServerMessage::DuelEnded {
            winner: DuelRole::Attacker,
            reason: DuelEndReason::Timeout,
            attacker_health: 100,
            defender_health: 80,
        };
        assert_eq!(
            serde_json::to_value(&msg).unwrap(),
            json(
                r#"{"type":"duel_ended","winner":"attacker","reason":"timeout",
                    "attacker_health":100,"defender_health":80}"#
            )
        );
        for (reason, text) in [
            (DuelEndReason::Eliminated, "eliminated"),
            (DuelEndReason::Abandoned, "abandoned"),
        ] {
            assert_eq!(serde_json::to_value(reason).unwrap(), text);
        }
        assert_eq!(
            serde_json::to_value(DuelRole::Defender).unwrap(),
            "defender"
        );
    }

    #[test]
    fn rejoin_rejected_json_shape() {
        assert_eq!(
            serde_json::to_value(ServerMessage::RejoinRejected).unwrap(),
            json(r#"{"type":"rejoin_rejected"}"#)
        );
    }

    #[test]
    fn player_entity_carries_health() {
        let kind = EntityKind::Player {
            name: "w".into(),
            health: 100,
            ammo: 8,
            reloading: true,
        };
        assert_eq!(
            serde_json::to_value(kind).unwrap(),
            json(r#"{"type":"player","name":"w","health":100,"ammo":8,"reloading":true}"#)
        );
    }

    #[test]
    fn w2_an_entity_without_a_pose_stands_at_rest() {
        let e: EntityState = serde_json::from_str(
            r#"{"id":3,"kind":{"type":"player","name":"w","health":100,"ammo":8,"reloading":false},
                "pos":[0,0,0],"vel":[0,0,0],"on_ground":true,
                "ability":{"cooldown":0,"active":0,"dir":[0,0],"air_jump_used":false,"held":false},
                "yaw":0}"#,
        )
        .unwrap();
        assert_eq!(e.pose, crate::pose::Pose::default());
    }

    #[test]
    fn entity_state_carries_its_motion() {
        let e = EntityState {
            id: 3,
            kind: EntityKind::Player {
                name: "w".into(),
                health: 100,
                ammo: 8,
                reloading: false,
            },
            pos: [0.0, 0.5, 0.0],
            vel: [1.0, 2.0, 3.0],
            on_ground: false,
            ability: crate::movement::AbilityState {
                cooldown: 42,
                active: 3,
                dir: [0.6, -0.8],
                air_jump_used: true,
                held: true,
            },
            yaw: 0.0,
            pose: crate::pose::Pose::default(),
        };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(
            v["ability"],
            json(
                r#"{"cooldown":42,"active":3,"dir":[0.6000000238418579,-0.800000011920929],"air_jump_used":true,"held":true}"#
            )
        );
        let back: EntityState = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(back, e);
        assert_eq!(v["vel"], json("[1.0,2.0,3.0]"));
        assert_eq!(v["on_ground"], false);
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

    /// `join` names its time control; missing = the default, unknown = not a
    /// `ClientMessage` (plan time-controls D8).
    #[test]
    fn join_time_control() {
        let picked: ClientMessage =
            serde_json::from_str(r#"{"type":"join","name":"x","time_control":"3+2"}"#).unwrap();
        assert_eq!(
            picked,
            ClientMessage::Join {
                name: "x".into(),
                token: None,
                time_control: "3+2".parse().unwrap(),
            }
        );
        assert!(serde_json::from_str::<ClientMessage>(
            r#"{"type":"join","name":"x","time_control":"4+0"}"#
        )
        .is_err());
    }

    #[test]
    fn match_started_json_shape() {
        let msg = ServerMessage::MatchStarted {
            match_id: "m".into(),
            side: Color::Black,
            opponent_name: "alice".into(),
            rejoin_token: "tok".into(),
            time_control: "3+2".parse().unwrap(),
            opponent_bot: None,
        };
        assert_eq!(
            serde_json::to_value(&msg).unwrap(),
            json(
                r#"{"type":"match_started","match_id":"m","side":"black","opponent_name":"alice","rejoin_token":"tok","time_control":"3+2"}"#
            )
        );
    }

    #[test]
    fn match_state_carries_the_opponents_away_budget() {
        let msg = ServerMessage::MatchState {
            phase: PhaseView::Chess,
            board: Board::standard(),
            side_to_move: Color::White,
            clocks: Clocks {
                white_ms: 1,
                black_ms: 1,
                running: None,
            },
            legal_moves: vec![],
            draw_offer: None,
            check: None,
            last_move: None,
            opponent_away_ms: Some(45_000),
            moves: vec![],
        };
        let v = serde_json::to_value(&msg).unwrap();
        assert_eq!(v["opponent_away_ms"], 45_000);
        // Older JSON without the field still parses (plan reconnect W1).
        let mut old = v.clone();
        old.as_object_mut().unwrap().remove("opponent_away_ms");
        let back: ServerMessage = serde_json::from_value(old).unwrap();
        assert!(matches!(
            back,
            ServerMessage::MatchState {
                opponent_away_ms: None,
                ..
            }
        ));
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
            opponent_away_ms: None,
            moves: vec![],
        };
        let v = serde_json::to_value(&msg).unwrap();
        assert_eq!(v["check"], "white");
        assert_eq!(v["last_move"], serde_json::to_value(e2e4).unwrap());
    }

    /// The **Move list** (plan move-list P1).
    #[test]
    fn match_state_carries_the_move_list() {
        use crate::chess::{DuelMark, ListedMove};
        let msg = ServerMessage::MatchState {
            phase: PhaseView::Chess,
            board: Board::standard(),
            side_to_move: Color::White,
            clocks: Clocks {
                white_ms: 1,
                black_ms: 1,
                running: None,
            },
            legal_moves: vec![],
            draw_offer: None,
            check: None,
            last_move: None,
            opponent_away_ms: None,
            moves: vec![
                ListedMove {
                    san: "e4".into(),
                    duel: None,
                },
                ListedMove {
                    san: "exd5".into(),
                    duel: Some(DuelMark::Won),
                },
            ],
        };
        let v = serde_json::to_value(&msg).unwrap();
        assert_eq!(
            v["moves"],
            serde_json::json!([{"san":"e4","duel":null},{"san":"exd5","duel":"won"}])
        );
        assert_eq!(
            serde_json::to_value(DuelMark::Lost).unwrap(),
            serde_json::json!("lost")
        );
        let back: ServerMessage = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(back, msg);
        // A state without the field parses as an empty list.
        let mut old = v;
        old.as_object_mut().unwrap().remove("moves");
        let back: ServerMessage = serde_json::from_value(old).unwrap();
        assert!(matches!(back, ServerMessage::MatchState { moves, .. } if moves.is_empty()));
    }

    /// Bot messages (plan bot P1, D9).
    #[test]
    fn bot_messages_have_exact_json_shapes() {
        let text = r#"{"type":"play_bot","name":"neo","time_control":"3+2","difficulty":"hard"}"#;
        let msg = ClientMessage::PlayBot {
            name: "neo".into(),
            token: None,
            time_control: "3+2".parse().unwrap(),
            difficulty: Difficulty::Hard,
        };
        assert_eq!(serde_json::from_str::<ClientMessage>(text).unwrap(), msg);
        for (level, word) in [
            (Difficulty::Easy, "easy"),
            (Difficulty::Normal, "normal"),
            (Difficulty::Hard, "hard"),
        ] {
            assert_eq!(serde_json::to_value(level).unwrap(), word);
        }
        let started = ServerMessage::MatchStarted {
            match_id: "m".into(),
            side: Color::White,
            opponent_name: "Bot".into(),
            rejoin_token: "tok".into(),
            time_control: "3+2".parse().unwrap(),
            opponent_bot: Some(Difficulty::Easy),
        };
        assert_eq!(
            serde_json::to_value(&started).unwrap(),
            json(
                r#"{"type":"match_started","match_id":"m","side":"white","opponent_name":"Bot","rejoin_token":"tok","time_control":"3+2","opponent_bot":"easy"}"#
            )
        );
    }
}
