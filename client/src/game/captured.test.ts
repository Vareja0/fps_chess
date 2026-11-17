import { describe, expect, test } from "vitest";
import type { Board, Piece, PieceKind } from "../net/protocol";
import { capturedBy } from "./captured";

const empty = (): Board => Array.from({ length: 8 }, () => Array<Piece | null>(8).fill(null));

const BACK: PieceKind[] = ["rook", "knight", "bishop", "queen", "king", "bishop", "knight", "rook"];

/** The standard starting position (plan hud, C1). */
function initial(): Board {
  const b = empty();
  for (let f = 0; f < 8; f++) {
    b[0][f] = { color: "white", kind: BACK[f] };
    b[1][f] = { color: "white", kind: "pawn" };
    b[6][f] = { color: "black", kind: "pawn" };
    b[7][f] = { color: "black", kind: BACK[f] };
  }
  return b;
}

describe("capturedBy", () => {
  test("C1: the initial setup has nothing captured, kings never reported", () => {
    expect(capturedBy(initial())).toEqual({ white: [], black: [] });
  });

  test("C2: plain captures report per side, value order", () => {
    const b = initial();
    b[0][1] = null; // white knight b1
    b[1][4] = null; // white pawn e2
    expect(capturedBy(b)).toEqual({ white: [], black: ["knight", "pawn"] });
  });

  test("C3: a live promoted piece absorbs the missing pawn", () => {
    const b = initial();
    b[1][4] = null; // white pawn e2
    b[7][4] = { color: "white", kind: "queen" }; // promoted, still on the board
    b[7][0] = null; // and a real capture: black rook a8
    expect(capturedBy(b)).toEqual({ white: ["rook"], black: [] });
  });

  test("C4: a promoted-then-captured piece reads as its origin pawn", () => {
    const b = initial();
    b[1][4] = null; // white pawn e2 gone, no extra piece on the board
    expect(capturedBy(b)).toEqual({ white: [], black: ["pawn"] });
  });
});
