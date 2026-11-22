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
