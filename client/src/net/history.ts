// Match history over REST (plan history-screen D8, D9). Pure apart from the
// injected `fetch`, so it is tested in node, like `auth.ts`.
import type { ChessMove, Color, DuelEndReason, DuelRole, PieceKind, ResultReason, Square } from "./protocol";

/**
 * One match from the caller's side. Mirrors the server's
 * `services::history::HistoryEntry` JSON (plan match-history D7) by hand.
 */
export interface HistoryEntry {
  id: string;
  color: Color;
  opponent: { name: string; account: boolean };
  result: "win" | "loss" | "draw";
  reason: ResultReason;
  rating_before: number | null;
  rating_after: number | null;
  started_at: string;
  finished_at: string;
  /** The match's **Time control** id as stored (`"3+2"`); any text (plan time-controls D14). */
  time_control: string;
}

/** One duelist's side of a **Duel record** (`damage` from the server is not mirrored, plan history-duels D6). */
export interface DuelistEntry {
  piece: PieceKind;
  health: number;
  shots: number;
  hits: number;
}

/**
 * One **Duel record** from the caller's side. Mirrors the server's
 * `services::history::DuelView` JSON (plan duel-detail D4) by hand.
 */
export interface DuelEntry {
  order: number;
  move: ChessMove;
  arena: string;
  role: DuelRole;
  won: boolean;
  reason: DuelEndReason;
  duration_ms: number;
  you: DuelistEntry;
  opponent: DuelistEntry;
}

/** One match with its duels: mirrors `services::history::MatchDetail` (plan history-duels D6). */
export interface MatchDetail extends HistoryEntry {
  duels: DuelEntry[];
}

export type HistoryResult =
  | { ok: true; matches: HistoryEntry[] }
  | { ok: false; expired: true }
  | { ok: false; expired: false; error: string };

export type MatchDetailResult =
  | { ok: true; detail: MatchDetail }
  | { ok: false; expired: true }
  | { ok: false; expired: false; error: string };

/** The `matches` of a `GET /api/me/matches` body; `null` if anything is malformed (D14). */
export function parseHistory(body: unknown): HistoryEntry[] | null {
  if (!isObject(body) || !Array.isArray(body.matches)) return null;
  const entries = body.matches.map(parseEntry);
  return entries.every((e): e is HistoryEntry => e !== null) ? entries : null;
}

/**
 * A `GET /api/me/matches/{id}` body; `null` if anything is malformed, one bad
 * duel included (plan history-duels D6).
 */
export function parseMatchDetail(body: unknown): MatchDetail | null {
  const entry = parseEntry(body);
  if (!entry || !isObject(body) || !Array.isArray(body.duels)) return null;
  const duels = body.duels.map(parseDuel);
  return duels.every((d): d is DuelEntry => d !== null) ? { ...entry, duels } : null;
}

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;
const isDate = (v: unknown): v is string => typeof v === "string" && !Number.isNaN(Date.parse(v));
const isRating = (v: unknown): v is number | null => v === null || typeof v === "number";
const oneOf =
  <T extends string>(values: readonly T[]) =>
  (v: unknown): v is T =>
    (values as readonly unknown[]).includes(v);

const isColor = oneOf<Color>(["white", "black"]);
const isResult = oneOf<HistoryEntry["result"]>(["win", "loss", "draw"]);
const isReason = oneOf<ResultReason>([
  "checkmate",
  "king_capture",
  "king_lost_duel",
  "stalemate",
  "threefold_repetition",
  "fifty_move_rule",
  "bare_kings",
  "opponent_left",
  "resignation",
  "timeout",
  "draw_agreement",
]);

const isCount = (v: unknown): v is number => Number.isInteger(v) && (v as number) >= 0;
const isPiece = oneOf<PieceKind>(["pawn", "knight", "bishop", "rook", "queen", "king"]);
const isRole = oneOf<DuelRole>(["attacker", "defender"]);
const isDuelReason = oneOf<DuelEndReason>(["eliminated", "timeout", "abandoned"]);

function parseSquare(v: unknown): Square | null {
  if (!isObject(v)) return null;
  const onBoard = (n: unknown): n is number => isCount(n) && n <= 7;
  return onBoard(v.file) && onBoard(v.rank) ? { file: v.file, rank: v.rank } : null;
}

function parseMove(v: unknown): ChessMove | null {
  if (!isObject(v)) return null;
  const from = parseSquare(v.from);
  const to = parseSquare(v.to);
  const promotion = v.promotion;
  if (!from || !to || !(promotion === null || isPiece(promotion))) return null;
  return { from, to, promotion };
}

function parseDuelist(v: unknown): DuelistEntry | null {
  if (!isObject(v)) return null;
  const { piece, health, shots, hits } = v;
  return isPiece(piece) && isCount(health) && isCount(shots) && isCount(hits) ? { piece, health, shots, hits } : null;
}

function parseDuel(v: unknown): DuelEntry | null {
  if (!isObject(v)) return null;
  const { order, arena, role, won, reason, duration_ms } = v;
  const move = parseMove(v.move);
  const you = parseDuelist(v.you);
  const opponent = parseDuelist(v.opponent);
  const valid =
    isCount(order) &&
    order >= 1 &&
    move !== null &&
    typeof arena === "string" &&
    isRole(role) &&
    typeof won === "boolean" &&
    isDuelReason(reason) &&
    isCount(duration_ms) &&
    you !== null &&
    opponent !== null;
  return valid ? { order, move, arena, role, won, reason, duration_ms, you, opponent } : null;
}

function parseEntry(v: unknown): HistoryEntry | null {
  if (!isObject(v) || !isObject(v.opponent)) return null;
  const { id, color, opponent, result, reason, rating_before, rating_after, started_at, finished_at, time_control } = v;
  const { name, account } = opponent;
  const valid =
    typeof id === "string" &&
    isColor(color) &&
    typeof name === "string" &&
    typeof account === "boolean" &&
    isResult(result) &&
    isReason(reason) &&
    isRating(rating_before) &&
    isRating(rating_after) &&
    isDate(started_at) &&
    isDate(finished_at) &&
    typeof time_control === "string";
  if (!valid) return null;
  return {
    id,
    color,
    opponent: { name, account },
    result,
    reason,
    rating_before,
    rating_after,
    started_at,
    finished_at,
    time_control,
  };
}

/**
 * Fetch the logged-in player's recent matches, at most `limit` (the server's
 * default 20 without one, player-hub D7); never throws (D4–D6, D15).
 */
export async function fetchHistory(
  token: string,
  fetchImpl: typeof fetch = fetch,
  limit?: number,
): Promise<HistoryResult> {
  const failed = (error: string): HistoryResult => ({ ok: false, expired: false, error });
  const url = limit === undefined ? "/api/me/matches" : `/api/me/matches?limit=${limit}`;
  let res: Response;
  try {
    res = await fetchImpl(url, { headers: { authorization: `Bearer ${token}` } });
  } catch {
    return failed("Can't reach the server");
  }
  if (res.status === 401) return { ok: false, expired: true };
  if (res.status === 503) return failed("Match history is unavailable");
  if (!res.ok) return failed("Something went wrong");
  const matches = parseHistory(await res.json().catch(() => null));
  return matches ? { ok: true, matches } : failed("Something went wrong");
}

/** Fetch one of the logged-in player's matches with its duels; never throws (plan history-duels D5, D6). */
export async function fetchMatchDetail(token: string, id: string, fetchImpl: typeof fetch = fetch): Promise<MatchDetailResult> {
  const failed = (error: string): MatchDetailResult => ({ ok: false, expired: false, error });
  let res: Response;
  try {
    res = await fetchImpl(`/api/me/matches/${encodeURIComponent(id)}`, { headers: { authorization: `Bearer ${token}` } });
  } catch {
    return failed("Can't reach the server");
  }
  if (res.status === 401) return { ok: false, expired: true };
  if (res.status === 404) return failed("Match not found");
  if (res.status === 503) return failed("Match history is unavailable");
  if (!res.ok) return failed("Something went wrong");
  const detail = parseMatchDetail(await res.json().catch(() => null));
  return detail ? { ok: true, detail } : failed("Something went wrong");
}
