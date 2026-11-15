import { describe, expect, test } from "vitest";
import type { Board, Piece, PieceKind, Square } from "../net/protocol";
import { diffMoves } from "./boardDiff";

const sq = (name: string): Square => ({ file: name.charCodeAt(0) - 97, rank: Number(name[1]) - 1 });
const W = (kind: PieceKind): Piece => ({ color: "white", kind });
const B = (kind: PieceKind): Piece => ({ color: "black", kind });

function board(pieces: Record<string, Piece>): Board {
  const b: Board = Array.from({ length: 8 }, () => Array<Piece | null>(8).fill(null));
  for (const [name, piece] of Object.entries(pieces)) {
    const s = sq(name);
    b[s.rank][s.file] = piece;
  }
  return b;
}

const kings = { e1: W("king"), e8: B("king") };

describe("diffMoves", () => {
  test("a quiet move slides one piece", () => {
    const before = board({ ...kings, e2: W("pawn") });
    const after = board({ ...kings, e4: W("pawn") });
    expect(diffMoves(before, after)).toEqual([{ piece: W("pawn"), from: sq("e2"), to: sq("e4") }]);
  });

  test("a capture slides the capturer; the captured piece just disappears", () => {
    const before = board({ ...kings, e4: W("pawn"), d5: B("pawn") });
    const after = board({ ...kings, d5: W("pawn") });
    expect(diffMoves(before, after)).toEqual([{ piece: W("pawn"), from: sq("e4"), to: sq("d5") }]);
  });

  test("castling slides king and rook", () => {
    const before = board({ e1: W("king"), h1: W("rook"), e8: B("king") });
    const after = board({ g1: W("king"), f1: W("rook"), e8: B("king") });
    const moves = diffMoves(before, after);
    expect(moves).toHaveLength(2);
    expect(moves).toContainEqual({ piece: W("king"), from: sq("e1"), to: sq("g1") });
    expect(moves).toContainEqual({ piece: W("rook"), from: sq("h1"), to: sq("f1") });
  });

  test("queenside castling slides king and rook", () => {
    const before = board({ e8: B("king"), a8: B("rook"), e1: W("king") });
    const after = board({ c8: B("king"), d8: B("rook"), e1: W("king") });
    const moves = diffMoves(before, after);
    expect(moves).toHaveLength(2);
    expect(moves).toContainEqual({ piece: B("king"), from: sq("e8"), to: sq("c8") });
    expect(moves).toContainEqual({ piece: B("rook"), from: sq("a8"), to: sq("d8") });
  });

  test("a move with other pieces vanishing still slides the mover", () => {
    const before = board({ ...kings, e2: W("pawn"), a7: B("pawn"), h7: B("pawn") });
    const after = board({ ...kings, e4: W("pawn") });
    expect(diffMoves(before, after)).toEqual([{ piece: W("pawn"), from: sq("e2"), to: sq("e4") }]);
  });

  test("en passant slides the pawn; the passed pawn disappears", () => {
    const before = board({ ...kings, e5: W("pawn"), f5: B("pawn") });
    const after = board({ ...kings, f6: W("pawn") });
    expect(diffMoves(before, after)).toEqual([{ piece: W("pawn"), from: sq("e5"), to: sq("f6") }]);
  });

  test("a promotion snaps", () => {
    const before = board({ ...kings, a7: W("pawn") });
    const after = board({ ...kings, a8: W("queen") });
    expect(diffMoves(before, after)).toEqual([]);
  });

  test("a failed capture (attacker removed, nothing appears) snaps", () => {
    const before = board({ ...kings, e4: W("pawn"), d5: B("pawn") });
    const after = board({ ...kings, d5: B("pawn") });
    expect(diffMoves(before, after)).toEqual([]);
  });

  test("no previous board, identical boards, or an unrelated board snap", () => {
    const start = board({ ...kings, a2: W("pawn"), b2: W("pawn"), a7: B("pawn") });
    const mid = board({ ...kings, a4: W("pawn"), c3: W("pawn"), a6: B("pawn") });
    expect(diffMoves(null, start)).toEqual([]);
    expect(diffMoves(start, start)).toEqual([]);
    expect(diffMoves(mid, start)).toEqual([]);
  });
});
