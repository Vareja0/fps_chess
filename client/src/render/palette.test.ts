import { describe, expect, test } from "vitest";
import { blend, deltaE, HIGHLIGHT, PALETTE, TARGET_OPACITY, TILE_OPACITY } from "./palette";

describe("blend", () => {
  test("mixes per channel at the given opacity", () => {
    expect(blend(0xff0000, 0x0000ff, 0.5)).toBe(0x800080);
    expect(blend(0xff0000, 0x0000ff, 1)).toBe(0xff0000);
    expect(blend(0xff0000, 0x0000ff, 0)).toBe(0x0000ff);
    // Each channel on its own: 0.25*ff+0.75*10, 0.25*80+0.75*20, 0.25*40+0.75*30.
    expect(blend(0xff8040, 0x102030, 0.25)).toBe(0x4c3834);
  });
});

describe("deltaE", () => {
  test("is 0 for one colour and about 100 for white against black", () => {
    expect(deltaE(0x7fa65a, 0x7fa65a)).toBe(0);
    expect(deltaE(0xffffff, 0x000000)).toBeCloseTo(100, 0);
  });
});

describe("highlights", () => {
  const squares = { light: PALETTE.lightSquare, dark: PALETTE.darkSquare };
  const tints = [
    ["check", HIGHLIGHT.check, TILE_OPACITY],
    ["selected", HIGHLIGHT.selected, TILE_OPACITY],
    ["last move", HIGHLIGHT.lastMove, TILE_OPACITY],
    ["target", HIGHLIGHT.target, TARGET_OPACITY],
  ] as const;
  for (const [name, color, opacity] of tints) {
    for (const [square, under] of Object.entries(squares)) {
      test(`${name} stands out on a ${square} square`, () => {
        expect(deltaE(blend(color, under, opacity), under)).toBeGreaterThanOrEqual(30);
      });
    }
  }
});
