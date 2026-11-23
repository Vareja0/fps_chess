import { describe, expect, test } from "vitest";
import { blend, deltaE, HIGHLIGHT, PALETTE, TARGET_OPACITY, TILE_OPACITY } from "./palette";
import { cssHex, DEFAULT_THEME_ID, THEMES, themeById } from "./theme";

describe("board themes (plan board-themes D1, T1–T3)", () => {
  test("T1 five themes in Settings order", () => {
    expect(THEMES.map((t) => t.id)).toEqual(["crypt", "classic", "forest", "green", "contrast"]);
    expect(THEMES.map((t) => t.name)).toEqual(["Crypt", "Classic", "Forest", "Green", "High contrast"]);
    expect(DEFAULT_THEME_ID).toBe("crypt");
  });

  test("T2 Crypt is today's look", () => {
    const c = themeById("crypt");
    expect([c.whitePiece, c.blackPiece, c.lightSquare, c.darkSquare, c.frame]).toEqual([
      0xd8cfbd, 0x6e2a3a, 0x4a4560, 0x1c1924, 0x121018,
    ]);
  });

  test("T3 looked up by id; anything unknown is Crypt", () => {
    expect(themeById("forest").name).toBe("Forest");
    expect(themeById("nope").id).toBe("crypt");
    expect(themeById("").id).toBe("crypt");
  });

  test("T4b colours as CSS hex, zero-padded", () => {
    expect(cssHex(0x739552)).toBe("#739552");
    expect(cssHex(0x0a0a0a)).toBe("#0a0a0a");
    expect(cssHex(0)).toBe("#000000");
  });
});

// T4, T4c (D6): every theme keeps the board readable with the fixed highlights.
describe.each(THEMES)("$name stays readable", (t) => {
  const squares = { light: t.lightSquare, dark: t.darkSquare };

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

  test("both sides' pieces read on both squares (or by their outline), and against each other", () => {
    for (const piece of [t.whitePiece, t.blackPiece]) {
      for (const square of [t.lightSquare, t.darkSquare]) {
        const plain = deltaE(piece, square);
        const outlined = plain >= 15 && deltaE(PALETTE.outline, square) >= 50;
        expect(plain >= 30 || outlined, `${piece.toString(16)} on ${square.toString(16)}`).toBe(true);
      }
    }
    expect(deltaE(t.whitePiece, t.blackPiece)).toBeGreaterThanOrEqual(50);
  });

  test("the light and dark squares read as a checkerboard", () => {
    expect(deltaE(t.lightSquare, t.darkSquare)).toBeGreaterThanOrEqual(15);
  });

  test("the frame colour is none of the piece or square colours (its depth offset stays on the frame)", () => {
    expect([t.whitePiece, t.blackPiece, t.lightSquare, t.darkSquare]).not.toContain(t.frame);
  });
});
