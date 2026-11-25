import { describe, expect, test } from "vitest";
import { fetchLeaderboard, parseLeaderboard, type Leaderboard } from "./leaderboard";

const alice = { rank: 1, username: "alice", rating: 1500, matches_played: 10, matches_won: 7 };
const bob = { rank: 2, username: "bob", rating: 1300, matches_played: 5, matches_won: 1 };
const board: Leaderboard = { entries: [alice, bob], you: null };

function fakeFetch(status: number, body: string | null) {
  const calls: { url: string; init: RequestInit }[] = [];
  const impl = (async (url: string, init: RequestInit) => {
    calls.push({ url, init });
    return new Response(body, { status });
  }) as unknown as typeof fetch;
  return { impl, calls };
}

describe("parseLeaderboard (plan leaderboard N1)", () => {
  test("good bodies parse, with you null, ranked or provisional", () => {
    expect(parseLeaderboard(board)).toEqual(board);
    const ranked = { entries: [alice], you: bob };
    expect(parseLeaderboard(ranked)).toEqual(ranked);
    const provisional = { entries: [], you: { ...bob, rank: null } };
    expect(parseLeaderboard(provisional)).toEqual(provisional);
  });

  test("anything malformed is rejected", () => {
    const bad: unknown[] = [
      null,
      { entries: [alice] },
      { entries: "x", you: null },
      { entries: [{ ...alice, rank: 0 }], you: null },
      { entries: [{ ...alice, rank: 1.5 }], you: null },
      { entries: [{ ...alice, rank: null }], you: null },
      { entries: [{ ...alice, matches_won: -1 }], you: null },
      { entries: [{ ...alice, rating: 1500.5 }], you: null },
      { entries: [{ ...alice, username: 3 }], you: null },
      { entries: [alice], you: { ...bob, rank: 0 } },
      { entries: [alice], you: "bob" },
    ];
    for (const b of bad) expect(parseLeaderboard(b), JSON.stringify(b)).toBeNull();
  });
});

describe("fetchLeaderboard (N1)", () => {
  test("a guest sends no authorization; a login sends its token", async () => {
    const guest = fakeFetch(200, JSON.stringify(board));
    expect(await fetchLeaderboard(null, guest.impl)).toEqual({ ok: true, board });
    expect(guest.calls[0].url).toBe("/api/leaderboard");
    expect(new Headers(guest.calls[0].init.headers).get("authorization")).toBeNull();
    const account = fakeFetch(200, JSON.stringify(board));
    await fetchLeaderboard("tok", account.impl);
    expect(new Headers(account.calls[0].init.headers).get("authorization")).toBe("Bearer tok");
  });

  test("errors map to what the player reads", async () => {
    const error = (text: string) => ({ ok: false, error: text });
    expect(await fetchLeaderboard(null, fakeFetch(503, null).impl)).toEqual(error("Leaderboard is unavailable"));
    expect(await fetchLeaderboard(null, fakeFetch(500, null).impl)).toEqual(error("Something went wrong"));
    expect(await fetchLeaderboard(null, fakeFetch(400, null).impl)).toEqual(error("Something went wrong"));
    expect(await fetchLeaderboard(null, fakeFetch(200, "nope").impl)).toEqual(error("Something went wrong"));
    const offline = (async () => {
      throw new TypeError("fetch failed");
    }) as unknown as typeof fetch;
    expect(await fetchLeaderboard(null, offline)).toEqual(error("Can't reach the server"));
  });
});
