// The caller's profile over REST (plan player-hub D4): `GET /api/me`. Pure
// apart from the injected `fetch`, so it is tested in node.
import { tr } from "../i18n/i18n";

/**
 * What the Profile page and Home show about the account. Mirrors the
 * server's `services::accounts::AccountProfile` JSON by hand.
 */
export interface Profile {
  username: string;
  member_since: string;
  rating: number;
  matches_played: number;
  matches_won: number;
  matches_drawn: number;
  /** A **Provisional rating** (plan glicko-ratings D6); absent: false. */
  provisional: boolean;
}

export type ProfileResult =
  | { ok: true; profile: Profile }
  | { ok: false; expired: true }
  | { ok: false; expired: false; error: string };

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;
const isCount = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0;

/** A `GET /api/me` body; `null` if anything is missing or malformed (P1). */
export function parseProfile(body: unknown): Profile | null {
  if (!isObject(body)) return null;
  const { username, member_since, rating, matches_played, matches_won, matches_drawn, provisional = false } = body;
  const valid =
    typeof username === "string" &&
    typeof member_since === "string" &&
    !Number.isNaN(Date.parse(member_since)) &&
    typeof rating === "number" &&
    Number.isInteger(rating) &&
    isCount(matches_played) &&
    isCount(matches_won) &&
    isCount(matches_drawn) &&
    typeof provisional === "boolean";
  return valid ? { username, member_since, rating, matches_played, matches_won, matches_drawn, provisional } : null;
}

/** Fetch the logged-in player's profile; never throws. */
export async function fetchProfile(token: string, fetchImpl: typeof fetch = fetch): Promise<ProfileResult> {
  const failed = (error: string): ProfileResult => ({ ok: false, expired: false, error });
  let res: Response;
  try {
    res = await fetchImpl("/api/me", { headers: { authorization: `Bearer ${token}` } });
  } catch {
    return failed(tr().net.unreachable);
  }
  if (res.status === 401) return { ok: false, expired: true };
  if (res.status === 503) return failed(tr().net.profileDown);
  if (!res.ok) return failed(tr().net.generic);
  const profile = parseProfile(await res.json().catch(() => null));
  return profile ? { ok: true, profile } : failed(tr().net.generic);
}
