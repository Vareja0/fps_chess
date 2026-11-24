import { describe, expect, test } from "vitest";
import { headPath } from "./pieceHeads";

describe("headPath (plan preview-knight D3)", () => {
  test("P1: the other heads are today's paths, whichever way the piece faces", () => {
    // Copied from boardSvg.ts before the move.
    const today: Record<string, [string, string]> = {
      pawn: ["M-7 -45a7 8 0 1 0 14 0a7 8 0 1 0 -14 0Z", "M-7 -25a7 8 0 1 0 14 0a7 8 0 1 0 -14 0Z"],
      rook: ["M-9 -39V-52h4v4h3v-4h4v4h3v-4h4V-39Z", "M-9 -19V-32h4v4h3v-4h4v4h3v-4h4V-19Z"],
      bishop: ["M-7 -39Q-9 -51 0 -59Q9 -51 7 -39Z", "M-7 -19Q-9 -31 0 -39Q9 -31 7 -19Z"],
      queen: ["M-8 -39L-10 -52L-4 -46L0 -56L4 -46L10 -52L8 -39Z", "M-8 -19L-10 -32L-4 -26L0 -36L4 -26L10 -32L8 -19Z"],
      king: [
        "M-7 -39L-9 -51H9L7 -39Z M-1.5 -51V-61H1.5V-51Z M-5 -58H5V-55H-5Z",
        "M-7 -19L-9 -31H9L7 -19Z M-1.5 -31V-41H1.5V-31Z M-5 -38H5V-35H-5Z",
      ],
    };
    for (const [kind, [at39, at19]] of Object.entries(today)) {
      for (const facing of [1, -1] as const) {
        expect(headPath(kind as never, -39, facing), kind).toBe(at39);
        expect(headPath(kind as never, -19, facing), kind).toBe(at19);
      }
    }
  });
});
