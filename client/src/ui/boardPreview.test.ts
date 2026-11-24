import { describe, expect, test } from "vitest";
import { boardPreview } from "./boardPreview";

const BACK = ["rook", "knight", "bishop", "queen", "king", "bishop", "knight", "rook"];
const mean = (xs: number[]) => xs.reduce((a, b) => a + b, 0) / xs.length;

describe("boardPreview (plan menu-redesign D8)", () => {
  test("B1: 64 squares alternating, 32 pieces in the starting position", () => {
    const { squares, pieces } = boardPreview(false);
    expect(squares).toHaveLength(64);
    expect(squares.filter((s) => s.dark)).toHaveLength(32);
    for (let r = 0; r < 8; r++) for (let c = 0; c < 7; c++) expect(squares[r * 8 + c].dark).not.toBe(squares[r * 8 + c + 1].dark);
    expect(pieces).toHaveLength(32);
    for (const white of [true, false]) {
      const side = pieces.filter((p) => p.white === white);
      expect(side).toHaveLength(16);
      expect(side.filter((p) => p.kind === "pawn")).toHaveLength(8);
      const back = side.filter((p) => p.kind !== "pawn").sort((a, b) => a.x - b.x); // one row: x grows with col
      expect(back.map((p) => p.kind)).toEqual(BACK);
    }
  });

  test("B2: pieces come back to front, flipped or not", () => {
    for (const flipped of [false, true]) {
      const ys = boardPreview(flipped).pieces.map((p) => p.y);
      for (let i = 1; i < ys.length; i++) expect(ys[i]).toBeGreaterThanOrEqual(ys[i - 1]);
    }
  });

  test("B3: white stands nearest the viewer; turned, farthest", () => {
    const whiteY = (flipped: boolean) => mean(boardPreview(flipped).pieces.filter((p) => p.white).map((p) => p.y));
    const blackY = (flipped: boolean) => mean(boardPreview(flipped).pieces.filter((p) => !p.white).map((p) => p.y));
    expect(whiteY(false)).toBeGreaterThan(blackY(false));
    expect(whiteY(true)).toBeLessThan(blackY(true));
    expect(boardPreview(true).pieces).toHaveLength(32);
    expect(boardPreview(true).squares).toHaveLength(64);
  });

  test("B4: the white king's spot, unturned and turned", () => {
    const king = (flipped: boolean) => boardPreview(flipped).pieces.find((p) => p.white && p.kind === "king")!;
    expect(king(false)).toMatchObject({ x: 259, y: 363, height: 62 });
    expect(king(true)).toMatchObject({ x: 481, y: 211, height: 62 });
  });

  test("B4b: square (0, 0)'s corners, unturned", () => {
    expect(boardPreview(false).squares[0].points).toEqual([[370, 135], [407, 154], [370, 173], [333, 154]]);
  });

  test("B5: turned, square (c, r) sits where (7 - c, 7 - r) was, corners rotated by two", () => {
    const flat = boardPreview(false).squares;
    const turned = boardPreview(true).squares;
    for (let r = 0; r < 8; r++) {
      for (let c = 0; c < 8; c++) {
        const t = turned[r * 8 + c];
        const f = flat[(7 - r) * 8 + (7 - c)];
        expect(t.points).toEqual([f.points[2], f.points[3], f.points[0], f.points[1]]);
        expect(t.dark).toBe(f.dark);
      }
    }
  });

  test("B6: every piece faces the other side; turned, both swap", () => {
    for (const p of boardPreview(false).pieces) expect(p.facing).toBe(p.white ? 1 : -1);
    for (const p of boardPreview(true).pieces) expect(p.facing).toBe(p.white ? -1 : 1);
  });

  test("B7: on screen, each knight looks towards the other side's knights", () => {
    for (const flipped of [false, true]) {
      const knights = boardPreview(flipped).pieces.filter((p) => p.kind === "knight");
      for (const k of knights) {
        const theirs = mean(knights.filter((o) => o.white !== k.white).map((o) => o.x));
        expect(k.facing, `flipped ${flipped}`).toBe(Math.sign(theirs - k.x));
      }
    }
  });
});
