import { describe, expect, test } from "vitest";
import type { PieceKind } from "../net/protocol";
import { headPath, KNIGHT_EYE } from "./pieceHeads";

describe("headPath (plan preview-knight D3)", () => {
  test("P1: the other heads are today's paths, whichever way the piece faces", () => {
    // Copied from boardSvg.ts before the move.
    const today: Record<Exclude<PieceKind, "knight">, [string, string]> = {
      pawn: ["M-7 -45a7 8 0 1 0 14 0a7 8 0 1 0 -14 0Z", "M-7 -25a7 8 0 1 0 14 0a7 8 0 1 0 -14 0Z"],
      rook: ["M-9 -39V-52h4v4h3v-4h4v4h3v-4h4V-39Z", "M-9 -19V-32h4v4h3v-4h4v4h3v-4h4V-19Z"],
      bishop: ["M-7 -39Q-9 -51 0 -59Q9 -51 7 -39Z", "M-7 -19Q-9 -31 0 -39Q9 -31 7 -19Z"],
      queen: ["M-8 -39L-10 -52L-4 -46L0 -56L4 -46L10 -52L8 -39Z", "M-8 -19L-10 -32L-4 -26L0 -36L4 -26L10 -32L8 -19Z"],
      king: [
        "M-7 -39L-9 -51H9L7 -39Z M-1.5 -51V-61H1.5V-51Z M-5 -58H5V-55H-5Z",
        "M-7 -19L-9 -31H9L7 -19Z M-1.5 -31V-41H1.5V-31Z M-5 -38H5V-35H-5Z",
      ],
    };
    for (const [kind, [at39, at19]] of Object.entries(today) as [PieceKind, [string, string]][]) {
      for (const facing of [1, -1] as const) {
        expect(headPath(kind, -39, facing), kind).toBe(at39);
        expect(headPath(kind, -19, facing), kind).toBe(at19);
      }
    }
  });
});

type Pt = [number, number];

/** The points of a path of M/L/Q commands (control points included), in order. */
function points(d: string): Pt[] {
  expect(d).toMatch(/^M[-\d. MLQZ]*Z$/);
  const nums = d.replace(/[MLQZ]/g, " ").trim().split(/\s+/).map(Number);
  const out: Pt[] = [];
  for (let i = 0; i < nums.length; i += 2) out.push([nums[i] + 0, nums[i + 1] + 0]);
  return out;
}

/** Do segments ab and cd cross (sharing only an endpoint does not count)? */
function cross(a: Pt, b: Pt, c: Pt, d: Pt): boolean {
  const o = (p: Pt, q: Pt, r: Pt) => Math.sign((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]));
  return o(a, b, c) * o(a, b, d) < 0 && o(c, d, a) * o(c, d, b) < 0;
}

/** Is `p` inside the closed polygon `poly` (even-odd)? */
function inside(p: Pt, poly: Pt[]): boolean {
  let n = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [a, b] = [poly[i], poly[j]];
    if (a[1] > p[1] !== b[1] > p[1] && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0]) n = !n;
  }
  return n;
}

describe("the knight (plan preview-knight D1)", () => {
  const top = -39; // ignored: the knight is its whole body
  const right = points(headPath("knight", top, 1));

  test("P2: the chess set's knight from the side, looking right, standing on the base", () => {
    for (const [x, y] of right) {
      expect(Math.abs(x)).toBeLessThanOrEqual(18);
      expect(y).toBeLessThanOrEqual(-4);
    }
    expect(Math.min(...right.map(([, y]) => y))).toBe(-49); // as tall as the piece
    const bottom = right.filter(([, y]) => y > -6);
    for (const [x] of bottom) expect(Math.abs(x)).toBeLessThanOrEqual(13); // on the base's rim
    const muzzle = right.reduce((a, b) => (b[0] > a[0] ? b : a));
    const nape = right.reduce((a, b) => (b[0] < a[0] ? b : a));
    expect(muzzle[0]).toBeGreaterThanOrEqual(15);
    expect(muzzle[1]).toBeGreaterThan(-34);
    expect(muzzle[1]).toBeLessThan(-22);
    expect(nape[0]).toBeLessThanOrEqual(-13);
    // The notch under the jaw: below the muzzle the outline comes back in.
    const jaw = right.filter(([, y]) => y > muzzle[1] && y < muzzle[1] + 8);
    expect(Math.min(...jaw.map(([x]) => x))).toBeLessThan(muzzle[0] - 8);
  });

  test("P3: facing -1 mirrors it", () => {
    const left = points(headPath("knight", top, -1));
    expect(left).toEqual(right.map(([x, y]) => [-x + 0, y]));
  });

  test("P4: the outline does not cross itself", () => {
    const n = right.length;
    for (let i = 0; i < n; i++) {
      for (let j = i + 2; j < n; j++) {
        if (i === 0 && j === n - 1) continue; // the closing edge's neighbours
        expect(cross(right[i], right[(i + 1) % n], right[j], right[(j + 1) % n]), `${i} ${j}`).toBe(false);
      }
    }
  });

  test("P5: the eye is inside the head, both ways", () => {
    const left = points(headPath("knight", top, -1));
    expect(inside([KNIGHT_EYE.x, KNIGHT_EYE.y], right)).toBe(true);
    expect(inside([-KNIGHT_EYE.x, KNIGHT_EYE.y], left)).toBe(true);
    expect(KNIGHT_EYE.y).toBeLessThan(-34); // above the muzzle: in the head
  });
});
