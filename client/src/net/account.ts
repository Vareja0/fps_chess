// Account settings over REST (plan account-settings D11): change the
// password, **Log out everywhere**, **Account deletion**. Pure apart from the
// injected `fetch`, so tested in node, like `auth.ts`.
import { tr } from "../i18n/i18n";

export type AccountActionResult = { ok: true } | { ok: false; expired: true } | { ok: false; expired: false; error: string };

/** `POST /api/me/password`; the other devices are logged out (D3). */
export function changePassword(token: string, current: string, next: string, fetchImpl: typeof fetch = fetch): Promise<AccountActionResult> {
  return send("/api/me/password", "POST", token, { current, new: next }, fetchImpl, {
    400: tr().net.passwordLength,
    500: tr().net.othersNotLoggedOut,
  });
}

/** `POST /api/me/logout-all`: every session token of the account (D5). */
export function logoutAll(token: string, fetchImpl: typeof fetch = fetch): Promise<AccountActionResult> {
  return send("/api/me/logout-all", "POST", token, null, fetchImpl);
}

/** `DELETE /api/me` (D6). */
export function deleteAccount(token: string, password: string, fetchImpl: typeof fetch = fetch): Promise<AccountActionResult> {
  return send("/api/me", "DELETE", token, { password }, fetchImpl);
}

/** One account call; never throws. `routeErrors` are texts only this route gives a status. */
async function send(
  url: string,
  method: string,
  token: string,
  body: object | null,
  fetchImpl: typeof fetch,
  routeErrors: Partial<Record<number, string>> = {},
): Promise<AccountActionResult> {
  const failed = (error: string): AccountActionResult => ({ ok: false, expired: false, error });
  const headers: Record<string, string> = { authorization: `Bearer ${token}` };
  if (body) headers["content-type"] = "application/json";
  let res: Response;
  try {
    res = await fetchImpl(url, { method, headers, ...(body ? { body: JSON.stringify(body) } : {}) });
  } catch {
    return failed(tr().net.unreachable);
  }
  if (res.ok) return { ok: true };
  const routeError = routeErrors[res.status];
  if (routeError) return failed(routeError);
  switch (res.status) {
    case 401:
      return { ok: false, expired: true };
    case 403:
      return failed(tr().net.wrongPassword);
    case 503:
      return failed(tr().net.accountsDown);
    default:
      return failed(tr().net.generic);
  }
}
