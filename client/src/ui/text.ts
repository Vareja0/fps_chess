// Player-facing text and button states. Pure: no DOM, no three.js.
import type {
  AccountSummary,
  Color,
  DuelEndReason,
  DuelRole,
  GameResult,
  Piece,
  PieceKind,
  RejectReason,
  ResultReason,
  WeaponKind,
} from "../net/protocol";

const PIECE_GLYPH: Record<PieceKind, string> = {
  king: "♚",
  queen: "♛",
  rook: "♜",
  bishop: "♝",
  knight: "♞",
  pawn: "♟",
};

/** Filled chess glyph for a kind; side colour is CSS, so one set serves both (plan hud, D4). */
export function pieceGlyph(kind: PieceKind): string {
  return PIECE_GLYPH[kind];
}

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

/** "m:ss" counting up (the matchmaking timer, plan interface D10). */
export function elapsedText(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

/** The game over screen's duel tally (plan interface D6). */
export function recordText(record: { won: number; lost: number }): string {
  return `Duels: ${record.won} won · ${record.lost} lost`;
}

const sideWord = (c: Color) => (c === "white" ? "White" : "Black");

/** "White" / "Black" for any UI text. */
export const sideName = sideWord;

export interface DuelHudView {
  banner: string;
  timer: string;
  /** null = not known yet (shown as a dash). */
  myHealth: number | null;
  enemyHealth: number | null;
  weapon: string;
}

/** What the duel HUD shows (plan: docs/plans/duel-view.md, D2). */
export function duelHud(input: {
  attacker: Piece;
  defender: Piece;
  /** null until the duel's first snapshot. */
  myHealth: number | null;
  enemyHealth: number | null;
  timeLeftMs: number;
  waitingGraceMs: number | null;
  weapon: { kind: WeaponKind; ammo: number | null; magazine: number; reloading: boolean };
}): DuelHudView {
  const health = (h: number | null) => (h === null ? null : Math.max(0, Math.min(100, h)));
  const { attacker: a, defender: d } = input;
  return {
    banner: `${sideWord(a.color)} ${a.kind} vs ${sideWord(d.color)} ${d.kind}`,
    timer:
      input.waitingGraceMs === null
        ? clockText(input.timeLeftMs)
        : `Waiting for opponent ${clockText(input.waitingGraceMs)}`,
    myHealth: health(input.myHealth),
    enemyHealth: health(input.enemyHealth),
    weapon: weaponHud(input.weapon),
  };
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

/** "Pistol" / "LMG"… */
export function weaponName(kind: WeaponKind): string {
  return WEAPON_NAME[kind];
}

/** "7/8"; "–/8" when the server has not reported ammo yet. */
export function ammoText(ammo: number | null, magazine: number): string {
  return `${ammo ?? "–"}/${magazine}`;
}

/** "Pistol 8/8" / "Pistol Reloading…" / "Pistol –/8" (ammo not known yet). */
export function weaponHud(w: { kind: WeaponKind; ammo: number | null; magazine: number; reloading: boolean }): string {
  return `${weaponName(w.kind)} ${w.reloading ? "Reloading…" : ammoText(w.ammo, w.magazine)}`;
}

/** The click overlay at duel start (plan D7). */
export function fightPrompt(mine: PieceKind, theirs: PieceKind): string {
  return `Click to fight — your ${mine} vs their ${theirs}`;
}

/** The logged-in menu's stats line (plan accounts D6). */
export function accountText(a: AccountSummary): string {
  const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : word.endsWith("h") ? "es" : "s"}`;
  return `Rating ${a.rating} · ${plural(a.matches_won, "win")} in ${plural(a.matches_played, "match")}`;
}
