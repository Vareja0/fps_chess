import { describe, expect, test } from "vitest";
import { blend, deltaE, EFFECTS, PALETTE } from "./palette";
import { themeById } from "./theme";

/** The default board theme: the dark look (#32) is checked on its colours. */
const CRYPT = themeById("crypt");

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

// The highlights over the squares are checked for every board theme in theme.test.ts.

describe("dark look (issue #32)", () => {
  /** CIE L* lightness, 0 black to 100 white. */
  const lightness = (c: number) => deltaE(c, 0x000000);

  test("the world is dark: background, frame and squares stay low in lightness", () => {
    expect(lightness(PALETTE.background)).toBeLessThan(10);
    expect(lightness(CRYPT.frame)).toBeLessThan(15);
    expect(lightness(CRYPT.darkSquare)).toBeLessThan(20);
    expect(lightness(CRYPT.lightSquare)).toBeLessThan(40);
    expect(lightness(PALETTE.arenaFloor)).toBeLessThan(25);
  });

  test("both sides' pieces read on both squares and against each other", () => {
    for (const piece of [CRYPT.whitePiece, CRYPT.blackPiece]) {
      for (const square of [CRYPT.lightSquare, CRYPT.darkSquare]) {
        expect(deltaE(piece, square)).toBeGreaterThanOrEqual(30);
      }
    }
    expect(deltaE(CRYPT.whitePiece, CRYPT.blackPiece)).toBeGreaterThanOrEqual(50);
  });

  test("arena model roles step up in lightness: seam < floor, wall < trim < cover (arena-model D7)", () => {
    expect(lightness(PALETTE.arenaSeam)).toBeLessThan(lightness(PALETTE.arenaFloor));
    expect(lightness(PALETTE.arenaWall)).toBeLessThan(lightness(PALETTE.arenaTrim));
    expect(lightness(PALETTE.arenaTrim)).toBeLessThan(lightness(PALETTE.arenaCover));
  });
});

describe("gunfire effects (plan gunfire-effects M2)", () => {
  test("the flash, tracer, spark and smoke colours read on the arena floor and walls", () => {
    expect(Object.keys(EFFECTS).sort()).toEqual(["dust", "flash", "flashCore", "flashMid", "smoke", "spark", "tracer"]);
    for (const [name, color] of Object.entries(EFFECTS)) {
      const min = name === "smoke" || name === "dust" ? 15 : 30; // smoke and dust are muted clouds
      for (const under of [PALETTE.arenaFloor, PALETTE.arenaWall]) {
        expect(deltaE(color, under), name).toBeGreaterThanOrEqual(min);
      }
    }
  });
});

describe("walk dust (plan walk-dust W8)", () => {
  test("dust is a near-white cloud, far lighter than gunsmoke", () => {
    expect(deltaE(EFFECTS.dust, 0x000000)).toBeGreaterThan(90);
    expect(deltaE(EFFECTS.dust, 0x000000)).toBeGreaterThan(deltaE(EFFECTS.smoke, 0x000000));
  });
});
