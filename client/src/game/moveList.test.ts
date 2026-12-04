import { describe, expect, it } from "vitest";
import { localizeSan, moveListView, scoreText, startCollapsed, type SanLetters } from "./moveList";
import type { ListedMove } from "../net/protocol";

const EN: SanLetters = { K: "K", Q: "Q", R: "R", B: "B", N: "N" };
const PT: SanLetters = { K: "R", Q: "D", R: "T", B: "B", N: "C" };

const m = (san: string, duel: ListedMove["duel"] = null): ListedMove => ({ san, duel });

describe("localizeSan (plan move-list D7)", () => {
  it("swaps the piece letters in one pass (L1)", () => {
    expect(localizeSan("Nf3", PT)).toBe("Cf3");
    expect(localizeSan("Kxe2", PT)).toBe("Rxe2");
    expect(localizeSan("Rxe8", PT)).toBe("Txe8");
    expect(localizeSan("Qh4#", PT)).toBe("Dh4#");
    expect(localizeSan("exd8=Q", PT)).toBe("exd8=D");
    expect(localizeSan("O-O-O", PT)).toBe("O-O-O");
    expect(localizeSan("Bb5+", PT)).toBe("Bb5+");
  });
  it("leaves English as it is", () => {
    for (const san of ["Nbd2", "R1e2", "Qa1b2", "exd5", "O-O"]) expect(localizeSan(san, EN)).toBe(san);
  });
});

describe("scoreText (plan move-list D6)", () => {
  it("writes the score from the winner (L2)", () => {
    expect(scoreText({ winner: "white", reason: "resignation" })).toBe("1-0");
    expect(scoreText({ winner: "black", reason: "checkmate" })).toBe("0-1");
    expect(scoreText({ winner: null, reason: "stalemate" })).toBe("½-½");
  });
});

describe("moveListView (plan move-list D13)", () => {
  it("pairs the moves into numbered rows (L3)", () => {
    const view = moveListView([m("e4"), m("e5"), m("Nf3")], null, EN);
    expect(view.count).toBe(3);
    expect(view.score).toBe(null);
    expect(view.rows).toEqual([
      { number: 1, white: { text: "e4", mark: null }, black: { text: "e5", mark: null } },
      { number: 2, white: { text: "Nf3", mark: null }, black: null },
    ]);
  });
  it("carries the duel marks and the language's letters", () => {
    const view = moveListView([m("e4"), m("d5"), m("exd5", "won"), m("Qxd5", "lost")], "1-0", PT);
    expect(view.rows[1]).toEqual({ number: 2, white: { text: "exd5", mark: "won" }, black: { text: "Dxd5", mark: "lost" } });
    expect(view.score).toBe("1-0");
  });
  it("is empty before the first move", () => {
    expect(moveListView([], null, EN)).toEqual({ rows: [], count: 0, score: null });
  });
});

describe("startCollapsed (plan move-list D11)", () => {
  it("a stored choice wins at any width (L4)", () => {
    expect(startCollapsed("1", 1920)).toBe(true);
    expect(startCollapsed("0", 320)).toBe(false);
  });
  it("with nothing stored, narrow windows start collapsed", () => {
    expect(startCollapsed(null, 799)).toBe(true);
    expect(startCollapsed(null, 800)).toBe(false);
  });
});
