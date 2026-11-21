import { describe, expect, test } from "vitest";
import { fetchHistory, historyAction, parseHistory, type HistoryEntry, type HistoryResult } from "./history";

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
      null,
    ];
    for (const b of bad) expect(parseHistory({ matches: [entry, b] }), JSON.stringify(b)).toBeNull();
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

describe("historyAction (plan history-screen G1)", () => {
  const ok: HistoryResult = { ok: true, matches: [] };
  const error: HistoryResult = { ok: false, expired: false, error: "x" };
  const expired: HistoryResult = { ok: false, expired: true };
  const request = { seq: 2, token: "a" };
  const current = { latestSeq: 2, token: "a" as string | null, historyVisible: true };

  test("the latest answer on a visible screen renders, or logs out to the menu", () => {
    expect(historyAction(ok, request, current)).toBe("render");
    expect(historyAction(error, request, current)).toBe("render");
    expect(historyAction(expired, request, current)).toBe("logout-and-menu");
  });

  test("a superseded or hidden answer is ignored, but an expiry still logs out", () => {
    for (const now of [
      { ...current, latestSeq: 3 },
      { ...current, historyVisible: false },
    ]) {
      expect(historyAction(ok, request, now)).toBe("ignore");
      expect(historyAction(error, request, now)).toBe("ignore");
      expect(historyAction(expired, request, now)).toBe("logout");
    }
  });

  test("an expiry never logs out a newer login, or nobody", () => {
    expect(historyAction(expired, request, { ...current, token: "b" })).toBe("ignore");
    expect(historyAction(expired, request, { ...current, token: null })).toBe("ignore");
    expect(historyAction(ok, request, { ...current, token: "b" })).toBe("render");
    expect(historyAction(ok, request, { ...current, token: "b", latestSeq: 3 })).toBe("ignore");
  });
});
