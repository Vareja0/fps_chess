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
  test("every variable uiVars sets is defined in :root with Crypt's value", () => {
    for (const [name, value] of Object.entries(uiVars(themeById("crypt")))) {
      expect(root.get(name), name).toBe(value);
    }
  });
});
