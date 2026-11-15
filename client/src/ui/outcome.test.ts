import { describe, expect, test } from "vitest";
import type { ChessMove } from "../net/protocol";
import { OutcomeQueue, outcomeText } from "./outcome";

const d5 = { file: 3, rank: 4 };
const bishopTakesPawn = { attacker: "bishop", defender: "pawn", square: d5 } as const;

describe("outcomeText", () => {
  test("board line for each side and winner", () => {
    const line = (myRole: "attacker" | "defender", winner: "attacker" | "defender") =>
      outcomeText({ ...bishopTakesPawn, myRole, winner, reason: "eliminated" }).board;
    expect(line("attacker", "attacker")).toBe("Your bishop took the pawn on d5.");
    expect(line("attacker", "defender")).toBe("Your bishop was lost; their pawn holds d5.");
    expect(line("defender", "defender")).toBe("Your pawn held d5; their bishop was lost.");
    expect(line("defender", "attacker")).toBe("Your pawn on d5 was taken by their bishop.");
  });

  test("headline from the winner and the reason", () => {
    const head = (winner: "attacker" | "defender", reason: "eliminated" | "timeout" | "abandoned") =>
      outcomeText({ ...bishopTakesPawn, myRole: "attacker", winner, reason }).headline;
    expect(head("attacker", "eliminated")).toBe("Duel won — eliminated");
    expect(head("defender", "timeout")).toBe("Duel lost — time up");
    expect(head("attacker", "abandoned")).toBe("Duel won — opponent didn't return");
    const asDefender = outcomeText({ ...bishopTakesPawn, myRole: "defender", winner: "defender", reason: "timeout" });
    expect(asDefender.headline).toBe("Duel won — time up");
  });

  test("no square, no board line", () => {
    const t = outcomeText({ ...bishopTakesPawn, square: null, myRole: "attacker", winner: "attacker", reason: "timeout" });
    expect(t.board).toBeNull();
  });
});

describe("OutcomeQueue", () => {
  const ended = { winner: "attacker", reason: "eliminated", attacker: "bishop", defender: "pawn", myRole: "attacker" } as const;
  const capture: ChessMove = { from: { file: 2, rank: 3 }, to: d5, promotion: null };

  test("shows once, on the state after the duel", () => {
    const q = new OutcomeQueue();
    q.duelEnded(ended);
    expect(q.state("chess", "black", capture)?.board).toBe("Your bishop took the pawn on d5.");
    expect(q.state("chess", "white", capture)).toBeNull();
  });

  test("a final state (no clock running) shows nothing: game over follows", () => {
    const q = new OutcomeQueue();
    q.duelEnded(ended);
    expect(q.state("chess", null, capture)).toBeNull();
    expect(q.state("chess", "black", capture)).toBeNull();
  });

  test("nothing stored, or cleared, shows nothing", () => {
    const q = new OutcomeQueue();
    expect(q.state("chess", "black", capture)).toBeNull();
    q.duelEnded(ended);
    q.clear();
    expect(q.state("chess", "black", capture)).toBeNull();
  });

  test("a duel-phase state neither shows nor clears", () => {
    const q = new OutcomeQueue();
    q.duelEnded(ended);
    expect(q.state("duel", null, capture)).toBeNull();
    expect(q.state("chess", "black", capture)).not.toBeNull();
  });

  test("no last move: headline only", () => {
    const q = new OutcomeQueue();
    q.duelEnded(ended);
    expect(q.state("chess", "black", null)).toEqual({ headline: "Duel won — eliminated", board: null });
  });
});
