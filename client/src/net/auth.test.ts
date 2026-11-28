import { describe, expect, test } from "vitest";
import { authenticate, authErrorText, logout, parseAuth } from "./auth";

const account = { username: "neo", matches_played: 3, matches_won: 2, rating: 1216, provisional: false };

/** A fetch that answers every request with `status` and `body`, recording the calls. */
function fakeFetch(status: number, body: unknown) {
  const calls: { url: string; init: RequestInit }[] = [];
  const impl = (async (url: string, init: RequestInit) => {
    calls.push({ url, init });
    return new Response(body === undefined ? null : JSON.stringify(body), { status });
  }) as unknown as typeof fetch;
  return { impl, calls };
}

describe("parseAuth (plan accounts T1)", () => {
  test("C2: provisional is read, defaults to settled, and must be a boolean (plan glicko-ratings D6)", () => {
    expect(parseAuth({ token: "t", account: { ...account, provisional: true } })?.account.provisional).toBe(true);
    const { provisional: _, ...older } = account;
    expect(parseAuth({ token: "t", account: older })?.account.provisional).toBe(false);
    expect(parseAuth({ token: "t", account: { ...account, provisional: "yes" } })).toBeNull();
  });

  test("a well-formed response parses", () => {
    expect(parseAuth({ token: "t", account })).toEqual({ token: "t", account });
  });

  test("missing fields or wrong types are rejected", () => {
    expect(parseAuth(null)).toBeNull();
    expect(parseAuth({ account })).toBeNull();
    expect(parseAuth({ token: 5, account })).toBeNull();
    expect(parseAuth({ token: "t" })).toBeNull();
    expect(parseAuth({ token: "t", account: { ...account, rating: "high" } })).toBeNull();
    expect(parseAuth({ token: "t", account: { ...account, username: undefined } })).toBeNull();
  });
});

describe("error text (plan accounts T2)", () => {
  test("each status maps to its message", () => {
    expect(authErrorText(400, { error: "password must be at least 8 characters" })).toBe(
      "password must be at least 8 characters",
    );
    expect(authErrorText(409, { error: "x" })).toBe("Username is taken");
    expect(authErrorText(401, { error: "x" })).toBe("Wrong username or password");
    expect(authErrorText(503, { error: "x" })).toBe("Accounts are unavailable");
    expect(authErrorText(500, null)).toBe("Something went wrong");
    expect(authErrorText(400, null)).toBe("Something went wrong");
  });

  test("too many attempts says how many minutes to wait (plan auth-throttle F1, F2)", () => {
    const body = { error: "too many attempts" };
    expect(authErrorText(429, body, "120")).toBe("Too many attempts, try again in 2 min");
    expect(authErrorText(429, body, "61")).toBe("Too many attempts, try again in 2 min");
    expect(authErrorText(429, body, "1")).toBe("Too many attempts, try again in 1 min");
    expect(authErrorText(429, body, "0")).toBe("Too many attempts, try again in 1 min");
    expect(authErrorText(429, body, null)).toBe("Too many attempts, try again later");
    expect(authErrorText(429, body, "soon")).toBe("Too many attempts, try again later");
    expect(authErrorText(429, body)).toBe("Too many attempts, try again later");
  });

  test("a network failure says the server can't be reached", async () => {
    const down = (async () => {
      throw new TypeError("fetch failed");
    }) as unknown as typeof fetch;
    expect(await authenticate("login", "neo", "password1", down)).toEqual({
      ok: false,
      error: "Can't reach the server",
    });
  });
});

describe("authenticate and logout", () => {
  test("login posts the credentials and returns the session", async () => {
    const { impl, calls } = fakeFetch(200, { token: "t", account });
    expect(await authenticate("login", "neo", "password1", impl)).toEqual({ ok: true, auth: { token: "t", account } });
    expect(calls[0].url).toBe("/api/auth/login");
    expect(calls[0].init.method).toBe("POST");
    expect(JSON.parse(calls[0].init.body as string)).toEqual({ username: "neo", password: "password1" });
  });

  test("signup goes to its own endpoint; an error status gives its text", async () => {
    const { impl, calls } = fakeFetch(409, { error: "username is taken" });
    expect(await authenticate("signup", "neo", "password1", impl)).toEqual({ ok: false, error: "Username is taken" });
    expect(calls[0].url).toBe("/api/auth/signup");
  });

  test("a 429 passes its Retry-After through (plan auth-throttle F3)", async () => {
    const impl = (async () =>
      new Response(JSON.stringify({ error: "too many attempts" }), {
        status: 429,
        headers: { "retry-after": "840" },
      })) as unknown as typeof fetch;
    expect(await authenticate("signup", "neo", "password1", impl)).toEqual({
      ok: false,
      error: "Too many attempts, try again in 14 min",
    });
  });

  test("a 2xx with a malformed body is an error, not a session", async () => {
    const { impl } = fakeFetch(200, { token: "t" });
    expect((await authenticate("login", "neo", "password1", impl)).ok).toBe(false);
  });

  test("logout sends the token as a bearer header and never throws", async () => {
    const { impl, calls } = fakeFetch(204, undefined);
    await logout("t", impl);
    expect(calls[0].url).toBe("/api/auth/logout");
    expect(new Headers(calls[0].init.headers).get("authorization")).toBe("Bearer t");
    const down = (async () => {
      throw new TypeError("fetch failed");
    }) as unknown as typeof fetch;
    await expect(logout("t", down)).resolves.toBeUndefined();
  });
});
