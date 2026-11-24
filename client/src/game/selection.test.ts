import { describe, expect, test } from "vitest";
import type { Board, ChessMove, Piece, PieceKind, Square, Vec3, WeaponView } from "../net/protocol";
import { choosePromotion, click, escape, stateChanged, targets, type Ctx } from "./selection";
import { promotionOptions } from "./promotion";

const sq = (name: string): Square => ({ file: name.charCodeAt(0) - 97, rank: Number(name[1]) - 1 });
const mv = (uci: string, promotion: PieceKind | null = null): ChessMove => ({
  from: sq(uci.slice(0, 2)),
  to: sq(uci.slice(2, 4)),
  promotion,
});

function emptyBoard(): Board {
  return Array.from({ length: 8 }, () => Array<Piece | null>(8).fill(null));
}
function place(board: Board, name: string, piece: Piece): Board {
  const s = sq(name);
  board[s.rank][s.file] = piece;
  return board;
}
const white = (kind: PieceKind): Piece => ({ color: "white", kind });
const black = (kind: PieceKind): Piece => ({ color: "black", kind });

// A few white pieces with a hand-picked legal-move list.
const board = place(place(place(place(emptyBoard(), "e2", white("pawn")), "g1", white("knight")), "a1", white("rook")), "e7", black("pawn"));
const legal = [mv("e2e3"), mv("e2e4"), mv("g1f3"), mv("g1h3")];
const ctx: Ctx = { mySide: "white", myTurn: true, pending: false, board, legalMoves: legal };

const pistol: WeaponView = { kind: "pistol", interval_ticks: 12, magazine: 8, reload_ticks: 45 };

describe("click", () => {
  test("nothing can be selected when it is not my turn or a move is pending", () => {
    expect(click(null, sq("e2"), { ...ctx, myTurn: false })).toEqual({ sel: null });
    expect(click(null, sq("e2"), { ...ctx, pending: true })).toEqual({ sel: null });
  });

  test("clicking my piece selects it and its targets are its legal destinations", () => {
    const { sel } = click(null, sq("g1"), ctx);
    expect(sel).toEqual({ from: sq("g1") });
    expect(targets(sel, legal)).toEqual([sq("f3"), sq("h3")]);
  });

  test("my piece without legal moves cannot be selected", () => {
    expect(click(null, sq("a1"), ctx)).toEqual({ sel: null });
  });

  test("clicking a target proposes the move and clears the selection", () => {
    expect(click({ from: sq("e2") }, sq("e4"), ctx)).toEqual({ sel: null, propose: mv("e2e4") });
  });

  test("clicking another own piece reselects", () => {
    expect(click({ from: sq("e2") }, sq("g1"), ctx)).toEqual({ sel: { from: sq("g1") } });
  });

  test("clicking anything else deselects", () => {
    expect(click({ from: sq("e2") }, sq("e7"), ctx)).toEqual({ sel: null });
    expect(click({ from: sq("e2") }, sq("d5"), ctx)).toEqual({ sel: null });
    expect(click({ from: sq("e2") }, null, ctx)).toEqual({ sel: null });
  });

  test("a capture square is a target like any other", () => {
    const capCtx: Ctx = { ...ctx, legalMoves: [...legal, mv("g1e2")] };
    const capBoard = place(place(emptyBoard(), "g1", white("knight")), "e2", black("pawn"));
    expect(click({ from: sq("g1") }, sq("e2"), { ...capCtx, board: capBoard })).toEqual({
      sel: null,
      propose: mv("g1e2"),
    });
  });

  test("a pending move blocks even an existing selection", () => {
    expect(click({ from: sq("e2") }, sq("e4"), { ...ctx, pending: true })).toEqual({ sel: null });
  });

  test("escape deselects", () => {
    expect(escape({ from: sq("e2") })).toBeNull();
  });
});

describe("promotion", () => {
  const promoBoard = place(emptyBoard(), "e7", white("pawn"));
  const promoLegal = [mv("e7e8", "queen"), mv("e7e8", "rook"), mv("e7e8", "bishop"), mv("e7e8", "knight")];
  const promoCtx: Ctx = { ...ctx, board: promoBoard, legalMoves: promoLegal };

  test("clicking a promotion square asks for the piece instead of proposing", () => {
    const result = click({ from: sq("e7") }, sq("e8"), promoCtx);
    expect(result.sel).toEqual({ from: sq("e7") });
    expect(result.propose).toBeUndefined();
    expect(result.promotion).toEqual({
      from: sq("e7"),
      to: sq("e8"),
      options: ["queen", "rook", "bishop", "knight"],
    });
    expect(choosePromotion(result.promotion!, "knight")).toEqual(mv("e7e8", "knight"));
  });

  test("options keep queen, rook, bishop, knight order and only legal ones", () => {
    const some = [mv("e7e8", "knight"), mv("e7e8", "queen")];
    expect(promotionOptions(some, sq("e7"), sq("e8"))).toEqual(["queen", "knight"]);
    expect(promotionOptions(legal, sq("e2"), sq("e4"))).toEqual([]);
  });
});

describe("stateChanged", () => {
  const state = {
    board,
    side_to_move: "white" as const,
    phase: { type: "chess" as const },
    last_move: null,
    draw_offer: null,
  };
  test("a draw-offer-only change keeps the selection", () => {
    const offered = { ...state, draw_offer: "black" as const };
    expect(stateChanged(state, offered)).toBe(false);
  });
  test("board, turn, phase or last move changes count", () => {
    expect(stateChanged(state, { ...state, board: emptyBoard() })).toBe(true);
    expect(stateChanged(state, { ...state, side_to_move: "black" })).toBe(true);
    expect(stateChanged(state, { ...state, last_move: mv("e2e4") })).toBe(true);
    const duel = {
      type: "duel" as const,
      attacker: white("pawn"),
      defender: black("pawn"),
      entity_id: 1,
      spawn_pos: [0, 0, 0] as [number, number, number],
      spawn_yaw: 0,
      arena: { name: "placeholder", spawns: [[0, 0, -20], [0, 0, 20]] as [Vec3, Vec3], boxes: [], ramps: [] },
      time_left_ms: 60_000,
      countdown_ms: 0,
      waiting_for: null,
      grace_ms: null,
      weapon: pistol,
      enemy_weapon: pistol,
    };
    expect(stateChanged(state, { ...state, phase: duel })).toBe(true);
  });
  test("returning from a duel to the chess phase counts", () => {
    const duel = {
      type: "duel" as const,
      attacker: white("pawn"),
      defender: black("pawn"),
      entity_id: 1,
      spawn_pos: [0, 0, 0] as [number, number, number],
      spawn_yaw: 0,
      arena: { name: "placeholder", spawns: [[0, 0, -20], [0, 0, 20]] as [Vec3, Vec3], boxes: [], ramps: [] },
      time_left_ms: 60_000,
      countdown_ms: 0,
      waiting_for: null,
      grace_ms: null,
      weapon: pistol,
      enemy_weapon: pistol,
    };
    expect(stateChanged({ ...state, phase: duel }, state)).toBe(true);
  });

  test("the first state always counts", () => {
    expect(stateChanged(null, state)).toBe(true);
  });
});
