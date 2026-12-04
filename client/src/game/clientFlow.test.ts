import { en } from "../i18n/en";
import { describe, expect, test } from "vitest";
import { ClientFlow, rematchControls, type AccountAction, type Command, type FetchRequest, type FlowEvent, type Stored } from "./clientFlow";
import type { Auth } from "../net/auth";
import type { AccountActionResult } from "../net/account";
import type { Board } from "../net/protocol";

// Plan client-flow: every behaviour through dispatch / view.

const NEO: Auth = { token: "tok-neo", account: { username: "neo", matches_played: 3, matches_won: 2, rating: 1216, provisional: false } };
const NONE: Stored = { name: null, timeControl: null, auth: null, rejoinToken: null };

function flow(stored: Partial<Stored> = {}): ClientFlow {
  return new ClientFlow({ ...NONE, ...stored }, () => "player-7");
}

/** Dispatch each event at `now`; all commands, in order. */
function run(f: ClientFlow, now: number, ...events: FlowEvent[]): Command[] {
  return events.flatMap((e) => f.dispatch(e, now));
}

const types = (cmds: Command[]) => cmds.map((c) => c.type);

describe("boot and stored choices (F1–F4)", () => {
  test("F1 nothing stored: guest menu with a suggested name and the default control", () => {
    const f = flow();
    expect(run(f, 0, { type: "boot" })).toEqual([]);
    const v = f.view();
    expect([v.stage, v.screen, v.account, v.prefill, v.timeControl]).toEqual(["menu", "menu", null, "player-7", "10+0"]);
  });

  test("F2 stored values are kept only if valid", () => {
    const bad = flow({ name: "a<b>", timeControl: "4+0" });
    run(bad, 0, { type: "boot" });
    expect([bad.view().prefill, bad.view().timeControl]).toEqual(["player-7", "10+0"]);
    const good = flow({ name: "trinity", timeControl: "3+2" });
    run(good, 0, { type: "boot" });
    expect([good.view().prefill, good.view().timeControl]).toEqual(["trinity", "3+2"]);
  });

  test("F3 a stored login opens Home with its two fetches on one seq", () => {
    const f = flow({ auth: NEO });
    const cmds = run(f, 0, { type: "boot" });
    expect(cmds).toEqual([
      { type: "fetch", request: { page: "menu", half: "stats", what: "profile", token: "tok-neo", seq: 1 } },
      { type: "fetch", request: { page: "menu", half: "recent", what: "history", limit: 5, token: "tok-neo", seq: 1 } },
    ]);
    expect(f.view().account).toEqual(NEO.account);
    expect(f.view().home.stats).toEqual({ state: "loading" });
  });

  test("F4 a stored rejoin token goes straight to rejoining, no Home fetches", () => {
    const f = flow({ auth: NEO, rejoinToken: "rj" });
    expect(run(f, 100, { type: "boot" })).toEqual([{ type: "startTimer", id: "rejoin", at: 1100 }]);
    expect([f.view().stage, f.view().screen]).toEqual(["rejoining", "rejoining"]);
    expect(run(f, 200, { type: "socketOpen" })).toEqual([{ type: "send", msg: { type: "rejoin", token: "rj" } }]);
  });
});

/** A booted flow (no stored rejoin token). */
function booted(stored: Partial<Stored> = {}, open = false): ClientFlow {
  const f = flow(stored);
  run(f, 0, { type: "boot" });
  if (open) run(f, 0, { type: "socketOpen" });
  return f;
}

describe("queue (F5–F9)", () => {
  test("F5 a guest's Play with the socket down reconnects, then joins once on open", () => {
    const f = booted();
    expect(run(f, 50, { type: "play", name: "neo" })).toEqual([
      { type: "persist", key: "name", value: "neo" },
      { type: "reconnect" },
    ]);
    const v = f.view();
    expect([v.stage, v.screen, v.searching, v.queuedAt]).toEqual(["queued", "matchmaking", "Rapid 10 + 0", 50]);
    expect(run(f, 60, { type: "socketOpen" })).toEqual([
      { type: "send", msg: { type: "join", name: "neo", time_control: "10+0" } },
    ]);
    expect(run(f, 70, { type: "socketOpen" })).toEqual([]);
  });

  test("F6 logged in with the socket open: join with the token, no name stored", () => {
    const f = booted({ auth: NEO }, true);
    expect(run(f, 0, { type: "play", name: "" })).toEqual([
      { type: "send", msg: { type: "join", name: "", token: "tok-neo", time_control: "10+0" } },
    ]);
  });

  test("F7 a picked control is stored and sent", () => {
    const f = booted({}, true);
    expect(run(f, 0, { type: "timeControl", id: "3+2" })).toEqual([{ type: "persist", key: "timeControl", value: "3+2" }]);
    expect(f.view().timeControl).toBe("3+2");
    expect(run(f, 0, { type: "play", name: "player-7" })).toEqual([
      { type: "send", msg: { type: "join", name: "player-7", time_control: "3+2" } },
    ]);
  });

  test("F8 cancel leaves the queue only if the join was sent", () => {
    const sent = booted({}, true);
    run(sent, 0, { type: "play", name: "player-7" });
    expect(run(sent, 0, { type: "cancel" })).toEqual([{ type: "send", msg: { type: "leave_queue" } }]);
    expect(sent.view().screen).toBe("menu");
    const waiting = booted();
    run(waiting, 0, { type: "play", name: "player-7" });
    expect(run(waiting, 0, { type: "cancel" })).toEqual([]);
    expect(run(waiting, 0, { type: "socketOpen" })).toEqual([]);
  });

  test("F9 the socket dropping while queued: menu with Connection lost, no join later", () => {
    const f = booted({}, true);
    run(f, 0, { type: "play", name: "player-7" });
    const entry = f.view().menuEntry;
    expect(run(f, 0, { type: "socketClosed" })).toEqual([]);
    expect([f.view().stage, f.view().note, f.view().menuEntry]).toEqual(["menu", "Connection lost", entry + 1]);
    expect(run(f, 0, { type: "socketOpen" })).toEqual([]);
  });
});

const login = (kind: "login" | "signup" = "login"): FlowEvent => ({ type: "auth", kind, username: "neo", password: "pw" });
const loggedIn: FlowEvent = { type: "authAnswered", result: { ok: true, auth: NEO } };
const persistedAuth = (cmds: Command[]) =>
  cmds.filter((c) => c.type === "persist" && c.key === "auth").map((c) => (c as { value: string | null }).value);

describe("login (F10–F12)", () => {
  test("F10 a login asks, then stores the session and opens Home; an error shows and stays guest", () => {
    const f = booted();
    expect(run(f, 0, login())).toEqual([{ type: "authenticate", kind: "login", username: "neo", password: "pw" }]);
    expect(f.view().login.busy).toBe(true);
    const cmds = run(f, 0, loggedIn);
    expect(persistedAuth(cmds)).toEqual([JSON.stringify(NEO)]);
    expect(types(cmds)).toEqual(["persist", "fetch", "fetch"]);
    expect([f.view().account, f.view().screen, f.view().login.busy]).toEqual([NEO.account, "menu", false]);

    const g = booted();
    run(g, 0, login());
    expect(run(g, 0, { type: "authAnswered", result: { ok: false, error: "Wrong password" } })).toEqual([]);
    expect([g.view().login.error, g.view().login.busy, g.view().account]).toEqual(["Wrong password", false, null]);
  });

  test("F10b a login answered after queueing logs in but leaves the screen; a second login while busy does nothing", () => {
    const f = booted({}, true);
    run(f, 0, login());
    expect(run(f, 0, login())).toEqual([]);
    run(f, 0, { type: "play", name: "player-7" });
    const cmds = run(f, 0, loggedIn);
    expect(types(cmds)).toEqual(["persist"]);
    expect([f.view().account, f.view().screen]).toEqual([NEO.account, "matchmaking"]);
  });

  test("F10c a login answered on How to play goes Home; menu-only events outside the menu are ignored", () => {
    const f = booted();
    run(f, 0, { type: "openPage", page: "howto" }, login());
    expect(types(run(f, 0, loggedIn))).toEqual(["persist", "fetch", "fetch"]);
    expect(f.view().screen).toBe("menu");

    const q = booted({}, true);
    run(q, 0, { type: "play", name: "player-7" });
    expect(run(q, 0, { type: "play", name: "x" }, { type: "logout" }, { type: "openPage", page: "history" })).toEqual([]);
  });

  test("F11 logout tells the server, forgets the session and shows the guest menu", () => {
    const f = booted({ auth: NEO });
    const entry = f.view().menuEntry;
    expect(run(f, 0, { type: "logout" })).toEqual([
      { type: "logoutRequest", token: "tok-neo" },
      { type: "persist", key: "auth", value: null },
    ]);
    expect([f.view().account, f.view().screen, f.view().menuEntry]).toEqual([null, "menu", entry + 1]);
  });

  test("F12 auth_failed while queued: logged out, guest menu with the note, no join later", () => {
    const f = booted({ auth: NEO });
    run(f, 0, { type: "play", name: "" });
    expect(run(f, 0, { type: "authFailed" })).toEqual([{ type: "persist", key: "auth", value: null }]);
    expect([f.view().stage, f.view().account, f.view().note]).toEqual(["menu", null, "Login expired — play as guest"]);
    expect(run(f, 0, { type: "socketOpen" })).toEqual([]);
  });
});

const ENTRY = {
  id: "1",
  color: "white" as const,
  opponent: { name: "trinity", account: true },
  result: "win" as const,
  reason: "checkmate" as const,
  rating_before: 1200,
  rating_after: 1216,
  started_at: "2026-11-21T14:00:00Z",
  finished_at: "2026-11-21T14:30:05Z",
  time_control: "10+0",
};
const PROFILE = { ...NEO.account, member_since: "2026-11-01T00:00:00Z", matches_drawn: 0 };
const EXPIRED = { ok: false, expired: true } as const;

/** The fetch requests among `cmds`. */
const fetches = (cmds: Command[]) =>
  cmds.flatMap((c) => (c.type === "fetch" ? [c.request] : []));

describe("hub pages and late answers (F13–F18b)", () => {
  test("F13 History loads, then shows its list or its error", () => {
    const f = booted({ auth: NEO });
    const [req] = fetches(run(f, 0, { type: "openPage", page: "history" }));
    expect(req).toEqual({ page: "history", half: "list", what: "history", token: "tok-neo", seq: 1 });
    expect([f.view().screen, f.view().history]).toEqual(["history", { state: "loading" }]);
    run(f, 0, { type: "answered", request: req, result: { ok: true, matches: [ENTRY] } });
    expect(f.view().history).toEqual({ state: "ok", value: [ENTRY] });
    const [again] = fetches(run(f, 0, { type: "openPage", page: "history" }));
    run(f, 0, { type: "answered", request: again, result: { ok: false, expired: false, error: "down" } });
    expect(f.view().history).toEqual({ state: "error", text: "down" });
  });

  test("F14 Profile asks for the profile and 50 matches on one seq", () => {
    const f = booted({ auth: NEO });
    const [profile, graph] = fetches(run(f, 0, { type: "openPage", page: "profile" }));
    expect([profile.half, profile.what, graph.half, graph.what, "limit" in graph && graph.limit, profile.seq === graph.seq]).toEqual([
      "profile", "profile", "graph", "history", 50, true,
    ]);
    run(f, 0, { type: "answered", request: graph, result: { ok: true, matches: [ENTRY] } });
    expect(f.view().profile).toEqual({ profile: { state: "loading" }, graph: { state: "ok", value: [ENTRY] } });
  });

  test("F14b reopening a page shows it loading again", () => {
    const f = booted({ auth: NEO });
    const [req] = fetches(run(f, 0, { type: "openPage", page: "history" }));
    run(f, 0, { type: "answered", request: req, result: { ok: true, matches: [] } });
    run(f, 0, { type: "openPage", page: "menu" }, { type: "openPage", page: "history" });
    expect(f.view().history).toEqual({ state: "loading" });
  });

  test("F15 superseded, hidden or other-login answers are ignored, even a 401", () => {
    const f = booted({ auth: NEO });
    const [old] = fetches(run(f, 0, { type: "openPage", page: "history" }));
    run(f, 0, { type: "openPage", page: "history" });
    expect(run(f, 0, { type: "answered", request: old, result: { ok: true, matches: [ENTRY] } })).toEqual([]);
    expect(f.view().history).toEqual({ state: "loading" });

    const [hidden] = fetches(run(f, 0, { type: "openPage", page: "history" }));
    run(f, 0, { type: "openPage", page: "settings" });
    expect(run(f, 0, { type: "answered", request: hidden, result: { ok: true, matches: [ENTRY] } })).toEqual([]);

    const [other] = fetches(run(f, 0, { type: "openPage", page: "menu" }));
    expect(run(f, 0, { type: "answered", request: { ...other, token: "tok-old" }, result: EXPIRED })).toEqual([]);
    expect(f.view().account).toEqual(NEO.account);
  });

  test("F16 a current 401: logged out, guest menu with the note", () => {
    const f = booted({ auth: NEO });
    const [req] = fetches(run(f, 0, { type: "openPage", page: "history" }));
    expect(run(f, 0, { type: "answered", request: req, result: EXPIRED })).toEqual([
      { type: "persist", key: "auth", value: null },
    ]);
    expect([f.view().screen, f.view().account, f.view().note]).toEqual(["menu", null, "Login expired — play as guest"]);
  });

  test("F17 a stale 401 depends on where the player went", () => {
    // Queued with the join sent: leave the queue, guest menu.
    const sent = booted({ auth: NEO }, true);
    const [a] = fetches(run(sent, 0, { type: "openPage", page: "history" }));
    run(sent, 0, { type: "openPage", page: "menu" }, { type: "play", name: "" });
    expect(run(sent, 0, { type: "answered", request: a, result: EXPIRED })).toEqual([
      { type: "persist", key: "auth", value: null },
      { type: "send", msg: { type: "leave_queue" } },
    ]);
    expect([sent.view().stage, sent.view().note]).toEqual(["menu", "Login expired — play as guest"]);

    // Queued with the join waiting: never sent as a guest.
    const waiting = booted({ auth: NEO });
    const [b] = fetches(run(waiting, 0, { type: "openPage", page: "history" }));
    run(waiting, 0, { type: "openPage", page: "menu" }, { type: "play", name: "" });
    run(waiting, 0, { type: "answered", request: b, result: EXPIRED });
    expect(run(waiting, 0, { type: "socketOpen" })).toEqual([]);
    expect(waiting.view().stage).toBe("menu");

    // On Settings: only the logout.
    const settings = booted({ auth: NEO });
    const [c] = fetches(run(settings, 0, { type: "openPage", page: "history" }));
    run(settings, 0, { type: "openPage", page: "settings" });
    expect(run(settings, 0, { type: "answered", request: c, result: EXPIRED })).toEqual([
      { type: "persist", key: "auth", value: null },
    ]);
    expect(settings.view().screen).toBe("settings");

    // History's 401 after going back to Home: guest menu with the note.
    const home = booted({ auth: NEO });
    const [d] = fetches(run(home, 0, { type: "openPage", page: "history" }));
    run(home, 0, { type: "openPage", page: "menu" });
    run(home, 0, { type: "answered", request: d, result: EXPIRED });
    expect([home.view().account, home.view().note]).toEqual([null, "Login expired — play as guest"]);
  });

  test("F18 a fresh profile refreshes the cached summary only when it changed", () => {
    const f = booted({ auth: NEO });
    const [stats] = fetches(run(f, 0, { type: "openPage", page: "menu" }));
    expect(run(f, 0, { type: "answered", request: stats, result: { ok: true, profile: PROFILE } })).toEqual([]);
    expect(f.view().home.stats).toEqual({ state: "ok", value: PROFILE });
    const [again] = fetches(run(f, 0, { type: "openPage", page: "menu" }));
    const cmds = run(f, 0, { type: "answered", request: again, result: { ok: true, profile: { ...PROFILE, rating: 1230 } } });
    expect(persistedAuth(cmds).map((v) => JSON.parse(v!))).toEqual([{ token: "tok-neo", account: { ...NEO.account, rating: 1230 } }]);
    expect(f.view().account?.rating).toBe(1230);
  });

  test("C4: a fresh profile's provisional flag refreshes the cached summary (plan glicko-ratings D6)", () => {
    const f = booted({ auth: { ...NEO, account: { ...NEO.account, provisional: true } } });
    const [stats] = fetches(run(f, 0, { type: "openPage", page: "menu" }));
    const cmds = run(f, 0, { type: "answered", request: stats, result: { ok: true, profile: { ...PROFILE, provisional: false } } });
    expect(persistedAuth(cmds).map((v) => JSON.parse(v!))).toEqual([{ token: "tok-neo", account: { ...NEO.account, provisional: false } }]);
    expect(f.view().account?.provisional).toBe(false);
  });

  test("F18b the name field resets on menu entries, not on going back to Home", () => {
    const f = booted();
    const boot = f.view().menuEntry;
    run(f, 0, { type: "openPage", page: "howto" }, { type: "openPage", page: "menu" });
    expect(f.view().menuEntry).toBe(boot);
    run(f, 0, login(), loggedIn);
    expect(f.view().menuEntry).toBe(boot + 1);
    const home = f.view().menuEntry;
    expect(fetches(run(f, 0, { type: "openPage", page: "howto" }, { type: "openPage", page: "menu" }))).toHaveLength(2);
    expect(f.view().menuEntry).toBe(home);
    run(f, 0, { type: "logout" });
    expect(f.view().menuEntry).toBe(home + 1);
  });
});

const started = (rejoinToken = "rj"): FlowEvent => ({
  type: "matchStarted",
  side: "white",
  opponentName: "bob",
  rejoinToken,
  timeControl: "3+2",
});
const over: FlowEvent = { type: "gameOver", text: "You win — checkmate", record: { won: 1, lost: 0 } };

/** Booted, socket open, queued as the guest player-7. */
function queued(stored: Partial<Stored> = {}): ClientFlow {
  const f = booted(stored, true);
  run(f, 0, { type: "play", name: "player-7" });
  return f;
}

describe("splash, game over and reset (F19–F22)", () => {
  test("F19 a match start shows the splash, then the board view once", () => {
    const f = queued();
    expect(run(f, 1000, started())).toEqual([
      { type: "persist", key: "rejoinToken", value: "rj" },
      { type: "startTimer", id: "splash", at: 3000 },
      { type: "matchInfo", name: "player-7", control: "Blitz 3 + 2" },
    ]);
    expect([f.view().stage, f.view().screen, f.view().splash]).toEqual(["splash", "splash", "You are White vs bob · Blitz 3 + 2"]);
    expect(run(f, 3000, { type: "timer", id: "splash" })).toEqual([{ type: "startBoardView", side: "white" }]);
    expect([f.view().stage, f.view().screen]).toEqual(["inMatch", null]);
    expect(run(f, 3001, { type: "timer", id: "splash" })).toEqual([]);
  });

  test("F20 a duel during the splash ends it at once", () => {
    const f = queued();
    run(f, 0, started());
    expect(run(f, 10, { type: "duelEntered" })).toEqual([
      { type: "cancelTimer", id: "splash" },
      { type: "startBoardView", side: "white" },
    ]);
    expect(f.view().screen).toBe(null);
  });

  test("F21 game over stops the timers, forgets the rejoin token and shows the result", () => {
    const f = queued();
    run(f, 0, started(), { type: "timer", id: "splash" });
    expect(run(f, 0, over)).toEqual([
      { type: "cancelTimer", id: "splash" },
      { type: "cancelTimer", id: "rejoin" },
      { type: "persist", key: "rejoinToken", value: null },
      { type: "endMatch" },
    ]);
    expect([f.view().stage, f.view().screen, f.view().gameOver]).toEqual([
      "gameOver", null, { text: "You win — checkmate", record: { won: 1, lost: 0 }, rematch: "unavailable" },
    ]);
  });

  test("F21b game over during the splash starts the board view first; outside a match it is ignored", () => {
    const f = queued();
    run(f, 0, started());
    expect(types(run(f, 0, over))[0]).toBe("startBoardView");
    expect(run(booted(), 0, over)).toEqual([]);
  });

  test("F21c a stale 401 on the game over screen logs out; Play again then joins as the guest", () => {
    const f = booted({ auth: NEO }, true);
    const [req] = fetches(run(f, 0, { type: "openPage", page: "history" }));
    run(f, 0, { type: "openPage", page: "menu" }, { type: "play", name: "" }, started(), over);
    expect(run(f, 0, { type: "answered", request: req, result: EXPIRED })).toEqual([{ type: "persist", key: "auth", value: null }]);
    expect([f.view().account, f.view().stage]).toEqual([null, "gameOver"]);
    expect(run(f, 0, { type: "playAgain" })).toEqual([
      { type: "resetGame" },
      { type: "send", msg: { type: "join", name: "player-7", time_control: "10+0" } },
    ]);
  });

  test("F22 Play again and Main menu both reset the game first", () => {
    const f = queued();
    run(f, 0, started(), over);
    expect(types(run(f, 5, { type: "playAgain" }))).toEqual(["resetGame", "send"]);
    expect([f.view().stage, f.view().gameOver]).toEqual(["queued", null]);

    const g = booted({ auth: NEO }, true);
    run(g, 0, { type: "play", name: "" }, started(), over);
    const entry = g.view().menuEntry;
    expect(types(run(g, 0, { type: "mainMenu" }))).toEqual(["resetGame", "fetch", "fetch"]);
    expect([g.view().screen, g.view().gameOver, g.view().menuEntry]).toEqual(["menu", null, entry + 1]);
  });
});

// A drop in either phase rejoins (plan reconnect D9, D15).
const duelDrop: FlowEvent = { type: "socketClosed" };
const chessDrop: FlowEvent = duelDrop;
const tick: FlowEvent = { type: "timer", id: "rejoin" };
const failed: Command[] = [
  { type: "cancelTimer", id: "splash" },
  { type: "cancelTimer", id: "rejoin" },
  { type: "persist", key: "rejoinToken", value: null },
  { type: "resetGame" },
];

/** In a match (past the splash) with the socket open. */
function playing(): ClientFlow {
  const f = queued();
  run(f, 0, started(), { type: "timer", id: "splash" });
  return f;
}

describe("rejoin (F23–F27)", () => {
  test("F23 a duel drop retries every second until the window closes", () => {
    const f = playing();
    expect(run(f, 1000, duelDrop)).toEqual([
      { type: "cancelTimer", id: "splash" },
      { type: "startTimer", id: "rejoin", at: 2000 },
    ]);
    expect([f.view().stage, f.view().screen]).toEqual(["rejoining", "rejoining"]);
    expect(run(f, 2000, tick)).toEqual([{ type: "reconnect" }, { type: "startTimer", id: "rejoin", at: 3000 }]);
    expect(run(f, 2100, { type: "socketOpen" })).toEqual([{ type: "send", msg: { type: "rejoin", token: "rj" } }]);
    // Open and waiting for the answer: left alone.
    expect(run(f, 3000, tick)).toEqual([{ type: "startTimer", id: "rejoin", at: 4000 }]);
    expect(run(f, 3500, duelDrop)).toEqual([]);
    expect(run(f, 60_000, tick)).toEqual([{ type: "reconnect" }, { type: "startTimer", id: "rejoin", at: 61_000 }]);
    expect(run(f, 61_000, tick)).toEqual(failed);
  });

  test("F23b a drop during the splash cancels it; stray splash timers and duels are ignored while rejoining", () => {
    const f = queued();
    run(f, 0, started());
    expect(types(run(f, 10, duelDrop))).toEqual(["cancelTimer", "startTimer"]);
    expect(run(f, 2000, { type: "timer", id: "splash" }, { type: "duelEntered" })).toEqual([]);
    expect(f.view().stage).toBe("rejoining");
  });

  test("F23c a drop right after a rejoin is a duel drop, not a lost match", () => {
    const f = playing();
    run(f, 0, duelDrop, { type: "socketOpen" }, started());
    expect(f.view().stage).toBe("splash");
    run(f, 50, chessDrop);
    expect(f.view().stage).toBe("rejoining");
  });

  test("F24 the window (the 60 s away budget) passing is a failed rejoin with a clean game", () => {
    const f = playing();
    run(f, 0, duelDrop);
    expect(types(run(f, 59_000, tick))).toEqual(["reconnect", "startTimer"]);
    expect(run(f, 60_000, tick)).toEqual(failed);
    expect([f.view().stage, f.view().screen, f.view().gameOver]).toEqual([
      "gameOver", null, { text: "Could not rejoin the match", record: { won: 0, lost: 0 }, rematch: "unavailable" },
    ]);
  });

  test("F25 a refused rejoin fails the same way; outside rejoining it is ignored", () => {
    const f = playing();
    run(f, 0, duelDrop);
    expect(run(f, 0, { type: "rejoinRejected" })).toEqual(failed);
    expect(run(booted(), 0, { type: "rejoinRejected" })).toEqual([]);
  });

  test("F26 a match start while rejoining is back in the match", () => {
    const f = playing();
    run(f, 0, duelDrop);
    expect(types(run(f, 500, started()))).toEqual(["cancelTimer", "persist", "startTimer", "matchInfo"]);
    expect(f.view().stage).toBe("splash");
  });

  test("F27 a boot rejoin whose socket closes keeps retrying, then fails", () => {
    const f = flow({ rejoinToken: "rj" });
    run(f, 100, { type: "boot" });
    expect(run(f, 150, { type: "socketClosed" })).toEqual([]);
    expect(run(f, 1100, tick)).toEqual([{ type: "reconnect" }, { type: "startTimer", id: "rejoin", at: 2100 }]);
    expect(types(run(f, 60_100, tick))).toEqual(types(failed));
  });
});

describe("connection lost (F28–F29)", () => {
  test("F28 (C1) a chess-phase drop rejoins, in the match and in the splash", () => {
    const f = playing();
    expect(run(f, 0, chessDrop)).toEqual([
      { type: "cancelTimer", id: "splash" },
      { type: "startTimer", id: "rejoin", at: 1000 },
    ]);
    expect(f.view().stage).toBe("rejoining");
    const s = queued();
    run(s, 0, started());
    run(s, 10, chessDrop);
    expect(s.view().stage).toBe("rejoining");
  });

  test("F28b (C4) a chess-phase rejoin: the splash, then the match, no duel awaited", () => {
    const f = playing();
    run(f, 0, chessDrop, { type: "socketOpen" }, started());
    expect(f.view().stage).toBe("splash");
    run(f, 2_100, { type: "timer", id: "splash" });
    expect(f.view().stage).toBe("inMatch");
  });

  test("F29 a drop on the menu or the game over screen does nothing", () => {
    expect(run(booted(), 0, chessDrop)).toEqual([]);
    const f = playing();
    run(f, 0, over);
    expect(run(f, 0, chessDrop)).toEqual([]);
  });
});

describe("code review", () => {
  test("a match paired just as the player cancelled still starts (the join was accepted)", () => {
    const f = queued();
    run(f, 0, { type: "cancel" });
    expect(types(run(f, 10, started()))).toEqual(["persist", "startTimer", "matchInfo"]);
    expect(f.view().stage).toBe("splash");
  });

  test("a guest Play with an empty name changes nothing", () => {
    const f = booted({}, true);
    expect(run(f, 0, { type: "play", name: "" })).toEqual([]);
    expect([f.view().stage, f.view().prefill]).toEqual(["menu", "player-7"]);
  });

  test("the Profile page's fresh profile refreshes the cache too", () => {
    const f = booted({ auth: NEO });
    const [profile] = fetches(run(f, 0, { type: "openPage", page: "profile" }));
    const cmds = run(f, 0, { type: "answered", request: profile, result: { ok: true, profile: { ...PROFILE, matches_won: 3 } } });
    expect(persistedAuth(cmds)).toHaveLength(1);
    expect(f.view().account?.matches_won).toBe(3);
  });

  test("after a rejoin's splash, a chess-phase drop rejoins again (plan reconnect D15)", () => {
    const f = playing();
    run(f, 0, duelDrop, { type: "socketOpen" }, started(), { type: "timer", id: "splash" });
    run(f, 0, chessDrop);
    expect([f.view().stage, f.view().gameOver]).toEqual(["rejoining", null]);
  });
});

describe("duel detail on History (plan history-duels D4a, D8)", () => {
  const M1 = { ...ENTRY, id: "m1" };
  const M2 = { ...ENTRY, id: "m2" };
  const detail = (id: string) => ({ ...ENTRY, id, duels: [] });
  const toggle = (id: string): FlowEvent => ({ type: "toggleMatch", id });
  /** Logged in, on History, its list (m1, m2) loaded; the page seq is 1. */
  function onHistory(): ClientFlow {
    const f = booted({ auth: NEO });
    const [req] = fetches(run(f, 0, { type: "openPage", page: "history" }));
    run(f, 0, { type: "answered", request: req, result: { ok: true, matches: [M1, M2] } });
    return f;
  }
  const detailRequest = (id: string, seq = 1) => ({ page: "history", half: "detail", what: "detail", id, token: "tok-neo", seq });

  test("F1: opening a match fetches its detail and shows it loading", () => {
    const f = onHistory();
    expect(fetches(run(f, 0, toggle("m1")))).toEqual([detailRequest("m1")]);
    expect(f.view().historyOpen).toEqual({ id: "m1", detail: { state: "loading" } });
  });

  test("F3: clicking the open match closes it; reopening a cached one sends nothing", () => {
    const f = onHistory();
    const [req] = fetches(run(f, 0, toggle("m1")));
    run(f, 0, { type: "answered", request: req, result: { ok: true, detail: detail("m1") } });
    expect(run(f, 0, toggle("m1"))).toEqual([]);
    expect(f.view().historyOpen).toBeNull();
    expect(run(f, 0, toggle("m1"))).toEqual([]);
    expect(f.view().historyOpen).toEqual({ id: "m1", detail: { state: "ok", value: detail("m1") } });
  });

  test("F10: ignored when logged out, off History, without a loaded list, or for an unknown id", () => {
    const guest = booted();
    expect(run(guest, 0, toggle("m1"))).toEqual([]);
    expect(guest.view().historyOpen).toBeNull();

    const loading = booted({ auth: NEO });
    run(loading, 0, { type: "openPage", page: "history" });
    expect(run(loading, 0, toggle("m1"))).toEqual([]);

    const failed = booted({ auth: NEO });
    const [req] = fetches(run(failed, 0, { type: "openPage", page: "history" }));
    run(failed, 0, { type: "answered", request: req, result: { ok: false, expired: false, error: "down" } });
    expect(run(failed, 0, toggle("m1"))).toEqual([]);

    const f = onHistory();
    expect(run(f, 0, toggle("m9"))).toEqual([]);
    run(f, 0, { type: "openPage", page: "profile" });
    expect(run(f, 0, toggle("m1"))).toEqual([]);
    expect(f.view().historyOpen).toBeNull();
  });

  const ok = (request: unknown, id: string): FlowEvent => ({ type: "answered", request: request as never, result: { ok: true, detail: detail(id) } });
  const failed = (request: unknown, error: string): FlowEvent => ({ type: "answered", request: request as never, result: { ok: false, expired: false, error } });

  test("F2: the answer shows on the open match", () => {
    const f = onHistory();
    const [req] = fetches(run(f, 0, toggle("m1")));
    expect(run(f, 0, ok(req, "m1"))).toEqual([]);
    expect(f.view().historyOpen).toEqual({ id: "m1", detail: { state: "ok", value: detail("m1") } });
    expect(f.view().history).toEqual({ state: "ok", value: [M1, M2] });
  });

  test("F4: opening another match closes the first; going back uses the cache", () => {
    const f = onHistory();
    const [r1] = fetches(run(f, 0, toggle("m1")));
    run(f, 0, ok(r1, "m1"));
    expect(fetches(run(f, 0, toggle("m2")))).toEqual([detailRequest("m2")]);
    expect(f.view().historyOpen).toEqual({ id: "m2", detail: { state: "loading" } });
    expect(run(f, 0, toggle("m1"))).toEqual([]);
    expect(f.view().historyOpen).toEqual({ id: "m1", detail: { state: "ok", value: detail("m1") } });
  });

  test("F5: an error shows on the open match and is not kept: reopening fetches again", () => {
    const f = onHistory();
    const [req] = fetches(run(f, 0, toggle("m1")));
    run(f, 0, failed(req, "Match not found"));
    expect(f.view().historyOpen).toEqual({ id: "m1", detail: { state: "error", text: "Match not found" } });
    run(f, 0, toggle("m1"));
    expect(fetches(run(f, 0, toggle("m1")))).toEqual([detailRequest("m1")]);
    expect(f.view().historyOpen).toEqual({ id: "m1", detail: { state: "loading" } });
  });

  test("F9: an answer for a closed match is cached for it, the open one untouched", () => {
    const f = onHistory();
    const [r1] = fetches(run(f, 0, toggle("m1")));
    run(f, 0, toggle("m2"));
    run(f, 0, ok(r1, "m1"));
    expect(f.view().historyOpen).toEqual({ id: "m2", detail: { state: "loading" } });
    expect(run(f, 0, toggle("m1"))).toEqual([]);
    expect(f.view().historyOpen).toEqual({ id: "m1", detail: { state: "ok", value: detail("m1") } });
  });

  test("F12: an error for a closed match is dropped; opening it fetches again", () => {
    const f = onHistory();
    const [r1] = fetches(run(f, 0, toggle("m1")));
    run(f, 0, toggle("m2"));
    run(f, 0, failed(r1, "down"));
    expect(f.view().historyOpen).toEqual({ id: "m2", detail: { state: "loading" } });
    expect(fetches(run(f, 0, toggle("m1")))).toEqual([detailRequest("m1")]);
  });

  test("F14: the open match keeps its identity until what it shows changes", () => {
    const f = onHistory();
    const [r1] = fetches(run(f, 0, toggle("m1")));
    const [r2] = fetches(run(f, 0, toggle("m2")));
    const before = f.view().historyOpen;
    expect(f.view().historyOpen).toBe(before);
    run(f, 0, ok(r1, "m1"));
    expect(f.view().historyOpen).toBe(before);
    run(f, 0, ok(r2, "m2"));
    expect(f.view().historyOpen).not.toBe(before);
  });

  test("F6: reopening History drops a late answer, closes the match and clears the cache", () => {
    const f = onHistory();
    const [r1] = fetches(run(f, 0, toggle("m1")));
    run(f, 0, ok(r1, "m1"));
    const [r2] = fetches(run(f, 0, toggle("m2")));
    const [list] = fetches(run(f, 0, { type: "openPage", page: "history" }));
    expect(f.view().historyOpen).toBeNull();
    run(f, 0, ok(r2, "m2"));
    run(f, 0, { type: "answered", request: list, result: { ok: true, matches: [M1, M2] } });
    expect(f.view().historyOpen).toBeNull();
    expect(fetches(run(f, 0, toggle("m1")))).toEqual([detailRequest("m1", 2)]);
    expect(fetches(run(f, 0, toggle("m2")))).toEqual([detailRequest("m2", 2)]);
  });

  test("F7: an answer arriving on another page is dropped", () => {
    const f = onHistory();
    const [r1] = fetches(run(f, 0, toggle("m1")));
    run(f, 0, { type: "openPage", page: "profile" });
    run(f, 0, ok(r1, "m1"));
    const [list] = fetches(run(f, 0, { type: "openPage", page: "history" }));
    run(f, 0, { type: "answered", request: list, result: { ok: true, matches: [M1, M2] } });
    expect(fetches(run(f, 0, toggle("m1")))).toEqual([detailRequest("m1", 2)]);
  });

  test("F8: a 401 on a detail logs out like a list 401, current or not", () => {
    const f = onHistory();
    const [req] = fetches(run(f, 0, toggle("m1")));
    expect(run(f, 0, { type: "answered", request: req, result: EXPIRED })).toEqual([{ type: "persist", key: "auth", value: null }]);
    expect([f.view().screen, f.view().account, f.view().note]).toEqual(["menu", null, "Login expired — play as guest"]);

    const settings = onHistory();
    const [late] = fetches(run(settings, 0, toggle("m1")));
    run(settings, 0, { type: "openPage", page: "settings" });
    expect(run(settings, 0, { type: "answered", request: late, result: EXPIRED })).toEqual([{ type: "persist", key: "auth", value: null }]);
    expect([settings.view().screen, settings.view().account]).toEqual(["settings", null]);
  });

  test("F13: logging out and in again leaves no open match and no cached detail", () => {
    const f = onHistory();
    const [r1] = fetches(run(f, 0, toggle("m1")));
    run(f, 0, ok(r1, "m1"));
    run(f, 0, { type: "logout" });
    expect(f.view().historyOpen).toBeNull();
    run(f, 0, { type: "authAnswered", result: { ok: true, auth: NEO } });
    expect(f.view().historyOpen).toBeNull();
    const [list] = fetches(run(f, 0, { type: "openPage", page: "history" }));
    run(f, 0, { type: "answered", request: list, result: { ok: true, matches: [M1, M2] } });
    expect(f.view().historyOpen).toBeNull();
    expect(fetches(run(f, 0, toggle("m1")))).toEqual([detailRequest("m1", 2)]);
  });

  test("F11: closing a match while it loads and reopening it sends no second fetch", () => {
    const f = onHistory();
    const [req] = fetches(run(f, 0, toggle("m1")));
    run(f, 0, toggle("m1"));
    expect(run(f, 0, toggle("m1"))).toEqual([]);
    expect(f.view().historyOpen).toEqual({ id: "m1", detail: { state: "loading" } });
    run(f, 0, { type: "answered", request: req, result: { ok: true, detail: detail("m1") } });
    expect(f.view().historyOpen).toEqual({ id: "m1", detail: { state: "ok", value: detail("m1") } });
  });
});

describe("account settings (plan account-settings D12)", () => {
  /** Logged in on the Profile page. */
  function onProfile(): ClientFlow {
    const f = booted({ auth: NEO });
    run(f, 0, { type: "openPage", page: "profile" });
    return f;
  }
  const act = (action: AccountAction): FlowEvent => ({ type: "accountAction", action });
  const accountCommands = (cmds: Command[]) => cmds.filter((c) => c.type === "account");

  test("C3: checks before sending", () => {
    const cases: [AccountAction, string][] = [
      [{ kind: "password", current: "", next: "newpass12", repeat: "newpass12" }, "Enter your password"],
      [{ kind: "delete", password: "" }, "Enter your password"],
      [{ kind: "password", current: "oldpass12", next: "newpass12", repeat: "newpass13" }, "Passwords don't match"],
      [{ kind: "password", current: "oldpass12", next: "newpass", repeat: "newpass" }, "Password must be 8-128 characters"],
      [{ kind: "password", current: "oldpass12", next: "x".repeat(129), repeat: "x".repeat(129) }, "Password must be 8-128 characters"],
    ];
    for (const [action, error] of cases) {
      const f = onProfile();
      expect(accountCommands(run(f, 0, act(action))), JSON.stringify(action)).toEqual([]);
      expect(f.view().accountForm).toEqual({ busy: false, error, done: "" });
    }
  });
  const PW: AccountAction = { kind: "password", current: "oldpass12", next: "newpass12", repeat: "newpass12" };
  const answered = (kind: AccountAction["kind"], result: AccountActionResult, token = "tok-neo"): FlowEvent => ({ type: "accountAnswered", token, kind, result });

  test("C2: an action on Profile sends one command and goes busy; ignored while busy or elsewhere", () => {
    const f = onProfile();
    expect(accountCommands(run(f, 0, act(PW)))).toEqual([{ type: "account", token: "tok-neo", action: PW }]);
    expect(f.view().accountForm).toEqual({ busy: true, error: "", done: "" });
    expect(accountCommands(run(f, 0, act({ kind: "logoutAll" })))).toEqual([]);

    const home = booted({ auth: NEO });
    expect(accountCommands(run(home, 0, act(PW)))).toEqual([]);
    const guest = booted();
    run(guest, 0, { type: "openPage", page: "profile" });
    expect(accountCommands(run(guest, 0, act(PW)))).toEqual([]);
  });

  test("C2b: ignored in a match or queued", () => {
    const queued = booted({ auth: NEO }, true);
    run(queued, 0, { type: "openPage", page: "profile" }, { type: "openPage", page: "menu" }, { type: "play", name: "" });
    expect(queued.view().stage).toBe("queued");
    expect(accountCommands(run(queued, 0, act(PW)))).toEqual([]);
    run(queued, 0, { type: "matchStarted", side: "white", opponentName: "trinity", rejoinToken: "rj", timeControl: "10+0" }, { type: "duelEntered" });
    expect(queued.view().stage).toBe("inMatch");
    expect(accountCommands(run(queued, 0, act(PW)))).toEqual([]);
  });

  test("C6b: an answer when logged out is ignored; an ok password off Profile only sets the form", () => {
    const out = onProfile();
    run(out, 0, act({ kind: "logoutAll" }), { type: "logout" });
    expect(run(out, 0, answered("logoutAll", { ok: true }))).toEqual([]);
    expect([out.view().note, out.view().account]).toEqual(["", null]);

    const away = onProfile();
    run(away, 0, act(PW), { type: "openPage", page: "settings" });
    expect(run(away, 0, answered("password", { ok: true }))).toEqual([]);
    expect([away.view().screen, away.view().account, away.view().accountForm.done]).toEqual(["settings", NEO.account, "Password changed"]);
  });

  test("C4: a changed password says so and stays logged in", () => {
    const f = onProfile();
    run(f, 0, act(PW));
    expect(run(f, 0, answered("password", { ok: true }))).toEqual([]);
    expect(f.view().accountForm).toEqual({ busy: false, error: "", done: "Password changed" });
    expect(f.view().account).toEqual(NEO.account);
  });

  test("C6: an expired login, an error, an answer for another login", () => {
    const expired = onProfile();
    run(expired, 0, act(PW));
    expect(run(expired, 0, answered("password", EXPIRED))).toEqual([{ type: "persist", key: "auth", value: null }]);
    expect([expired.view().account, expired.view().note, expired.view().screen]).toEqual([null, "Login expired — play as guest", "menu"]);

    const failed = onProfile();
    run(failed, 0, act(PW));
    run(failed, 0, answered("password", { ok: false, expired: false, error: "Wrong password" }));
    expect(failed.view().accountForm).toEqual({ busy: false, error: "Wrong password", done: "" });

    const stale = onProfile();
    run(stale, 0, act(PW));
    expect(run(stale, 0, answered("logoutAll", { ok: true }, "tok-old"))).toEqual([]);
    expect([stale.view().account, stale.view().accountForm.busy]).toEqual([NEO.account, true]);
  });

  test("C7: opening Profile again resets the form", () => {
    const f = onProfile();
    run(f, 0, act(PW), answered("password", { ok: true }));
    run(f, 0, { type: "openPage", page: "menu" }, { type: "openPage", page: "profile" });
    expect(f.view().accountForm).toEqual({ busy: false, error: "", done: "" });
  });
  test("C5: logged out everywhere or deleted: the guest menu with its note, wherever the answer lands", () => {
    for (const [kind, note] of [["logoutAll", "Logged out everywhere"], ["delete", "Account deleted"]] as const) {
      const f = onProfile();
      run(f, 0, act(kind === "delete" ? { kind, password: "oldpass12" } : { kind }));
      expect(run(f, 0, answered(kind, { ok: true }))).toEqual([{ type: "persist", key: "auth", value: null }]);
      expect([f.view().account, f.view().screen, f.view().note]).toEqual([null, "menu", note]);
    }

    // Pressed on Profile, then queued with the join sent: leave the queue too.
    const queued = booted({ auth: NEO }, true);
    run(queued, 0, { type: "openPage", page: "profile" }, act({ kind: "logoutAll" }), { type: "openPage", page: "menu" }, { type: "play", name: "" });
    expect(queued.view().stage).toBe("queued");
    expect(run(queued, 0, answered("logoutAll", { ok: true }))).toEqual([
      { type: "persist", key: "auth", value: null },
      { type: "send", msg: { type: "leave_queue" } },
    ]);
    expect([queued.view().stage, queued.view().note]).toEqual(["menu", "Logged out everywhere"]);

    // On Settings: only the logout.
    const settings = onProfile();
    run(settings, 0, act({ kind: "logoutAll" }), { type: "openPage", page: "settings" });
    run(settings, 0, answered("logoutAll", { ok: true }));
    expect([settings.view().account, settings.view().screen]).toEqual([null, "settings"]);

    // In a match: only the logout; the match goes on.
    const playing = booted({ auth: NEO }, true);
    run(playing, 0, { type: "openPage", page: "profile" }, act({ kind: "delete", password: "oldpass12" }), { type: "openPage", page: "menu" }, { type: "play", name: "" });
    run(playing, 0, { type: "matchStarted", side: "white", opponentName: "trinity", rejoinToken: "rj", timeControl: "10+0" }, { type: "duelEntered" });
    expect(playing.view().stage).toBe("inMatch");
    expect(run(playing, 0, answered("delete", { ok: true }))).toEqual([{ type: "persist", key: "auth", value: null }]);
    expect([playing.view().stage, playing.view().account]).toEqual(["inMatch", null]);
  });
});

describe("leaderboard page (plan leaderboard F1, F2)", () => {
  const BOARD = { entries: [{ rank: 1, username: "alice", rating: 1500, matches_played: 10, matches_won: 7 }], you: null };
  const open: FlowEvent = { type: "openPage", page: "leaderboard" };
  const ok = (request: FetchRequest): FlowEvent => ({ type: "answered", request, result: { ok: true, board: BOARD } });

  test("F1: a guest opens it and gets the board", () => {
    const f = booted();
    const [req] = fetches(run(f, 0, open));
    expect(req).toEqual({ page: "leaderboard", half: "board", what: "leaderboard", token: null, seq: 1 });
    expect([f.view().screen, f.view().leaderboard]).toEqual(["leaderboard", { state: "loading" }]);
    run(f, 0, ok(req));
    expect(f.view().leaderboard).toEqual({ state: "ok", value: BOARD });
  });

  test("F1: an account fetches with its token; an error shows", () => {
    const f = booted({ auth: NEO });
    const [req] = fetches(run(f, 0, open));
    expect(req).toEqual({ page: "leaderboard", half: "board", what: "leaderboard", token: "tok-neo", seq: 1 });
    run(f, 0, { type: "answered", request: req, result: { ok: false, error: "Leaderboard is unavailable" } });
    expect(f.view().leaderboard).toEqual({ state: "error", text: "Leaderboard is unavailable" });
  });

  test("F1: late answers are dropped (reopened, left, logged out, logged in)", () => {
    const reopened = booted();
    const [old] = fetches(run(reopened, 0, open));
    run(reopened, 0, open, ok(old));
    expect(reopened.view().leaderboard).toEqual({ state: "loading" });

    const left = booted();
    const [away] = fetches(run(left, 0, open));
    run(left, 0, { type: "openPage", page: "howto" }, ok(away));
    expect(left.view().leaderboard).toEqual({ state: "loading" });

    // Same seq as the current fetch, old token: the token rule alone drops it.
    const out = booted({ auth: NEO });
    const [mine] = fetches(run(out, 0, open));
    run(out, 0, { type: "logout" }, open);
    run(out, 0, ok({ ...mine, seq: 2 }));
    expect(out.view().leaderboard).toEqual({ state: "loading" });

    const loggedIn = booted();
    const [guest] = fetches(run(loggedIn, 0, open));
    run(loggedIn, 0, { type: "authAnswered", result: { ok: true, auth: NEO } }, open);
    run(loggedIn, 0, { ...ok(guest), request: { ...guest, seq: 2 } } as FlowEvent);
    expect(loggedIn.view().leaderboard).toEqual({ state: "loading" });
  });

  test("F2: ignored while queued or in a match", () => {
    const f = booted({}, true);
    run(f, 0, { type: "play", name: "neo" });
    expect(fetches(run(f, 0, open))).toEqual([]);
    expect(f.view().screen).not.toBe("leaderboard");
  });
  test("F2: a lost login on the page goes to the guest menu with its note", () => {
    const notes: [string, (f: ClientFlow) => void][] = [
      ["Login expired — play as guest", (f) => {
        const [late] = fetches(run(f, 0, { type: "openPage", page: "history" }));
        run(f, 0, open);
        run(f, 0, { type: "answered", request: late, result: EXPIRED });
      }],
      ["Logged out everywhere", (f) => {
        run(f, 0, { type: "openPage", page: "profile" }, { type: "accountAction", action: { kind: "logoutAll" } }, open);
        run(f, 0, { type: "accountAnswered", token: "tok-neo", kind: "logoutAll", result: { ok: true } });
      }],
      ["Account deleted", (f) => {
        run(f, 0, { type: "openPage", page: "profile" }, { type: "accountAction", action: { kind: "delete", password: "pw" } }, open);
        run(f, 0, { type: "accountAnswered", token: "tok-neo", kind: "delete", result: { ok: true } });
      }],
    ];
    for (const [note, lose] of notes) {
      const f = booted({ auth: NEO });
      lose(f);
      expect([f.view().account, f.view().screen, f.view().note], note).toEqual([null, "menu", note]);
    }
  });
});

describe("rematch (plan rematch F1–F8)", () => {
  /** On the game over screen as white (alice's side in `started`). */
  function over_(): ClientFlow {
    const f = queued();
    run(f, 0, started(), { type: "timer", id: "splash" }, over);
    return f;
  }
  const sent = (cmds: Command[]) => cmds.filter((c) => c.type === "send").map((c) => (c as { msg: { type: string } }).msg.type);
  const rematch = (f: ClientFlow) => f.view().gameOver?.rematch;

  test("F1 game over starts unavailable; availability changes only the game over view, as a new object", () => {
    const f = over_();
    expect(rematch(f)).toBe("unavailable");
    const before = f.view().gameOver;
    expect(run(f, 0, { type: "rematchAvailable" })).toEqual([]);
    expect(rematch(f)).toBe("available");
    expect(f.view().gameOver).not.toBe(before);
    expect(f.view().gameOver?.text).toBe("You win — checkmate");
    // Stale outside the game over screen.
    for (const g of [booted(), queued()]) {
      run(g, 0, { type: "rematchAvailable" }, { type: "rematchOffered", by: "black" }, { type: "rematchClosed" });
      expect(g.view().gameOver).toBe(null);
    }
    const playing = queued();
    run(playing, 0, started(), { type: "rematchAvailable" });
    expect([playing.view().stage, playing.view().gameOver]).toEqual(["splash", null]);
  });

  test("F2 an offer sends once until the server answers; my own offer shows as offered", () => {
    const f = over_();
    run(f, 0, { type: "rematchAvailable" });
    expect(sent(run(f, 0, { type: "offerRematch" }, { type: "offerRematch" }))).toEqual(["offer_rematch"]);
    run(f, 0, { type: "rematchOffered", by: "white" });
    expect(rematch(f)).toEqual({ offeredBy: "white" });
    expect(rematchControls(rematch(f)!, "white")).toBe("offered");
    expect(sent(run(f, 0, { type: "offerRematch" }, { type: "acceptRematch" }, { type: "declineRematch" }))).toEqual([]);
  });

  test("F3 the opponent's offer can be accepted or declined once; closing hides the controls", () => {
    const f = over_();
    run(f, 0, { type: "rematchAvailable" }, { type: "rematchOffered", by: "black" });
    expect(rematchControls(rematch(f)!, "white")).toBe("answer");
    expect(sent(run(f, 0, { type: "acceptRematch" }, { type: "acceptRematch" }, { type: "declineRematch" }))).toEqual(["accept_rematch"]);
    // Nothing optimistic: still the offer until the server says.
    expect(rematch(f)).toEqual({ offeredBy: "black" });

    const g = over_();
    run(g, 0, { type: "rematchAvailable" }, { type: "rematchOffered", by: "black" });
    expect(sent(run(g, 0, { type: "declineRematch" }, { type: "declineRematch" }))).toEqual(["decline_rematch"]);
    const before = g.view().gameOver;
    run(g, 0, { type: "rematchClosed" });
    expect(rematch(g)).toBe("unavailable");
    expect(g.view().gameOver).not.toBe(before);
    expect(sent(run(g, 0, { type: "offerRematch" }, { type: "acceptRematch" }, { type: "declineRematch" }))).toEqual([]);
  });

  test("F4 Main menu leaves rematch first when it is open; Play again sends only the join", () => {
    const f = over_();
    run(f, 0, { type: "rematchAvailable" });
    expect(types(run(f, 0, { type: "mainMenu" }))).toEqual(["send", "resetGame"]);

    const offered = over_();
    run(offered, 0, { type: "rematchAvailable" }, { type: "rematchOffered", by: "black" });
    expect(sent(run(offered, 0, { type: "mainMenu" }))).toEqual(["leave_rematch"]);

    const closed = over_();
    expect(types(run(closed, 0, { type: "mainMenu" }))).toEqual(["resetGame"]);

    const again = over_();
    run(again, 0, { type: "rematchAvailable" });
    expect(types(run(again, 0, { type: "playAgain" }))).toEqual(["resetGame", "send"]);
    expect(sent(run(over_(), 0, { type: "rematchAvailable" }, { type: "playAgain" }))).toEqual(["join"]);
  });

  test("F5 a socket close on game over hides rematch, never rejoins; Play again reconnects", () => {
    const f = over_();
    run(f, 0, { type: "rematchAvailable" });
    expect(run(f, 0, { type: "socketClosed" })).toEqual([]);
    expect([f.view().stage, rematch(f)]).toEqual(["gameOver", "unavailable"]);
    expect(types(run(f, 0, { type: "playAgain" }))).toEqual(["resetGame", "reconnect"]);
  });

  test("F8 an accepted rematch starts from game over with the view reset, and its own game over starts fresh", () => {
    const f = over_();
    run(f, 0, { type: "rematchAvailable" }, { type: "rematchOffered", by: "black" }, { type: "acceptRematch" });
    const cmds = run(f, 10, { ...started("rj2"), side: "black" } as FlowEvent);
    expect(types(cmds)).toEqual(["resetView", "persist", "startTimer", "matchInfo"]);
    expect([f.view().stage, f.view().gameOver]).toEqual(["splash", null]);
    run(f, 3000, { type: "timer", id: "splash" }, over);
    expect(rematch(f)).toBe("unavailable");
    run(f, 0, { type: "rematchAvailable" });
    expect(sent(run(f, 0, { type: "offerRematch" }))).toEqual(["offer_rematch"]);
    run(f, 0, { type: "rematchOffered", by: "black" });
    expect(rematchControls(rematch(f)!, "black")).toBe("offered");
  });

  test("F6 adapter order: the match resets on the new id, then the flow resets the view, then the new state lands", async () => {
    const { ClientMatch } = await import("./clientMatch");
    const m = new ClientMatch();
    const f = over_();
    const startMsg = (id: string, side: "white" | "black") =>
      ({ type: "match_started", match_id: id, side, opponent_name: "bob", rejoin_token: `t-${id}`, time_control: "3+2" }) as const;
    m.receive(startMsg("m1", "white"), 0);
    m.receive({ type: "match_ended", result: { winner: "white", reason: "resignation" } }, 0);
    run(f, 0, { type: "rematchAvailable" });
    // main.ts: ClientMatch.receive, then each effect's flow dispatch.
    const cmds: Command[] = [];
    for (const fx of m.receive(startMsg("m2", "black"), 0)) {
      if (fx.type === "matchStarted") {
        cmds.push(...run(f, 0, { type: "matchStarted", side: fx.side, opponentName: fx.opponentName, rejoinToken: fx.rejoinToken, timeControl: fx.timeControl }));
      }
    }
    expect(types(cmds)[0]).toBe("resetView");
    expect(types(cmds)).not.toContain("resetGame");
    expect(f.view().gameOver).toBe(null);
    expect(m.mySide).toBe("black");
    const empty: Board = Array.from({ length: 8 }, () => Array<null>(8).fill(null));
    const board = m.receive(
      {
        type: "match_state",
        phase: { type: "chess" },
        board: empty,
        side_to_move: "white",
        clocks: { white_ms: 180_000, black_ms: 180_000, running: "white" },
        legal_moves: [],
        draw_offer: null,
        check: null,
        last_move: null,
        opponent_away_ms: null,
        moves: [],
      },
      0,
    );
    expect(board.map((e) => e.type)).toContain("board");
    expect(m.mySide).toBe("black");
  });
});

describe("private match: hosting (plan private-match F1–F4, F7, F9, F12)", () => {
  const started = { type: "matchStarted", side: "white", opponentName: "bob", rejoinToken: "rj", timeControl: "3+2" } as const;

  /** A guest hosting with the socket open; the invite created as `code`. */
  function hosting(code: string | null = "ABCD2345"): ClientFlow {
    const f = booted({ name: "neo", timeControl: "3+2" }, true);
    run(f, 10, { type: "createInvite", name: "neo" });
    if (code) run(f, 20, { type: "inviteCreated", code });
    return f;
  }

  test("F1 Create private match sends create_invite with the time control and waits", () => {
    const f = booted({ name: "neo", timeControl: "3+2" }, true);
    expect(run(f, 10, { type: "createInvite", name: "neo" })).toEqual([
      { type: "send", msg: { type: "create_invite", name: "neo", time_control: "3+2" } },
    ]);
    const v = f.view();
    expect([v.stage, v.screen, v.invite]).toEqual(["queued", "matchmaking", { mode: "host", code: null }]);
    const account = booted({ auth: NEO }, true);
    expect(run(account, 10, { type: "createInvite", name: "" })).toContainEqual({
      type: "send",
      msg: { type: "create_invite", name: "", token: "tok-neo", time_control: "10+0" },
    });
  });

  test("F2 invite_created shows the code; Copy link copies the link", () => {
    const f = hosting(null);
    run(f, 20, { type: "inviteCreated", code: "ABCD2345" });
    expect(f.view().invite).toEqual({ mode: "host", code: "ABCD2345" });
    expect(run(f, 30, { type: "copyLink", origin: "https://chess.example" })).toEqual([
      { type: "copy", text: "https://chess.example/?join=ABCD2345" },
    ]);
  });

  test("F3 Cancel while hosting leaves the invite and returns to the menu", () => {
    const f = hosting();
    expect(run(f, 30, { type: "cancel" })).toEqual([{ type: "send", msg: { type: "leave_queue" } }]);
    expect([f.view().stage, f.view().invite]).toEqual(["menu", null]);
  });

  test("F4 an expired invite returns to the menu with a note", () => {
    const f = hosting();
    run(f, 30, { type: "inviteExpired" });
    const v = f.view();
    expect([v.stage, v.note, v.invite]).toEqual(["menu", "Invite expired", null]);
  });

  test("F7 the friend arriving starts the match like the queue", () => {
    const f = hosting();
    run(f, 30, started);
    expect([f.view().stage, f.view().invite]).toEqual(["splash", null]);
  });

  test("F9 a dropped socket while hosting is a lost connection", () => {
    const f = hosting();
    run(f, 30, { type: "socketClosed" });
    const v = f.view();
    expect([v.stage, v.note, v.invite]).toEqual(["menu", "Connection lost", null]);
  });

  test("F12 only from the menu, only with a valid guest name; Cancel before the socket opens sends nothing", () => {
    const bad = booted({}, true);
    expect(run(bad, 10, { type: "createInvite", name: "a<b>" })).toEqual([]);
    expect(bad.view().invite).toBeNull();
    const f = hosting();
    expect(run(f, 30, { type: "createInvite", name: "neo" })).toEqual([]);
    const offline = booted({ name: "neo" });
    expect(run(offline, 10, { type: "createInvite", name: "neo" })).toEqual([{ type: "reconnect" }]);
    expect(run(offline, 20, { type: "cancel" })).toEqual([]);
    expect(run(offline, 30, { type: "socketOpen" })).toEqual([]);
    expect(offline.view().invite).toBeNull();
  });
});

describe("private match: joining from a link (plan private-match F5, F6, F8, F10, F11)", () => {
  /** A flow that booted with an invite link and an open socket. */
  function invited(stored: Partial<Stored> = {}): ClientFlow {
    const f = booted({ name: "bob", ...stored }, true);
    run(f, 0, { type: "inviteLink", code: "ABCD2345" });
    return f;
  }

  test("F5 the link opens join mode; Join match sends join_invite; Dismiss forgets it", () => {
    const f = invited();
    expect([f.view().stage, f.view().invite]).toEqual(["menu", { mode: "join", code: "ABCD2345", preview: { state: "loading" } }]);
    expect(run(f, 10, { type: "joinInvite", name: "a<b>" })).toEqual([]);
    expect(run(f, 10, { type: "joinInvite", name: "bob" })).toEqual([
      { type: "send", msg: { type: "join_invite", name: "bob", code: "ABCD2345" } },
    ]);
    expect([f.view().stage, f.view().screen]).toEqual(["queued", "matchmaking"]);
    expect(run(f, 20, { type: "cancel" })).toEqual([]);
    expect(f.view().stage).toBe("queued");
    const account = invited({ auth: NEO });
    expect(run(account, 10, { type: "joinInvite", name: "" })).toContainEqual({
      type: "send",
      msg: { type: "join_invite", name: "", token: "tok-neo", code: "ABCD2345" },
    });
    const dismissed = invited();
    run(dismissed, 10, { type: "dismissInvite" });
    expect(dismissed.view().invite).toBeNull();
    // Join mode hides Play and Create private match.
    const blocked = invited();
    expect(run(blocked, 10, { type: "play", name: "bob" })).toEqual([]);
    expect(run(blocked, 10, { type: "createInvite", name: "bob" })).toEqual([]);
  });

  test("F6 a refused code returns to the menu with its note", () => {
    for (const [reason, note] of [
      ["unavailable", "This invite has expired or was already used"],
      ["own_invite", "You can't join your own invite"],
    ] as const) {
      const f = invited();
      run(f, 10, { type: "joinInvite", name: "bob" });
      run(f, 20, { type: "inviteRejected", reason });
      const v = f.view();
      expect([v.stage, v.note, v.invite]).toEqual(["menu", note, null]);
    }
    const idle = invited();
    run(idle, 20, { type: "inviteRejected", reason: "unavailable" });
    expect(idle.view().invite).toEqual({ mode: "join", code: "ABCD2345", preview: { state: "loading" } });
  });

  test("F8 a saved rejoin goes first; a rejected rejoin falls back to join mode", () => {
    const f = flow({ rejoinToken: "rj" });
    run(f, 0, { type: "boot" }, { type: "inviteLink", code: "ABCD2345" });
    expect(f.view().stage).toBe("rejoining");
    // A refused rejoin shows its game over text first; Main menu then opens join mode.
    run(f, 10, { type: "rejoinRejected" });
    expect(f.view().stage).toBe("gameOver");
    run(f, 20, { type: "mainMenu" });
    expect([f.view().stage, f.view().invite]).toEqual(["menu", { mode: "join", code: "ABCD2345", preview: { state: "loading" } }]);
    const back = flow({ rejoinToken: "rj" });
    run(back, 0, { type: "boot" }, { type: "inviteLink", code: "ABCD2345" });
    run(back, 10, { type: "matchStarted", side: "white", opponentName: "x", rejoinToken: "rj", timeControl: "10+0" });
    expect(back.view().invite).toBeNull();
  });

  test("F10 logging in or out keeps join mode", () => {
    const f = invited();
    run(f, 10, { type: "authAnswered", result: { ok: true, auth: NEO } });
    expect(f.view().invite).toEqual({ mode: "join", code: "ABCD2345", preview: { state: "loading" } });
    run(f, 20, { type: "logout" });
    expect(f.view().invite).toEqual({ mode: "join", code: "ABCD2345", preview: { state: "loading" } });
  });

  test("F11 an expired login while hosting drops the invite; while joining keeps the code for a guest join", () => {
    const host = booted({ auth: NEO }, true);
    run(host, 10, { type: "createInvite", name: "" }, { type: "inviteCreated", code: "ABCD2345" });
    run(host, 20, { type: "authFailed" });
    expect([host.view().stage, host.view().invite]).toEqual(["menu", null]);
    const friend = invited({ auth: NEO });
    run(friend, 10, { type: "joinInvite", name: "" });
    run(friend, 20, { type: "authFailed" });
    expect([friend.view().stage, friend.view().invite]).toEqual(["menu", { mode: "join", code: "ABCD2345", preview: { state: "loading" } }]);
    expect(run(friend, 30, { type: "joinInvite", name: "bob" })).toEqual([
      { type: "send", msg: { type: "join_invite", name: "bob", code: "ABCD2345" } },
    ]);
  });
});

describe("invite preview (plan invite-preview F1–F5, F7)", () => {
  const LOADING = { state: "loading" } as const;
  const OK = { ok: true, preview: { host: "neo", timeControl: "3+2" } } as const;
  const GONE = { ok: false, gone: true } as const;

  function linked(stored: Partial<Stored> = {}): ClientFlow {
    const f = booted({ name: "bob", ...stored }, true);
    run(f, 0, { type: "inviteLink", code: "ABCD2345" });
    return f;
  }

  test("F1 opening join mode looks the invite up once", () => {
    const f = booted({ name: "bob" }, true);
    expect(run(f, 0, { type: "inviteLink", code: "ABCD2345" })).toEqual([{ type: "previewInvite", code: "ABCD2345" }]);
    expect(f.view().invite).toEqual({ mode: "join", code: "ABCD2345", preview: LOADING });
    const rejoining = flow({ rejoinToken: "rj" });
    run(rejoining, 0, { type: "boot" });
    expect(run(rejoining, 0, { type: "inviteLink", code: "ABCD2345" })).toEqual([{ type: "previewInvite", code: "ABCD2345" }]);
    const queued = booted({ name: "bob" }, true);
    run(queued, 0, { type: "play", name: "bob" });
    expect(run(queued, 0, { type: "inviteLink", code: "ABCD2345" })).toEqual([]);
    expect(queued.view().invite).toBeNull();
  });

  test("F2 the answer fills the preview; a failed lookup keeps join mode without one", () => {
    const f = linked();
    const before = f.view().invite;
    run(f, 10, { type: "invitePreviewed", code: "ABCD2345", result: OK });
    expect(f.view().invite).toEqual({ mode: "join", code: "ABCD2345", preview: { state: "ok", host: "neo", timeControl: "3+2" } });
    expect(f.view().invite).not.toBe(before);
    const failed = linked();
    run(failed, 10, { type: "invitePreviewed", code: "ABCD2345", result: { ok: false, gone: false } });
    expect(failed.view().invite).toEqual({ mode: "join", code: "ABCD2345", preview: { state: "none" } });
    // Kept through a rejoin, shown when Main menu opens join mode.
    const r = flow({ rejoinToken: "rj" });
    run(r, 0, { type: "boot" }, { type: "inviteLink", code: "ABCD2345" });
    run(r, 5, { type: "invitePreviewed", code: "ABCD2345", result: OK }, { type: "rejoinRejected" }, { type: "mainMenu" });
    expect(r.view().invite).toEqual({ mode: "join", code: "ABCD2345", preview: { state: "ok", host: "neo", timeControl: "3+2" } });
  });

  test("F3 a gone invite in the menu leaves join mode with the note", () => {
    const f = linked();
    run(f, 10, { type: "invitePreviewed", code: "ABCD2345", result: GONE });
    const v = f.view();
    expect([v.stage, v.invite, v.note]).toEqual(["menu", null, "This invite has expired or was already used"]);
  });

  test("F4 gone while rejoining drops it quietly; gone with the join in flight is ignored", () => {
    const r = flow({ rejoinToken: "rj" });
    run(r, 0, { type: "boot" }, { type: "inviteLink", code: "ABCD2345" });
    run(r, 5, { type: "invitePreviewed", code: "ABCD2345", result: GONE });
    expect([r.view().stage, r.view().invite, r.view().note]).toEqual(["rejoining", null, ""]);
    const joining = linked();
    run(joining, 5, { type: "joinInvite", name: "bob" });
    run(joining, 6, { type: "invitePreviewed", code: "ABCD2345", result: GONE });
    expect([joining.view().stage, joining.view().invite]).toEqual(["queued", { mode: "join", code: "ABCD2345", preview: LOADING }]);
  });

  test("F5 answers for another code, or after Dismiss, are ignored", () => {
    const f = linked();
    run(f, 10, { type: "invitePreviewed", code: "ZZZZ2345", result: GONE });
    expect(f.view().invite).toEqual({ mode: "join", code: "ABCD2345", preview: LOADING });
    run(f, 20, { type: "dismissInvite" }, { type: "invitePreviewed", code: "ABCD2345", result: OK });
    expect([f.view().invite, f.view().note]).toEqual([null, ""]);
  });

  test("F7 an expired login while joining keeps the preview", () => {
    const f = linked({ auth: NEO });
    run(f, 5, { type: "invitePreviewed", code: "ABCD2345", result: OK });
    run(f, 10, { type: "joinInvite", name: "" }, { type: "authFailed" });
    expect(f.view().invite).toEqual({ mode: "join", code: "ABCD2345", preview: { state: "ok", host: "neo", timeControl: "3+2" } });
  });
});

describe("practice range (plan practice-range F1–F7, F9)", () => {
  const STATS = { shots: 12, hits: 7, lastTtkMs: 1240, bestTtkMs: 1100 };

  /** On the Practice page with the socket open. */
  function onPage(stored: Partial<Stored> = {}): ClientFlow {
    const f = booted({ name: "neo", ...stored }, true);
    run(f, 0, { type: "openPage", page: "practice" });
    return f;
  }

  /** Practicing as a rook in Crossroads. */
  function practicing(): ClientFlow {
    const f = onPage();
    run(f, 0, { type: "startPractice", name: "neo", piece: "rook", arena: "crossroads" }, { type: "practiceStarted" });
    return f;
  }

  test("F1 the Practice page shows the stored piece and arena, or pawn and Random", () => {
    const f = onPage();
    expect([f.view().stage, f.view().screen]).toEqual(["menu", "practice"]);
    expect(f.view().practice).toMatchObject({ piece: "pawn", arena: null, stats: null, mode: "static" });
    const stored = onPage({ practicePiece: "queen", practiceArena: "monolith" });
    expect(stored.view().practice).toMatchObject({ piece: "queen", arena: "monolith" });
    const bad = onPage({ practicePiece: "dragon" });
    expect(bad.view().practice.piece).toBe("pawn");
  });

  test("F2 Start practice sends start_practice and remembers the choice", () => {
    const f = onPage();
    expect(run(f, 10, { type: "startPractice", name: "neo", piece: "rook", arena: "crossroads" })).toEqual([
      { type: "persist", key: "practicePiece", value: "rook" },
      { type: "persist", key: "practiceArena", value: "crossroads" },
      { type: "send", msg: { type: "start_practice", name: "neo", piece: "rook", arena: "crossroads" } },
    ]);
    expect([f.view().stage, f.view().screen]).toEqual(["practiceStarting", "practice"]);
    const offline = booted({ name: "neo", auth: NEO });
    run(offline, 0, { type: "openPage", page: "practice" });
    expect(run(offline, 10, { type: "startPractice", name: "", piece: "pawn", arena: null })).toContainEqual({ type: "reconnect" });
    expect(run(offline, 20, { type: "socketOpen" })).toEqual([
      { type: "send", msg: { type: "start_practice", name: "", token: "tok-neo", piece: "pawn", arena: null } },
    ]);
    const badName = onPage();
    expect(run(badName, 10, { type: "startPractice", name: "a<b>", piece: "rook", arena: null })).toEqual([]);
  });

  test("F3 practice_started goes into the game", () => {
    const f = practicing();
    expect([f.view().stage, f.view().screen]).toEqual(["practice", null]);
  });

  test("F4 stats reach the view", () => {
    const f = practicing();
    run(f, 10, { type: "practiceStats", ...STATS });
    expect(f.view().practice.stats).toEqual(STATS);
  });

  test("F5 Leave practice sends leave_practice; its end goes back to the page with the stats cleared", () => {
    const f = practicing();
    run(f, 10, { type: "practiceStats", ...STATS });
    expect(run(f, 20, { type: "leavePractice" })).toEqual([{ type: "send", msg: { type: "leave_practice" } }]);
    run(f, 30, { type: "practiceEnded" });
    expect([f.view().stage, f.view().screen, f.view().practice.stats]).toEqual(["menu", "practice", null]);
  });

  test("F6 a dropped socket while practicing goes back to the page", () => {
    const f = practicing();
    run(f, 10, { type: "practiceStats", ...STATS });
    expect(run(f, 20, { type: "socketClosed" })).toContainEqual({ type: "resetGame" });
    const v = f.view();
    expect([v.stage, v.screen, v.note, v.practice.stats]).toEqual(["menu", "practice", "Connection lost", null]);
  });

  test("F7 M toggles the dummy between static and strafe", () => {
    const f = practicing();
    expect(run(f, 10, { type: "togglePracticeMode" })).toEqual([{ type: "send", msg: { type: "set_practice_mode", mode: "strafe" } }]);
    expect(f.view().practice.mode).toBe("strafe");
    expect(run(f, 20, { type: "togglePracticeMode" })).toEqual([{ type: "send", msg: { type: "set_practice_mode", mode: "static" } }]);
    expect(run(onPage(), 0, { type: "togglePracticeMode" })).toEqual([]);
  });

  test("F9 a refused start goes back to the page with a note", () => {
    const err = onPage();
    run(err, 10, { type: "startPractice", name: "neo", piece: "rook", arena: "nowhere" }, { type: "serverError", message: "unknown arena" });
    expect([err.view().stage, err.view().screen, err.view().note]).toEqual(["menu", "practice", "Couldn't start practice"]);
    const expired = onPage({ auth: NEO });
    run(expired, 10, { type: "startPractice", name: "", piece: "rook", arena: null }, { type: "authFailed" });
    expect([expired.view().stage, expired.view().screen, expired.view().account, expired.view().note]).toEqual(["menu", "practice", null, en.account.expired]);
    const dropped = onPage();
    run(dropped, 10, { type: "startPractice", name: "neo", piece: "rook", arena: null }, { type: "socketClosed" });
    expect([dropped.view().screen, dropped.view().note]).toEqual(["practice", "Connection lost"]);
    // An error outside a start does nothing.
    const idle = onPage();
    run(idle, 10, { type: "serverError", message: "not queued" });
    expect(idle.view().note).toBe("");
  });
});

describe("play a bot (plan bot U1, U2, U4)", () => {
  const overBot: FlowEvent = { type: "gameOver", text: "You win — checkmate", record: { won: 0, lost: 0 } };
  const startedBot: FlowEvent = { type: "matchStarted", side: "white", opponentName: "Bot (Hard)", rejoinToken: "rj", timeControl: "3+2" };

  test("U4 the difficulty: Normal by default, a stored one kept, junk ignored; a change is saved", () => {
    expect(booted().view().botDifficulty).toBe("normal");
    expect(booted({ botDifficulty: "hard" }).view().botDifficulty).toBe("hard");
    expect(booted({ botDifficulty: "insane" }).view().botDifficulty).toBe("normal");
    const f = booted();
    expect(run(f, 0, { type: "botDifficulty", level: "easy" })).toEqual([{ type: "persist", key: "botDifficulty", value: "easy" }]);
    expect(f.view().botDifficulty).toBe("easy");
    expect(run(f, 0, { type: "botDifficulty", level: "easy" })).toEqual([]);
  });

  test("U1 Play vs bot sends play_bot with the name or the token, the time control and the difficulty", () => {
    const guest = booted({ timeControl: "3+2", botDifficulty: "hard" }, true);
    expect(run(guest, 0, { type: "playBot", name: "neo" })).toEqual([
      { type: "persist", key: "name", value: "neo" },
      { type: "send", msg: { type: "play_bot", name: "neo", time_control: "3+2", difficulty: "hard" } },
    ]);
    expect(guest.view().stage).toBe("queued");
    run(guest, 0, startedBot);
    expect(guest.view().stage).toBe("splash");
    const account = booted({ auth: NEO }, true);
    expect(run(account, 0, { type: "playBot", name: "" }).filter((c) => c.type === "send")).toEqual([
      { type: "send", msg: { type: "play_bot", name: "", token: "tok-neo", time_control: "10+0", difficulty: "normal" } },
    ]);
  });

  test("U2 Play again after a bot match plays the bot again; after Enter arena it queues", () => {
    const f = booted({ botDifficulty: "easy" }, true);
    run(f, 0, { type: "playBot", name: "neo" }, startedBot, overBot);
    const again = run(f, 0, { type: "playAgain" }).filter((c) => c.type === "send");
    expect(again).toEqual([{ type: "send", msg: { type: "play_bot", name: "neo", time_control: "10+0", difficulty: "easy" } }]);
    run(f, 0, startedBot, overBot, { type: "mainMenu" }, { type: "play", name: "neo" }, startedBot, overBot);
    const queued = run(f, 0, { type: "playAgain" }).filter((c) => c.type === "send");
    expect(queued).toEqual([{ type: "send", msg: { type: "join", name: "neo", time_control: "10+0" } }]);
  });
});

describe("server restart (plan server-restart F1)", () => {
  const restarting = (endsIn: number): FlowEvent => ({ type: "serverRestarting", endsInMs: endsIn });

  test("in the menu: the note, and nothing new is sent until the next socket open", () => {
    const f = booted({}, true);
    run(f, 1000, restarting(300_000));
    expect(f.view().note).toBe(en.flow.restarting);
    expect(f.view().restartEndsAt).toBe(301_000);
    for (const e of [
      { type: "play", name: "neo" },
      { type: "playBot", name: "neo" },
      { type: "createInvite", name: "neo" },
    ] as FlowEvent[]) {
      expect(types(run(f, 2000, e)).filter((t) => t === "send" || t === "reconnect")).toEqual([]);
      expect([f.view().stage, f.view().note]).toEqual(["menu", en.flow.restarting]);
    }
    run(f, 3000, { type: "socketClosed" }, { type: "socketOpen" });
    expect(f.view().restartEndsAt).toBeNull();
    expect(run(f, 4000, { type: "play", name: "neo" })).toContainEqual({
      type: "send",
      msg: { type: "join", name: "neo", time_control: "10+0" },
    });
  });

  test("in a match: the banner's deadline, the match goes on", () => {
    const f = playing();
    run(f, 1000, restarting(60_000));
    expect([f.view().stage, f.view().restartEndsAt]).toEqual(["inMatch", 61_000]);
  });
});
