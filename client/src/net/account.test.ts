import { describe, expect, test } from "vitest";
import { changePassword, deleteAccount, logoutAll } from "./account";

/** A fetch answering with `status`, recording the calls. */
function fakeFetch(status: number, body: string | null = null) {
  const calls: { url: string; init: RequestInit }[] = [];
  const impl = (async (url: string, init: RequestInit) => {
    calls.push({ url, init });
    return new Response(status === 204 ? null : body, { status });
  }) as unknown as typeof fetch;
  return { impl, calls };
}
const offline = (async () => {
  throw new TypeError("fetch failed");
}) as unknown as typeof fetch;
const error = (text: string) => ({ ok: false, expired: false, error: text });

describe("account actions over REST (plan account-settings C1, D11)", () => {
  test("each call hits its route with the token and its JSON body", async () => {
    const pw = fakeFetch(204);
    expect(await changePassword("tok", "old-pass1", "new-pass1", pw.impl)).toEqual({ ok: true });
    const all = fakeFetch(204);
    expect(await logoutAll("tok", all.impl)).toEqual({ ok: true });
    const del = fakeFetch(204);
    expect(await deleteAccount("tok", "old-pass1", del.impl)).toEqual({ ok: true });
    const seen = [pw, all, del].map(({ calls: [c] }) => [c.url, c.init.method, new Headers(c.init.headers).get("authorization"), new Headers(c.init.headers).get("content-type"), c.init.body ?? null]);
    expect(seen).toEqual([
      ["/api/me/password", "POST", "Bearer tok", "application/json", JSON.stringify({ current: "old-pass1", new: "new-pass1" })],
      ["/api/me/logout-all", "POST", "Bearer tok", null, null],
      ["/api/me", "DELETE", "Bearer tok", "application/json", JSON.stringify({ password: "old-pass1" })],
    ]);
  });

  test("errors map to what the player reads", async () => {
    const calls = [
      (f: typeof fetch) => changePassword("tok", "a", "b", f),
      (f: typeof fetch) => logoutAll("tok", f),
      (f: typeof fetch) => deleteAccount("tok", "a", f),
    ];
    for (const call of calls) {
      expect(await call(fakeFetch(401).impl)).toEqual({ ok: false, expired: true });
      expect(await call(fakeFetch(403).impl)).toEqual(error("Wrong password"));
      expect(await call(fakeFetch(503).impl)).toEqual(error("Accounts are unavailable"));
      expect(await call(fakeFetch(418).impl)).toEqual(error("Something went wrong"));
      expect(await call(offline)).toEqual(error("Can't reach the server"));
    }
    expect(await changePassword("tok", "a", "b", fakeFetch(500).impl)).toEqual(error("Password changed, but other devices could not be logged out"));
    expect(await logoutAll("tok", fakeFetch(500).impl)).toEqual(error("Something went wrong"));
    // A 400 is the new password's length only on the password route (the client sends well-formed bodies).
    expect(await changePassword("tok", "a", "b", fakeFetch(400).impl)).toEqual(error("Password must be 8-128 characters"));
    expect(await deleteAccount("tok", "a", fakeFetch(400).impl)).toEqual(error("Something went wrong"));
  });
});
