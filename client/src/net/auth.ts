// Account login over REST (plan accounts D1, D15). Pure apart from the
// injected `fetch`, so it is tested in node. The session token it returns is
// what `join` carries; it is a different thing from the rejoin token.
import type { AccountSummary } from "./protocol";

/** A logged-in session: the token for `join`, and the cached summary (D10). */
export interface Auth {
  token: string;
  account: AccountSummary;
}

export type AuthResult = { ok: true; auth: Auth } | { ok: false; error: string };

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;

function parseAccount(v: unknown): AccountSummary | null {
  if (!isObject(v)) return null;
  const { username, matches_played, matches_won, rating, provisional = false } = v;
  if (typeof username !== "string") return null;
  if (![matches_played, matches_won, rating].every((n) => typeof n === "number")) return null;
  // Older servers and caches have no `provisional`: settled (plan glicko-ratings D6).
  if (typeof provisional !== "boolean") return null;
  return {
    username,
    matches_played: matches_played as number,
    matches_won: matches_won as number,
    rating: rating as number,
    provisional,
  };
}

/** `{token, account}` from a signup/login response or the local cache; `null` if malformed (T1). */
export function parseAuth(v: unknown): Auth | null {
  if (!isObject(v) || typeof v.token !== "string") return null;
  const account = parseAccount(v.account);
  return account ? { token: v.token, account } : null;
}

/** The wait a 429's `Retry-After` names, in whole minutes rounded up, at least 1; null if unreadable. */
function waitMinutes(retryAfter: string | null): number | null {
  if (retryAfter === null || !/^\d+$/.test(retryAfter.trim())) return null;
  return Math.max(1, Math.ceil(Number(retryAfter) / 60));
}

/** What the player reads for a failed signup/login (T2; 429: plan auth-throttle D12). */
export function authErrorText(status: number, body: unknown, retryAfter: string | null = null): string {
  switch (status) {
    case 429: {
      const minutes = waitMinutes(retryAfter);
      return minutes === null
        ? "Too many attempts, try again later"
        : `Too many attempts, try again in ${minutes} min`;
    }
    case 400:
      return isObject(body) && typeof body.error === "string" ? body.error : "Something went wrong";
    case 401:
      return "Wrong username or password";
    case 409:
      return "Username is taken";
    case 503:
      return "Accounts are unavailable";
    default:
      return "Something went wrong";
  }
}

/** Sign up or log in; never throws. */
export async function authenticate(
  kind: "login" | "signup",
  username: string,
  password: string,
  fetchImpl: typeof fetch = fetch,
): Promise<AuthResult> {
  let res: Response;
  try {
    res = await fetchImpl(`/api/auth/${kind}`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ username, password }),
    });
  } catch {
    return { ok: false, error: "Can't reach the server" };
  }
  const body: unknown = await res.json().catch(() => null);
  if (!res.ok) return { ok: false, error: authErrorText(res.status, body, res.headers.get("retry-after")) };
  const auth = parseAuth(body);
  return auth ? { ok: true, auth } : { ok: false, error: "Something went wrong" };
}

/** Invalidate the token on the server; best effort, never throws (logout is idempotent, D1). */
export async function logout(token: string, fetchImpl: typeof fetch = fetch): Promise<void> {
  try {
    await fetchImpl("/api/auth/logout", { method: "POST", headers: { authorization: `Bearer ${token}` } });
  } catch {
    // The local cache is cleared either way; the token expires on its own.
  }
}
