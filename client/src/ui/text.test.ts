import { describe, expect, test } from "vitest";
import type { GameResult, ResultReason } from "../net/protocol";
import { drawButtons, rejectText, resultText } from "./text";

const r = (winner: GameResult["winner"], reason: ResultReason): GameResult => ({ winner, reason });

describe("resultText", () => {
  test("win, loss and draw from the player's side", () => {
    expect(resultText(r("white", "checkmate"), "white")).toBe("You win — checkmate");
    expect(resultText(r("white", "checkmate"), "black")).toBe("You lose — checkmate");
    expect(resultText(r(null, "stalemate"), "white")).toBe("Draw — stalemate");
  });

  test("every reason has its wording", () => {
    const words: Record<ResultReason, string> = {
      checkmate: "checkmate",
      king_capture: "king captured",
      king_lost_duel: "king lost its duel",
      stalemate: "stalemate",
      threefold_repetition: "threefold repetition",
      fifty_move_rule: "fifty-move rule",
      bare_kings: "only kings left",
      opponent_left: "opponent left",
      resignation: "resignation",
      timeout: "time",
      draw_agreement: "agreement",
    };
    for (const [reason, word] of Object.entries(words)) {
      expect(resultText(r("black", reason as ResultReason), "black")).toBe(`You win — ${word}`);
    }
  });
});

test("rejectText", () => {
  expect(rejectText("illegal")).toBe("Illegal move");
  expect(rejectText("not_your_turn")).toBe("Not your turn");
  expect(rejectText("wrong_phase")).toBe("Wait for the duel to end");
});

describe("drawButtons", () => {
  const base = { inMatch: true, phase: "chess" as const, drawOffer: null, mySide: "white" as const };
  test("hidden outside a match and during a duel", () => {
    expect(drawButtons({ ...base, inMatch: false })).toBe("hidden");
    expect(drawButtons({ ...base, phase: "duel" })).toBe("hidden");
  });
  test("offer, pending or answer by who offered", () => {
    expect(drawButtons(base)).toBe("offer");
    expect(drawButtons({ ...base, drawOffer: "white" })).toBe("pending");
    expect(drawButtons({ ...base, drawOffer: "black" })).toBe("answer");
  });
});
