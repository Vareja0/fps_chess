// Player-facing text and button states. Pure: no DOM, no three.js.
import type {
  Color,
  DuelEndReason,
  DuelRole,
  GameResult,
  RejectReason,
  ResultReason,
  WeaponKind,
} from "../net/protocol";

const REASON_TEXT: Record<ResultReason, string> = {
  checkmate: "checkmate",
  king_capture: "king captured",
  king_lost_duel: "king lost its duel",
  stalemate: "stalemate",
  threefold_repetition: "threefold repetition",
  fifty_move_rule: "fifty-move rule",
  bare_kings: "only kings left",
  opponent_left: "opponent left",
  resignation: "resignation",
  timeout: "time",
  draw_agreement: "agreement",
};

/** "You win — checkmate" / "You lose — time" / "Draw — stalemate". */
export function resultText(result: GameResult, mySide: Color | undefined): string {
  const why = REASON_TEXT[result.reason];
  if (result.winner === null) return `Draw — ${why}`;
  return result.winner === mySide ? `You win — ${why}` : `You lose — ${why}`;
}

const REJECT_TEXT: Record<RejectReason, string> = {
  illegal: "Illegal move",
  not_your_turn: "Not your turn",
  wrong_phase: "Wait for the duel to end",
};

export function rejectText(reason: RejectReason): string {
  return REJECT_TEXT[reason];
}

export type DrawButtons = "hidden" | "offer" | "pending" | "answer";

/** Which draw buttons to show (plan D11). */
export function drawButtons(input: {
  inMatch: boolean;
  phase: "chess" | "duel";
  drawOffer: Color | null;
  mySide: Color;
}): DrawButtons {
  if (!input.inMatch || input.phase !== "chess") return "hidden";
  if (input.drawOffer === null) return "offer";
  return input.drawOffer === input.mySide ? "pending" : "answer";
}

/** "m:ss", rounding up so 0:00 means time is really up. */
export function clockText(ms: number): string {
  const s = Math.max(0, Math.ceil(ms / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

/** Duel status line: healths and time left, or the grace countdown while paused. */
export function duelStatus(input: {
  myHealth: number;
  enemyHealth: number;
  timeLeftMs: number;
  waitingGraceMs: number | null;
}): string {
  if (input.waitingGraceMs !== null) return `Waiting for opponent ${clockText(input.waitingGraceMs)}`;
  return `You ${input.myHealth} · Enemy ${input.enemyHealth} · ${clockText(input.timeLeftMs)}`;
}

const DUEL_REASON_TEXT: Record<DuelEndReason, string> = {
  eliminated: "eliminated",
  timeout: "time up",
  abandoned: "opponent didn't return",
};

/** "Duel won — time up" / "Duel lost — eliminated", from my role in the duel. */
export function duelEndedText(ended: { winner: DuelRole; reason: DuelEndReason }, myRole: DuelRole): string {
  return `Duel ${ended.winner === myRole ? "won" : "lost"} — ${DUEL_REASON_TEXT[ended.reason]}`;
}

export function rejoinFailedText(): string {
  return "Could not rejoin the match";
}

const WEAPON_NAME: Record<WeaponKind, string> = {
  pistol: "Pistol",
  shotgun: "Shotgun",
  smg: "SMG",
  assault_rifle: "Assault rifle",
  heavy: "LMG",
};

/** "Pistol 8/8" / "Pistol Reloading…". */
export function weaponHud(w: { kind: WeaponKind; ammo: number; magazine: number; reloading: boolean }): string {
  return `${WEAPON_NAME[w.kind]} ${w.reloading ? "Reloading…" : `${w.ammo}/${w.magazine}`}`;
}
