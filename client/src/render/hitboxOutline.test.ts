import { describe, expect, test } from "vitest";
import { hitboxFor, hitboxOutline } from "./hitboxOutline";

/** The outline's points as [x, y, z] triples. */
function points(a: Float32Array): number[][] {
  const out: number[][] = [];
  for (let i = 0; i < a.length; i += 3) out.push([a[i], a[i + 1], a[i + 2]]);
  return out;
}

describe("hitboxOutline", () => {
  const seg = { bottom: 0, top: 1, rx: 0.5, rz: 0.25 };

  test("V1: rings on the ellipse at the bottom and top, four vertical edges", () => {
    const pts = points(hitboxOutline([seg]));
    expect(pts.length % 2).toBe(0); // line-segment pairs
    const rings: number[][][] = [];
    const verticals: number[][][] = [];
    for (let i = 0; i < pts.length; i += 2) {
      const [a, b] = [pts[i], pts[i + 1]];
      (a[1] === b[1] ? rings : verticals).push([a, b]);
    }
    for (const [a, b] of rings) {
      for (const p of [a, b]) {
        expect([0, 1]).toContain(p[1]);
        expect(Math.abs((p[0] / 0.5) ** 2 + (p[2] / 0.25) ** 2 - 1)).toBeLessThan(1e-6);
      }
    }
    expect(rings.length).toBeGreaterThanOrEqual(2 * 16);
    const ends = verticals.map(([a, b]) => [a[0], a[2], Math.min(a[1], b[1]), Math.max(a[1], b[1])].map((v) => +v.toFixed(6)));
    expect(ends).toEqual(
      expect.arrayContaining([
        [0.5, 0, 0, 1],
        [-0.5, 0, 0, 1],
        [0, 0.25, 0, 1],
        [0, -0.25, 0, 1],
      ]),
    );
    expect(ends).toHaveLength(4);
  });

  test("V2: nothing for no segments; twice the lines for two", () => {
    expect(hitboxOutline([])).toHaveLength(0);
    const one = hitboxOutline([seg]).length;
    expect(hitboxOutline([seg, { ...seg, bottom: 1, top: 1.8 }])).toHaveLength(2 * one);
  });
});

test("the debug view draws each piece's generated hitbox, feet to top", () => {
  for (const kind of ["pawn", "knight", "bishop", "rook", "queen", "king"] as const) {
    const h = hitboxFor(kind);
    expect(h[0].bottom, kind).toBe(0);
    expect(h[h.length - 1].top, kind).toBe(1.8);
  }
  const head = hitboxFor("knight").find((s) => s.bottom <= 1.0 && 1.0 < s.top)!;
  expect(head.rz).toBeGreaterThan(head.rx + 0.1);
});
