import { describe, expect, test } from "vitest";
import { ClientFlow, type Command, type FlowEvent, type Stored } from "./clientFlow";
import type { Auth } from "../net/auth";

// Plan client-flow: every behaviour through dispatch / view.

const NEO: Auth = { token: "tok-neo", account: { username: "neo", matches_played: 3, matches_won: 2, rating: 1216 } };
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
    expect(run(f, 0, { type: "socketClosed", inDuel: false, record: { won: 0, lost: 0 } })).toEqual([]);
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
