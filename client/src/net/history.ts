// Match history over REST (plan history-screen D8, D9). Pure apart from the
// injected `fetch`, so it is tested in node, like `auth.ts`.
import type { Color, ResultReason } from "./protocol";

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

export type HistoryResult =
  | { ok: true; matches: HistoryEntry[] }
  | { ok: false; expired: true }
  | { ok: false; expired: false; error: string };

/** The `matches` of a `GET /api/me/matches` body; `null` if anything is malformed (D14). */
export function parseHistory(body: unknown): HistoryEntry[] | null {
  if (!isObject(body) || !Array.isArray(body.matches)) return null;
  const entries = body.matches.map(parseEntry);
  return entries.every((e): e is HistoryEntry => e !== null) ? entries : null;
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
