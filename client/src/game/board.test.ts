import { expect, test } from "vitest";
import type { Board, Piece } from "../net/protocol";
import { kingSquare, sameSquare, squareKey, squareName } from "./board";

test("kingSquare finds the king of a colour", () => {
  const b: Board = Array.from({ length: 8 }, () => Array<Piece | null>(8).fill(null));
  b[0][4] = { color: "white", kind: "king" };
  b[7][3] = { color: "black", kind: "king" };
  expect(kingSquare(b, "white")).toEqual({ file: 4, rank: 0 });
  expect(kingSquare(b, "black")).toEqual({ file: 3, rank: 7 });
  b[7][3] = null;
  expect(kingSquare(b, "black")).toBeNull();
});

test("squares compare and key by value", () => {
  expect(sameSquare({ file: 1, rank: 2 }, { file: 1, rank: 2 })).toBe(true);
  expect(sameSquare({ file: 1, rank: 2 }, { file: 2, rank: 1 })).toBe(false);
  expect(squareKey({ file: 1, rank: 2 })).toBe(squareKey({ file: 1, rank: 2 }));
});


test("squares are written like d5", () => {
  expect(squareName({ file: 3, rank: 4 })).toBe("d5");
  expect(squareName({ file: 0, rank: 0 })).toBe("a1");
  expect(squareName({ file: 7, rank: 7 })).toBe("h8");
});
