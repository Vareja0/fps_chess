// The page's CSS against the board themes (plan board-themes U3b, U4):
// reads client/index.html (Vitest runs in Node).
import { readFileSync } from "node:fs";
import { describe, expect, test } from "vitest";
import { themeById, uiVars } from "./theme";

const html = readFileSync(new URL("../../index.html", import.meta.url), "utf8");
const style = html.slice(html.indexOf("<style>"), html.indexOf("</style>"));
const rootStart = style.indexOf(":root {");
const rootEnd = style.indexOf("}", rootStart);
/** The `:root` block's `--name: value;` pairs, comments skipped. */
const root = new Map(
  [...style.slice(rootStart, rootEnd).replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]),
);

describe("Crypt is today's page (plan board-themes U3b)", () => {
  test("the :root block parsed whole, with the fixed colours pinned", () => {
    expect(root.size).toBeGreaterThan(30);
    expect([root.get("--danger"), root.get("--ink"), root.get("--gold")]).toEqual(["#ff2a4a", "#050408", "#ffa62b"]);
  });

  test("every variable uiVars sets is defined in :root with Crypt's value", () => {
    for (const [name, value] of Object.entries(uiVars(themeById("crypt")))) {
      expect(root.get(name), name).toBe(value);
    }
  });
});

describe("the CSS reads every themed colour from a variable (plan board-themes U4)", () => {
  /** The fixed colours of D10: the same in every theme. */
  const FIXED = new Set(["#fff", "#000", "#3dffa0", "#157a55", "#9c6a0f", "#1d1233"]);
  const FIXED_RGBA = [/^rgba\(200, 10, 40,/, /^rgba\(120, 14, 32,/, /^rgba\(230, 224, 238,/];
  const rest = style.slice(rootEnd + 1).replace(/\/\*[\s\S]*?\*\//g, "");
  /** Declaration values only (after `:` up to `;` or `}`), so `#id` selectors never match. */
  const values = [...rest.matchAll(/:\s*([^;{}]+)[;}]/g)].map((m) => m[1]);

  test("no colour literal outside :root except the fixed ones", () => {
    const literals = values.flatMap((v) => [...v.matchAll(/#[0-9a-fA-F]{3,8}\b|rgba?\([^)]*\)|hsla?\([^)]*\)/g)].map((m) => m[0]));
    const themed = literals.filter((c) => !FIXED.has(c.toLowerCase()) && !FIXED_RGBA.some((re) => re.test(c)));
    expect(themed).toEqual([]);
  });

  test("no inline style attribute in the page body", () => {
    expect(html.slice(html.indexOf("</style>"))).not.toMatch(/\sstyle="/);
  });

  test("every var() without a fallback is defined in :root", () => {
    const used = new Set([...rest.matchAll(/var\((--[\w-]+)\)/g)].map((m) => m[1]));
    expect([...used].filter((name) => !root.has(name))).toEqual([]);
  });
});

describe("the derived tints (plan board-themes D14)", () => {
  const mix = (a: number, b: number, p: number) =>
    [16, 8, 0].map((s) => Math.round(((a >> s) & 0xff) * p + ((b >> s) & 0xff) * (1 - p)));
  const near = (got: number[], want: number) =>
    got.every((v, i) => Math.abs(v - ((want >> [16, 8, 0][i]) & 0xff)) <= 4);
  const ui = themeById("crypt").ui;

  test("in Crypt they land within 4/255 of the colours they replaced", () => {
    expect(near(mix(ui.focus, ui.field, 0.14), 0x122a33)).toBe(true);
    expect(near(mix(ui.focus, 0xffffff, 0.3), 0xbff4ff)).toBe(true);
    expect(near(mix(ui.focus, 0xffffff, 0.6), 0x7fe8ff)).toBe(true);
    expect(near(mix(ui.line, ui.muted, 0.66), 0x5a4f6e)).toBe(true);
  });

  test("every color-mix in the CSS is well formed: in srgb, two operands with a percentage", () => {
    const mixes = [...style.matchAll(/color-mix\(([^()]*(?:\([^()]*\)[^()]*)*)\)/g)].map((m) => m[1]);
    expect(mixes.length).toBeGreaterThan(0);
    for (const m of mixes) expect(m).toMatch(/^in srgb, [^,]+ \d+%, [^,]+$/);
  });
});
