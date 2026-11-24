import { describe, expect, test } from "vitest";
import { blend, deltaE, EFFECTS, HIGHLIGHT, PALETTE, TARGET_OPACITY, TILE_OPACITY } from "./palette";
import { applyUiVars, cssHex, DEFAULT_THEME_ID, kitColor, THEMES, themeById, uiVars } from "./theme";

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

/** WCAG 2 contrast ratio between two `0xRRGGBB` colours. */
function contrast(a: number, b: number): number {
  const lum = (c: number) => {
    const [r, g, bl] = [16, 8, 0].map((s) => {
      const v = ((c >> s) & 0xff) / 255;
      return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
  };
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

describe("UI colours (plan board-themes D11, U1)", () => {
  test("U1 every theme has all 15 UI colours; Crypt's are today's", () => {
    for (const t of THEMES) expect(Object.keys(t.ui)).toHaveLength(15);
    expect(themeById("crypt").ui).toEqual({
      bg: 0x0b0a10, panel: 0x15121c, panel2: 0x1f1a29, line: 0x3a3349, text: 0xe6e0ee, muted: 0x9a90ad,
      accent: 0xff2a4a, accentHi: 0xff5068, accentInk: 0x050408, accentEdge: 0xa3142c, focus: 0x2ad8ff,
      hover: 0x2a1f2e, field: 0x0e0c14, sideWhite: 0xd8cfbd, sideBlack: 0x6e2a3a,
    });
  });
});

// U2 (D12): every theme's UI stays readable.
describe.each(THEMES)("$name UI stays readable", ({ ui }) => {
  test("text and muted text on every surface ≥ 4.5:1", () => {
    for (const fg of [ui.text, ui.muted]) {
      for (const bg of [ui.bg, ui.panel, ui.panel2, ui.hover, ui.field]) {
        expect(contrast(fg, bg), `${fg.toString(16)} on ${bg.toString(16)}`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  test("button text on the action colour ≥ 4.5:1; the action on the background ≥ 3:1", () => {
    expect(contrast(ui.accentInk, ui.accent)).toBeGreaterThanOrEqual(4.5);
    expect(contrast(ui.accentInk, ui.accentHi)).toBeGreaterThanOrEqual(4.5);
    expect(contrast(ui.accent, ui.bg)).toBeGreaterThanOrEqual(3);
  });

  test("white hover text reads on the hover and card surfaces ≥ 4.5:1", () => {
    for (const bg of [ui.hover, ui.panel2]) expect(contrast(0xffffff, bg)).toBeGreaterThanOrEqual(4.5);
  });

  test("the selection colour stands out on the panels ≥ 3:1", () => {
    for (const bg of [ui.panel, ui.panel2]) expect(contrast(ui.focus, bg)).toBeGreaterThanOrEqual(3);
  });

  test("the UI side colours read on the panels and against each other (ΔE ≥ 30)", () => {
    for (const side of [ui.sideWhite, ui.sideBlack]) {
      for (const bg of [ui.panel, ui.panel2]) expect(deltaE(side, bg)).toBeGreaterThanOrEqual(30);
    }
    expect(deltaE(ui.sideWhite, ui.sideBlack)).toBeGreaterThanOrEqual(30);
  });
});

describe("uiVars (plan board-themes D11, U3)", () => {
  test("U3 the 26 CSS variables of the mapping, from the theme's UI colours", () => {
    const vars = uiVars(themeById("green"));
    expect(Object.keys(vars).sort()).toEqual(
      [
        "--bg", "--m-bg", "--panel", "--m-header", "--m-card", "--panel-2", "--m-card-2", "--line", "--m-line",
        "--text", "--m-text", "--muted", "--m-muted", "--accent", "--m-accent", "--m-accent-hi", "--m-accent-ink",
        "--m-accent-edge", "--accent-2", "--m-focus", "--m-eyebrow", "--hover", "--input-bg", "--m-field",
        "--side-white", "--side-black",
      ].sort(),
    );
    expect([vars["--bg"], vars["--m-bg"]]).toEqual(["#312e2b", "#312e2b"]);
    expect([vars["--accent"], vars["--m-accent"]]).toEqual(["#81b64c", "#81b64c"]);
    expect([vars["--accent-2"], vars["--m-focus"], vars["--m-eyebrow"]]).toEqual(["#f6e65a", "#f6e65a", "#f6e65a"]);
    expect([vars["--m-accent-hi"], vars["--m-accent-edge"], vars["--side-black"]]).toEqual(["#95c95f", "#5d8a32", "#8b8987"]);
  });
});

describe("applyUiVars (plan board-themes D13)", () => {
  test("sets all 26 variables; switching back to Crypt leaves Crypt's values", () => {
    const set = new Map<string, string>();
    const style = { setProperty: (name: string, value: string) => void set.set(name, value) };
    applyUiVars(style, themeById("green"));
    expect(set.size).toBe(26);
    expect(set.get("--m-accent")).toBe("#81b64c");
    applyUiVars(style, themeById("crypt"));
    expect(Object.fromEntries(set)).toEqual(uiVars(themeById("crypt")));
  });
});

describe("world colours (plan board-themes D16, W1)", () => {
  test("W1 every theme has all 12 world colours; Crypt's are today's scene colours", () => {
    for (const t of THEMES) expect(Object.keys(t.world)).toHaveLength(12);
    expect(themeById("crypt").world).toEqual({
      bg: 0x0b0a10, skyTop: 0x1d1233, skyHorizon: 0x0b0a10,
      floor: 0x24212e, wall: 0x2b2636, cover: 0x4b4560, trim: 0x3a3448, seam: 0x121018,
      skyFill: 0x6a5f90, groundFill: 0x120e18, key: 0xffe6d0, rim: 0x3ad6ff,
    });
  });

  test("kit tint: Crypt leaves kit colours exactly as authored; others blend toward their tint", () => {
    expect(kitColor(0x995545, themeById("crypt"))).toBe(0x995545);
    expect(kitColor(0x995545, themeById("classic"))).toBe(blend(0xb08a58, 0x995545, 0.35));
  });
});

// W2 (D17): every theme's world keeps the duel readable.
describe.each(THEMES)("$name world stays readable", (t) => {
  const w = t.world;
  const lightness = (c: number) => deltaE(c, 0x000000);

  test("arena parts step up in lightness: seam < floor, wall < trim < cover", () => {
    expect(lightness(w.seam)).toBeLessThan(lightness(w.floor));
    expect(lightness(w.wall)).toBeLessThan(lightness(w.trim));
    expect(lightness(w.trim)).toBeLessThan(lightness(w.cover));
  });

  test("shot effects read on the floor and walls", () => {
    for (const [name, color] of Object.entries(EFFECTS)) {
      if (name.endsWith("Ink") || name.startsWith("mark")) continue; // ink edges: the fill carries the contrast; marks: below (plan bullet-effects D11)
      const min = ["smoke", "dust", "chip", "dirt"].includes(name) ? 15 : 30; // muted clouds and debris
      for (const under of [w.floor, w.wall]) expect(deltaE(color, under), name).toBeGreaterThanOrEqual(min);
    }
  });

  test("both sides' duel bodies read on the floor, walls and cover (ΔE ≥ 25)", () => {
    for (const piece of [t.whitePiece, t.blackPiece]) {
      for (const under of [w.floor, w.wall, w.cover]) expect(deltaE(piece, under)).toBeGreaterThanOrEqual(25);
    }
  });

  test("the fog meets the sky at the horizon", () => {
    expect(w.bg).toBe(w.skyHorizon);
  });
});
