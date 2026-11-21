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
  const { id, color, opponent, result, reason, rating_before, rating_after, started_at, finished_at } = v;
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
    isDate(finished_at);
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
  };
}

/** Fetch the logged-in player's recent matches; never throws (D4–D6, D15). */
export async function fetchHistory(token: string, fetchImpl: typeof fetch = fetch): Promise<HistoryResult> {
  const failed = (error: string): HistoryResult => ({ ok: false, expired: false, error });
  let res: Response;
  try {
    res = await fetchImpl("/api/me/matches", { headers: { authorization: `Bearer ${token}` } });
  } catch {
    return failed("Can't reach the server");
  }
  if (res.status === 401) return { ok: false, expired: true };
  if (res.status === 503) return failed("Match history is unavailable");
  if (!res.ok) return failed("Something went wrong");
  const matches = parseHistory(await res.json().catch(() => null));
  return matches ? { ok: true, matches } : failed("Something went wrong");
}

export type HistoryAction = "render" | "logout-and-menu" | "logout" | "ignore";

/** What to do with an answer to `request`, given the state `now` (D10). */
export function historyAction(
  result: HistoryResult,
  request: { seq: number; token: string },
  now: { latestSeq: number; token: string | null; historyVisible: boolean },
): HistoryAction {
  const current = request.seq === now.latestSeq && now.historyVisible;
  if (!result.ok && result.expired) {
    // Only the login that sent the request may be logged out by its answer.
    if (now.token !== request.token) return "ignore";
    return current ? "logout-and-menu" : "logout";
  }
  return current ? "render" : "ignore";
}
