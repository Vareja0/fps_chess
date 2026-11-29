// The **Leaderboard** over REST (plan leaderboard D5, D10). Mirrors the JSON
// of `server/src/gateway/leaderboard.rs` by hand. Pure apart from the
// injected `fetch`, so tested in node.
import { tr } from "../i18n/i18n";

/** One ranked **Account**; `rank` shared by equal ratings (1, 2, 2, 4). */
export interface LeaderboardEntry {
  rank: number;
  username: string;
  rating: number;
  matches_played: number;
  matches_won: number;
}

/** The caller's own row: `rank` null while their rating is provisional. */
export type LeaderboardYou = Omit<LeaderboardEntry, "rank"> & { rank: number | null };

export interface Leaderboard {
  entries: LeaderboardEntry[];
  you: LeaderboardYou | null;
}

export type LeaderboardResult = { ok: true; board: Leaderboard } | { ok: false; error: string };

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;
const isCount = (v: unknown): v is number => Number.isInteger(v) && (v as number) >= 0;
const isRank = (v: unknown): v is number => Number.isInteger(v) && (v as number) >= 1;

function parseRow(v: unknown, rankMayBeNull: boolean): LeaderboardYou | null {
  if (!isObject(v)) return null;
  const { rank, username, rating, matches_played, matches_won } = v;
  const rankOk = isRank(rank) || (rankMayBeNull && rank === null);
  if (!rankOk || typeof username !== "string" || !Number.isInteger(rating) || !isCount(matches_played) || !isCount(matches_won)) return null;
  return { rank: rank as number | null, username, rating: rating as number, matches_played, matches_won };
}

/** A `GET /api/leaderboard` body; `null` if anything is malformed (D10). */
export function parseLeaderboard(body: unknown): Leaderboard | null {
  if (!isObject(body) || !Array.isArray(body.entries) || !("you" in body)) return null;
  const entries = body.entries.map((e) => parseRow(e, false) as LeaderboardEntry | null);
  if (!entries.every((e): e is LeaderboardEntry => e !== null)) return null;
  if (body.you === null) return { entries, you: null };
  const you = parseRow(body.you, true);
  return you ? { entries, you } : null;
}

/** Fetch the board, as the login `token` (its own row) or as a guest (`null`); never throws. */
export async function fetchLeaderboard(token: string | null, fetchImpl: typeof fetch = fetch): Promise<LeaderboardResult> {
  const failed = (error: string): LeaderboardResult => ({ ok: false, error });
  let res: Response;
  try {
    res = await fetchImpl("/api/leaderboard", { headers: token === null ? {} : { authorization: `Bearer ${token}` } });
  } catch {
    return failed(tr().net.unreachable);
  }
  if (res.status === 503) return failed(tr().net.leaderboardDown);
  if (!res.ok) return failed(tr().net.generic);
  const board = parseLeaderboard(await res.json().catch(() => null));
  return board ? { ok: true, board } : failed(tr().net.generic);
}
