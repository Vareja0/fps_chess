import { expect, test } from "vitest";
import { PRACTICE_WEAPON } from "./practice";

test("H1 each piece's weapon, as shared::weapons::weapon_for", () => {
  expect(PRACTICE_WEAPON).toEqual({
    pawn: "pistol",
    knight: "shotgun",
    bishop: "smg",
    rook: "assault_rifle",
    queen: "heavy",
    king: "assault_rifle",
  });
});
