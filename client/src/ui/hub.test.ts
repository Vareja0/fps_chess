import { describe, expect, test } from "vitest";
import { hubBar } from "./hub";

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
