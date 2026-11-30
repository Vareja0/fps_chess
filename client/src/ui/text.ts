// Player-facing text and button states. Pure: no DOM, no three.js.
import { timeControlLabel } from "../game/timeControl";
import { traitCooldown, traitFor, type AbilityState, type Trait } from "../game/movement";
import { PRACTICE_WEAPON } from "../game/practice";
import type {
  AccountSummary,
  Color,
  Difficulty,
  DuelEndReason,
  DuelRole,
  GameResult,
  Piece,
  PieceKind,
  RejectReason,
  ResultReason,
  WeaponKind,
} from "../net/protocol";
import type { Half } from "../game/clientFlow";
import type { DuelEntry, DuelistEntry, HistoryEntry, MatchDetail } from "../net/history";
import type { Leaderboard, LeaderboardYou } from "../net/leaderboard";
import type { Profile } from "../net/profile";
import { tr } from "../i18n/i18n";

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


/** A finished match from my side (plan game-audio R6). */
export type MatchResult = "won" | "lost" | "drawn";

export function resultFor(result: GameResult, mySide: Color | undefined): MatchResult {
  if (result.winner === null) return "drawn";
  return result.winner === mySide ? "won" : "lost";
}

/** "You win — checkmate" / "You lose — time" / "Draw — stalemate". */
export function resultText(result: GameResult, mySide: Color | undefined): string {
  const why = tr().reason[result.reason];
  const head = tr().result[resultFor(result, mySide)];
  return `${head} — ${why}`;
}


export function rejectText(reason: RejectReason): string {
  return tr().reject[reason];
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
  return tr().duel.record(record.won, record.lost);
}

const sideWord = (c: Color) => tr().side[c];

/** "White" / "Black" for any UI text. */
export const sideName = sideWord;

export interface DuelWeaponView {
  kind: WeaponKind;
  name: string;
  /** null until the duel's first snapshot (shown as a dash). */
  ammo: number | null;
  magazine: number;
  /** Fraction of the running reload elapsed (0..1); null when not reloading (drives the ring). */
  reloadProgress: number | null;
}

export interface DuelHudView {
  /** The duel's pieces; the banner renders them as side-tinted glyphs (plan hud, D3/D8). */
  banner: { attacker: Piece; defender: Piece };
  timer: string;
  /** True in the last 10 s of a running duel (pulse); never during the waiting-grace line. */
  urgent: boolean;
  /** The duel countdown's big centred text: "3", "2", "1", then "Fight!"; null otherwise (plan duel-countdown D8). */
  countdown: string | null;
  /** null = not known yet (shown as a dash). */
  myHealth: number | null;
  enemyHealth: number | null;
  weapon: DuelWeaponView;
}

/** What the duel HUD shows (plan: docs/plans/duel-view.md, D2; shape: docs/plans/hud.md, D3). */
export function duelHud(input: {
  attacker: Piece;
  defender: Piece;
  /** null until the duel's first snapshot. */
  myHealth: number | null;
  enemyHealth: number | null;
  timeLeftMs: number;
  waitingGraceMs: number | null;
  /** Duel countdown left (ms, ≤ 0 once over); null when the duel state had none or is paused. */
  countdownMs: number | null;
  weapon: { kind: WeaponKind; ammo: number | null; magazine: number; reloadProgress: number | null };
}): DuelHudView {
  const health = (h: number | null) => (h === null ? null : Math.max(0, Math.min(100, h)));
  const { attacker: a, defender: d } = input;
  return {
    banner: { attacker: a, defender: d },
    timer:
      input.waitingGraceMs === null
        ? clockText(input.timeLeftMs)
        : tr().duel.waiting(clockText(input.waitingGraceMs)),
    urgent: input.waitingGraceMs === null && input.timeLeftMs <= 10_000,
    countdown: countdownText(input.countdownMs),
    myHealth: health(input.myHealth),
    enemyHealth: health(input.enemyHealth),
    weapon: {
      kind: input.weapon.kind,
      name: weaponName(input.weapon.kind),
      ammo: input.weapon.ammo,
      magazine: input.weapon.magazine,
      reloadProgress: input.weapon.reloadProgress,
    },
  };
}

/** How long "Fight!" shows after the countdown (plan duel-countdown D8). */
export const FIGHT_SHOWN_MS = 500;

function countdownText(ms: number | null): string | null {
  if (ms === null) return null;
  if (ms > 0) return String(Math.ceil(ms / 1000));
  return ms > -FIGHT_SHOWN_MS ? tr().duel.fight : null;
}

/** "♝ vs ♟" — the matchup banner's text form; the visible banner is tinted glyph spans (plan hud, D4). */
export function bannerText(attacker: Piece, defender: Piece): string {
  return `${pieceGlyph(attacker.kind)} vs ${pieceGlyph(defender.kind)}`;
}


/** "Duel won — time up" / "Duel lost — eliminated", from my role in the duel. */
export function duelEndedText(ended: { winner: DuelRole; reason: DuelEndReason }, myRole: DuelRole): string {
  return tr().duel.ended(ended.winner === myRole, tr().duel.reason[ended.reason]);
}

/** The status line while the opponent is away (plan reconnect D8): whole seconds left, rounded up. */
export function opponentAwayText(leftMs: number): string {
  return tr().duel.opponentAway(Math.ceil(Math.max(0, leftMs) / 1000));
}

export function rejoinFailedText(): string {
  return tr().duel.rejoinFailed;
}


/** "Pistol" / "LMG"… */
export function weaponName(kind: WeaponKind): string {
  return tr().weapon[kind];
}

/** "7/8"; "–/8" when the server has not reported ammo yet. */
export function ammoText(ammo: number | null, magazine: number): string {
  return `${ammo ?? "–"}/${magazine}`;
}


/** The trait's name on the duel HUD (plan traits D12). */
export function traitName(t: Trait): string {
  return tr().trait[t];
}

/** What the duel HUD shows about our trait (plan traits D12). */
export interface TraitHudView {
  name: string;
  /** It would start now. */
  ready: boolean;
  /** Cooldown left as a fraction 1..0, or null when not cooling down. */
  cooldown: number | null;
  /** A dash or charge running, or the rook holding its sprint. */
  active: boolean;
}

export function traitHud(t: Trait, a: AbilityState): TraitHudView {
  const cooldown = a.cooldown > 0 && traitCooldown(t) > 0 ? a.cooldown / traitCooldown(t) : null;
  return {
    name: traitName(t),
    ready: cooldown === null && !(t === "double_jump" && a.airJumpUsed),
    cooldown,
    active: a.active > 0 || (t === "sprint" && a.held),
  };
}

/** The click overlay at duel start (plan D7). */
export function fightPrompt(mine: PieceKind, theirs: PieceKind): string {
  return tr().duel.prompt(mine, theirs);
}

/** One History screen row (plan history-screen D3). */
export interface HistoryRow {
  badge: string;
  tone: "win" | "loss" | "draw";
  opponent: string;
  guest: boolean;
  reason: string;
  rating: string;
  when: string;
  /** `"Blitz 3 + 2"` (plan time-controls D13). */
  control: string;
  /** The row's second line: reason · control. */
  detail: string;
}

/** `entry` as a History screen row; `timeZone` defaults to the browser's (D12). */
export function historyRow(entry: HistoryEntry, timeZone?: string): HistoryRow {
  const { rating_before: before, rating_after: after } = entry;
  const delta = before === null || after === null ? null : after - before;
  const reason = historyReason(entry);
  const control = timeControlLabel(entry.time_control);
  return {
    badge: tr().history.badge[entry.result],
    tone: entry.result,
    opponent: entry.opponent.name,
    guest: !entry.opponent.account,
    reason,
    rating: delta === null ? "—" : `${delta > 0 ? "+" : ""}${delta} → ${after}`,
    when: shortDate(entry.finished_at, timeZone),
    control,
    detail: `${reason} · ${control}`,
  };
}


/** The words for a reason, as on the game over screen. */
export function reasonText(reason: ResultReason): string {
  return tr().reason[reason];
}


function historyReason(entry: HistoryEntry): string {
  const sided = (tr().sidedReason as Partial<Record<ResultReason, { win: string; loss: string }>>)[entry.reason];
  if (sided && entry.result !== "draw") return sided[entry.result];
  return reasonText(entry.reason);
}

/** An account's **Record**: `12 W · 5 L · 2 D`; losses = played − won − drawn, never below 0 (plan player-hub D10). */
export function accountRecordText(p: { matches_played: number; matches_won: number; matches_drawn: number }): string {
  const lost = Math.max(0, p.matches_played - p.matches_won - p.matches_drawn);
  return tr().history.record(p.matches_won, lost, p.matches_drawn);
}

/** **Win rate** as a rounded whole percent (`Math.round`, so 12.5 → 13); "—" before any match (D10). */
export function winRateText(p: { matches_played: number; matches_won: number }): string {
  return p.matches_played === 0 ? "—" : `${Math.round((100 * p.matches_won) / p.matches_played)}%`;
}

/** `Nov 2026`: the UTC month and year an account was made (D10). */
export function memberSinceText(iso: string): string {
  const date = new Date(iso);
  return tr().date.monthYear(tr().date.months[date.getUTCMonth()], date.getUTCFullYear());
}

/** `1 match played` / `19 matches played`: Home's cached line while it loads (D6). */
export function playedText(played: number): string {
  return tr().history.played(played);
}

/** `21 Nov, 14:30` in `timeZone`, from numeric parts so ICU's month names and punctuation don't leak in (D12). */
function shortDate(iso: string, timeZone?: string): string {
  const parts = new Intl.DateTimeFormat("en-US", {
    timeZone,
    day: "numeric",
    month: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
  }).formatToParts(new Date(iso));
  const part = (type: Intl.DateTimeFormatPartTypes) => parts.find((p) => p.type === type)?.value ?? "";
  return tr().date.short(Number(part("day")), tr().date.months[Number(part("month")) - 1], part("hour"), part("minute"));
}

/** A **Rating** as shown: a **Provisional rating** gets "?" (plan glicko-ratings D6). */
export function ratingText(rating: number, provisional: boolean): string {
  return provisional ? `${rating}?` : String(rating);
}

/** **Home**'s four stat tiles (plan menu-redesign D13): fresh once loaded, else the cached summary's rating and played. */
export function homeTiles(stats: Half<Profile>, cached: AccountSummary): { rating: string; record: string; winRate: string; played: string; note: string } {
  if (stats.state === "ok") {
    const p = stats.value;
    return { rating: ratingText(p.rating, p.provisional), record: accountRecordText(p), winRate: winRateText(p), played: String(p.matches_played), note: "" };
  }
  return {
    rating: ratingText(cached.rating, cached.provisional),
    record: "—",
    winRate: "—",
    played: String(cached.matches_played),
    note: stats.state === "error" ? stats.text : "",
  };
}

const PIECE_LETTER: Record<PieceKind, string> = { king: "K", queen: "Q", rook: "R", bishop: "B", knight: "N", pawn: "" };
const FILES = "abcdefgh";

/** Short capture notation (plan history-duels D2): `Nxd5`, a pawn `exd5`, a promotion `exd8=Q`; no board, so no disambiguation. */
export function duelNotation(duel: DuelEntry): string {
  const attacker = duel.role === "attacker" ? duel.you.piece : duel.opponent.piece;
  const { from, to, promotion } = duel.move;
  const by = attacker === "pawn" ? FILES[from.file] : PIECE_LETTER[attacker];
  const promoted = promotion === null ? "" : `=${PIECE_LETTER[promotion]}`;
  return `${by}x${FILES[to.file]}${to.rank + 1}${promoted}`;
}

/** One duel of an open match on the History screen (plan history-duels D3, D9). */
export interface DuelRow {
  title: string;
  tone: "win" | "loss";
  outcome: string;
  reason: string;
  matchup: string;
  you: string;
  them: string;
}

/** The open match's status line (D5): `null` when there are duels to list. */
export function openMatchText(half: Half<MatchDetail>): string | null {
  if (half.state === "loading") return tr().history.loading;
  if (half.state === "error") return half.text;
  return half.value.duels.length === 0 ? tr().history.noDuels : null;
}

/** The duels of a match, in the server's order (D3). */
export function duelRows(detail: MatchDetail): DuelRow[] {
  return detail.duels.map((d) => {
    const arena = d.arena === "" ? "" : ` · ${d.arena[0].toUpperCase()}${d.arena.slice(1)}`;
    const reason = d.reason === "abandoned" && !d.won ? tr().duel.youDidntReturn : tr().duel.reason[d.reason];
    return {
      title: `${d.order}. ${duelNotation(d)}${arena}`,
      tone: d.won ? "win" : "loss",
      outcome: d.won ? tr().history.won : tr().history.lost,
      reason,
      matchup: tr().history.matchup(d.you.piece, tr().history.role[d.role], d.opponent.piece, fightTime(d.duration_ms)),
      you: duelistLine(tr().history.you, d.you),
      them: duelistLine(tr().history.them, d.opponent),
    };
  });
}

/** `m:ss`, seconds floored; minutes may pass 59 (D3). */
function fightTime(ms: number): string {
  const seconds = Math.floor(ms / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

/** `You 100 HP · 8/12 hits (67%)`; **Accuracy** is a dash with no shots (D3). */
function duelistLine(who: string, d: DuelistEntry): string {
  const accuracy = d.shots === 0 ? "—" : `${Math.round((100 * d.hits) / d.shots)}%`;
  return tr().history.duelist(who, d.health, d.hits, d.shots, accuracy);
}

/** One **Leaderboard** row as shown (plan leaderboard D4, D6). */
export interface LeaderboardRow {
  rank: string;
  name: string;
  rating: string;
  played: string;
  winRate: string;
  mine: boolean;
}


/** The Leaderboard page (D6): rows, the own row below them when ranked outside, and its two lines. */
export function leaderboardView(board: Leaderboard): { rows: LeaderboardRow[]; tail: LeaderboardRow | null; empty: string; note: string } {
  const you = board.you;
  const row = (r: LeaderboardYou & { rank: number }): LeaderboardRow => ({
    rank: `#${r.rank}`,
    name: r.username,
    rating: String(r.rating),
    played: String(r.matches_played),
    winRate: winRateText(r),
    mine: you !== null && r.username === you.username,
  });
  const rows = board.entries.map(row);
  const listed = rows.some((r) => r.mine);
  const tail = you !== null && you.rank !== null && !listed ? row({ ...you, rank: you.rank }) : null;
  return {
    rows,
    tail,
    empty: board.entries.length === 0 ? tr().leaderboard.empty : "",
    note: you !== null && you.rank === null ? tr().leaderboard.provisional : "",
  };
}

/** The bound keys' labels, by action (plan key-bindings D9). */
export type KeyLabels = Record<"forward" | "back" | "left" | "right" | "jump" | "trait" | "reload", string>;

/** The four move keys in reading order forward, left, back, right (`WASD`); joined with `/` unless all are one character. */
function moveKeys(l: KeyLabels): string {
  const keys = [l.forward, l.left, l.back, l.right];
  return keys.every((k) => [...k].length === 1) ? keys.join("") : keys.join("/");
}

/** The click-to-play overlay (plan key-bindings D3). */
export function overlayText(labels: KeyLabels): string {
  return tr().controls.overlay(moveKeys(labels));
}

/** How to play's controls line (plan key-bindings D3). */
export function howToPlayControls(l: KeyLabels): string {
  return tr().controls.howTo(moveKeys(l), l.reload, l.jump, l.trait);
}

// ---- practice range (plan practice-range D4, D10, D13) ----

/** The practice stats as the flow holds them. */
export interface PracticeStatsView {
  shots: number;
  hits: number;
  lastTtkMs: number | null;
  bestTtkMs: number | null;
}

const seconds = (ms: number | null) => (ms === null ? "—" : `${(ms / 1000).toFixed(2).replace(".", tr().decimal)} s`);

/** The stats panel's texts: accuracy a whole percent (— with no shots), times like `1.24 s` (— before a kill). */
export function practiceStatsText(s: PracticeStatsView | null): { shots: string; hits: string; accuracy: string; last: string; best: string } {
  const shots = s?.shots ?? 0;
  const hits = s?.hits ?? 0;
  return {
    shots: String(shots),
    hits: String(hits),
    accuracy: shots === 0 ? "—" : `${Math.round((hits / shots) * 100)}%`,
    last: seconds(s?.lastTtkMs ?? null),
    best: seconds(s?.bestTtkMs ?? null),
  };
}

/** A practice piece card: `Rook: Assault rifle · Sprint`. */
export function practicePieceText(kind: PieceKind): string {
  return tr().practice.piece(kind, weaponName(PRACTICE_WEAPON[kind]), traitName(traitFor(kind)));
}

/** The opponent's name as shown: a **Bot** by its **Difficulty** (plan bot D9), a player by their name. */
export function opponentLabel(name: string, bot: Difficulty | undefined): string {
  return bot === undefined ? name : tr().bot.name(tr().bot.difficulty[bot]);
}
