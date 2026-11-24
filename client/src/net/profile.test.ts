import { describe, expect, test } from "vitest";
import { fetchProfile, parseProfile, type Profile } from "./profile";

const neo: Profile = {
  username: "Neo",
  member_since: "2026-11-21T10:00:00Z",
  rating: 1250,
  matches_played: 19,
  matches_won: 12,
  matches_drawn: 2,
  provisional: false,
};

/** A fetch answering every request with `status` and a raw `body`, recording the calls. */
function fakeFetch(status: number, body: string | null) {
  const calls: { url: string; init: RequestInit }[] = [];
  const impl = (async (url: string, init: RequestInit) => {
    calls.push({ url, init });
    return new Response(body, { status });
  }) as unknown as typeof fetch;
  return { impl, calls };
}

describe("parseProfile (plan player-hub P1)", () => {
  test("the documented shape parses", () => {
    expect(parseProfile({ ...neo })).toEqual(neo);
    // C2 (plan glicko-ratings D6): read, settled when absent, a boolean only.
    expect(parseProfile({ ...neo, provisional: true })?.provisional).toBe(true);
    const { provisional: _, ...older } = neo;
    expect(parseProfile(older)?.provisional).toBe(false);
    expect(parseProfile({ ...neo, provisional: 1 })).toBeNull();
  });

  test("a missing, mistyped or impossible field is rejected", () => {
    for (const spoil of [
      { username: undefined },
      { username: 7 },
      { member_since: "yesterday-ish" },
      { member_since: null },
      { rating: "1250" },
      { matches_played: -1 },
      { matches_won: 1.5 },
      { matches_drawn: undefined },
    ]) {
      expect(parseProfile({ ...neo, ...spoil }), JSON.stringify(spoil)).toBeNull();
    }
    expect(parseProfile(null)).toBeNull();
  });
});

describe("fetchProfile (plan player-hub P1)", () => {
  test("asks /api/me with the session token", async () => {
    const { impl, calls } = fakeFetch(200, JSON.stringify(neo));
    expect(await fetchProfile("tok", impl)).toEqual({ ok: true, profile: neo });
    expect(calls[0].url).toBe("/api/me");
    expect(new Headers(calls[0].init.headers).get("authorization")).toBe("Bearer tok");
  });

  test("401 is an expired login, errors map to what the player reads", async () => {
    expect(await fetchProfile("tok", fakeFetch(401, null).impl)).toEqual({ ok: false, expired: true });
    const error = (text: string) => ({ ok: false, expired: false, error: text });
    expect(await fetchProfile("tok", fakeFetch(503, null).impl)).toEqual(error("Your profile is unavailable"));
    expect(await fetchProfile("tok", fakeFetch(500, null).impl)).toEqual(error("Something went wrong"));
    expect(await fetchProfile("tok", fakeFetch(200, "not json").impl)).toEqual(error("Something went wrong"));
    expect(await fetchProfile("tok", fakeFetch(200, "{}").impl)).toEqual(error("Something went wrong"));
    const offline = (async () => {
      throw new TypeError("fetch failed");
    }) as unknown as typeof fetch;
    expect(await fetchProfile("tok", offline)).toEqual(error("Can't reach the server"));
  });
});
