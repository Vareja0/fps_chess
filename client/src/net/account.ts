// Account settings over REST (plan account-settings D11): change the
// password, **Log out everywhere**, **Account deletion**. Pure apart from the
// injected `fetch`, so tested in node, like `auth.ts`.

export type AccountActionResult = { ok: true } | { ok: false; expired: true } | { ok: false; expired: false; error: string };

/** `POST /api/me/password`; the other devices are logged out (D3). */
export function changePassword(token: string, current: string, next: string, fetchImpl: typeof fetch = fetch): Promise<AccountActionResult> {
  return send("/api/me/password", "POST", token, { current, new: next }, fetchImpl, "Password changed, but other devices could not be logged out");
}

/** `POST /api/me/logout-all`: every session token of the account (D5). */
export function logoutAll(token: string, fetchImpl: typeof fetch = fetch): Promise<AccountActionResult> {
  return send("/api/me/logout-all", "POST", token, null, fetchImpl);
}

/** `DELETE /api/me` (D6). */
export function deleteAccount(token: string, password: string, fetchImpl: typeof fetch = fetch): Promise<AccountActionResult> {
  return send("/api/me", "DELETE", token, { password }, fetchImpl);
}

/** One account call; never throws. `serverError` is a 500's text where the route has one. */
async function send(
  url: string,
  method: string,
  token: string,
  body: object | null,
  fetchImpl: typeof fetch,
  serverError = "Something went wrong",
): Promise<AccountActionResult> {
  const failed = (error: string): AccountActionResult => ({ ok: false, expired: false, error });
  const headers: Record<string, string> = { authorization: `Bearer ${token}` };
  if (body) headers["content-type"] = "application/json";
  let res: Response;
  try {
    res = await fetchImpl(url, { method, headers, ...(body ? { body: JSON.stringify(body) } : {}) });
  } catch {
    return failed("Can't reach the server");
  }
  if (res.ok) return { ok: true };
  switch (res.status) {
    case 401:
      return { ok: false, expired: true };
    case 403:
      return failed("Wrong password");
    // The client only sends well-formed bodies: a 400 is the new password's length (D12).
    case 400:
      return failed("Password must be 8-128 characters");
    case 500:
      return failed(serverError);
    case 503:
      return failed("Accounts are unavailable");
    default:
      return failed("Something went wrong");
  }
}
