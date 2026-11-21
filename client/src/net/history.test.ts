import { describe, expect, test } from "vitest";
import { fetchHistory, parseHistory, type HistoryEntry } from "./history";

const entry: HistoryEntry = {
  id: "00000000-0000-0000-0000-000000000009",
  color: "white",
  opponent: { name: "trinity", account: true },
  result: "win",
  reason: "checkmate",
  rating_before: 1200,
  rating_after: 1216,
  started_at: "2026-11-21T14:00:00Z",
  finished_at: "2026-11-21T14:30:05Z",
  time_control: "3+2",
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

describe("parseHistory (plan history-screen N1)", () => {
  test("well-formed bodies parse", () => {
    expect(parseHistory({ matches: [entry] })).toEqual([entry]);
    expect(parseHistory({ matches: [] })).toEqual([]);
  });

  test("a body without a matches array is rejected", () => {
    expect(parseHistory(null)).toBeNull();
    expect(parseHistory({})).toBeNull();
    expect(parseHistory({ matches: "x" })).toBeNull();
  });

  test("any malformed field rejects the whole body", () => {
    const bad: unknown[] = [
      { ...entry, result: "won" },
      { ...entry, opponent: { account: true } },
      { ...entry, rating_before: "1200" },
      { ...entry, finished_at: 5 },
      { ...entry, reason: "nope" },
      { ...entry, color: "red" },
      { ...entry, finished_at: "not a date" },
      { ...entry, started_at: "not a date" },
      { ...entry, opponent: { name: "trinity", account: "yes" } },
      { ...entry, id: 9 },
      { ...entry, time_control: 3 },
      { ...entry, time_control: undefined },
      null,
    ];
    for (const b of bad) expect(parseHistory({ matches: [entry, b] }), JSON.stringify(b)).toBeNull();
  });

  test("any time control text is kept, a preset or not (plan time-controls D14)", () => {
    const old = { ...entry, time_control: "9+9" };
    expect(parseHistory({ matches: [entry, old] })?.map((e) => e.time_control)).toEqual(["3+2", "9+9"]);
  });

  test("ratings may be null, together or alone", () => {
    const none = { ...entry, rating_before: null, rating_after: null };
    const half = { ...entry, rating_before: null };
    expect(parseHistory({ matches: [none, half] })).toEqual([none, half]);
  });
});

describe("fetchHistory (plan history-screen N2)", () => {
  test("asks for the default page with the session token", async () => {
    const { impl, calls } = fakeFetch(200, JSON.stringify({ matches: [entry] }));
    expect(await fetchHistory("tok", impl)).toEqual({ ok: true, matches: [entry] });
    expect(calls).toHaveLength(1);
    expect(calls[0].url).toBe("/api/me/matches");
    expect(calls[0].init.method ?? "GET").toBe("GET");
    expect(new Headers(calls[0].init.headers).get("authorization")).toBe("Bearer tok");
  });

  test("asks for at most `limit` matches when given one (plan player-hub P2)", async () => {
    const { impl, calls } = fakeFetch(200, JSON.stringify({ matches: [] }));
    await fetchHistory("tok", impl, 5);
    expect(calls[0].url).toBe("/api/me/matches?limit=5");
  });

  test("401 is an expired login, whatever the body", async () => {
    for (const body of [null, "not json", JSON.stringify({ error: "not logged in" })]) {
      expect(await fetchHistory("tok", fakeFetch(401, body).impl)).toEqual({ ok: false, expired: true });
    }
  });

  test("errors map to what the player reads", async () => {
    const error = (text: string) => ({ ok: false, expired: false, error: text });
    expect(await fetchHistory("tok", fakeFetch(503, null).impl)).toEqual(error("Match history is unavailable"));
    expect(await fetchHistory("tok", fakeFetch(500, null).impl)).toEqual(error("Something went wrong"));
    expect(await fetchHistory("tok", fakeFetch(200, "not json").impl)).toEqual(error("Something went wrong"));
    expect(await fetchHistory("tok", fakeFetch(200, JSON.stringify({ matches: [{}] })).impl)).toEqual(
      error("Something went wrong"),
    );
    const offline = (async () => {
      throw new TypeError("fetch failed");
    }) as unknown as typeof fetch;
    expect(await fetchHistory("tok", offline)).toEqual(error("Can't reach the server"));
  });
});
