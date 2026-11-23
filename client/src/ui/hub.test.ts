import { describe, expect, test } from "vitest";
import type { AccountSummary } from "../net/protocol";
import { coversGame, header, hubBar, loginFocus, page } from "./hub";

const PAGES = ["menu", "profile", "history", "howto", "settings"];

describe("hubBar (plan player-hub P6)", () => {
  test("logged in, every hub page shows the bar with itself current", () => {
    for (const page of PAGES) expect(hubBar(page, true)).toEqual({ visible: true, current: page });
  });

  test("guests never see it, nor does anyone outside the hub", () => {
    for (const page of PAGES) expect(hubBar(page, false)).toEqual({ visible: false, current: null });
    for (const screen of ["matchmaking", "splash", "rejoining", null]) {
      expect(hubBar(screen, true)).toEqual({ visible: false, current: null });
    }
  });
});

describe("coversGame (plan player-hub P8)", () => {
  test("menu pages, matchmaking and the splash are full pages: the board is not shown", () => {
    for (const screen of ["menu", "profile", "history", "howto", "settings", "matchmaking", "splash"]) {
      expect(coversGame(screen)).toBe(true);
    }
  });

  test("in a match (no screen) or rejoining it, the game shows", () => {
    expect(coversGame(null)).toBe(false);
    expect(coversGame("rejoining")).toBe(false);
  });
});

const NEO: AccountSummary = { username: "neo", matches_played: 3, matches_won: 2, rating: 1210 };
const GUEST_ITEMS = ["play", "howto", "settings"];
const ACCOUNT_ITEMS = ["play", "profile", "history", "howto", "settings"];
const HIDDEN = { visible: false, items: [], current: null, locked: false };

describe("header (plan menu-redesign D2)", () => {
  test("H1: a guest on the Play page", () => {
    expect(header("menu", null)).toEqual({ visible: true, items: GUEST_ITEMS, current: "play", locked: false });
  });

  test("H2: an account on its Profile page", () => {
    expect(header("profile", NEO)).toEqual({ visible: true, items: ACCOUNT_ITEMS, current: "profile", locked: false });
  });

  test("H3: searching shows Play, locked, for guests and accounts", () => {
    expect(header("matchmaking", null)).toEqual({ visible: true, items: GUEST_ITEMS, current: "play", locked: true });
    expect(header("matchmaking", NEO)).toEqual({ visible: true, items: ACCOUNT_ITEMS, current: "play", locked: true });
  });

  test("H4: hidden over the splash, rejoining and the game", () => {
    for (const screen of ["splash", "rejoining", null] as const) {
      expect(header(screen, null)).toEqual(HIDDEN);
      expect(header(screen, NEO)).toEqual(HIDDEN);
    }
  });

  test("H5: How to play, Settings and History are current on their own page", () => {
    for (const screen of ["howto", "settings", "history"] as const) expect(header(screen, NEO).current).toBe(screen);
  });

  test("H8: a guest on an account page: guest items, nothing current", () => {
    for (const screen of ["profile", "history"] as const) {
      expect(header(screen, null)).toEqual({ visible: true, items: GUEST_ITEMS, current: null, locked: false });
    }
  });
});

describe("page (plan menu-redesign H6)", () => {
  test("the Play page shows for menu and searching; pages for themselves; nothing otherwise", () => {
    expect([page("menu"), page("matchmaking")]).toEqual(["play", "play"]);
    for (const screen of ["profile", "history", "howto", "settings"] as const) expect(page(screen)).toBe(screen);
    expect([page("splash"), page("rejoining"), page(null)]).toEqual([null, null, null]);
  });
});

describe("loginFocus (plan menu-redesign D17)", () => {
  test("L1: pending, a guest on the Play page: focus", () => {
    expect(loginFocus(true, "menu", null)).toBe(true);
  });

  test("L2: not the Play page, or logged in: no focus", () => {
    expect(loginFocus(true, "howto", null)).toBe(false);
    expect(loginFocus(true, "menu", NEO)).toBe(false);
  });

  test("L3: nothing pending: no focus", () => {
    expect(loginFocus(false, "menu", null)).toBe(false);
  });
});
