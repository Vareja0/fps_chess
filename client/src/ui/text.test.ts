import { describe, expect, test } from "vitest";
import type { DuelEndReason, DuelRole, GameResult, PieceKind, ResultReason, WeaponKind } from "../net/protocol";
import { accountText, ammoText, drawButtons, duelEndedText, duelHud, elapsedText, fightPrompt, pieceGlyph, recordText, rejectText, rejoinFailedText, resultText, weaponHud, weaponName } from "./text";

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

describe("pieceGlyph", () => {
  test("filled glyph per kind, both sides use the same set", () => {
    const glyphs: Record<PieceKind, string> = {
      king: "♚",
      queen: "♛",
      rook: "♜",
      bishop: "♝",
      knight: "♞",
      pawn: "♟",
    };
    for (const [kind, glyph] of Object.entries(glyphs)) {
      expect(pieceGlyph(kind as PieceKind)).toBe(glyph);
    }
  });
});

describe("weaponName and ammoText", () => {
  test("weapon name per kind", () => {
    const names: Record<WeaponKind, string> = {
      pistol: "Pistol",
      shotgun: "Shotgun",
      smg: "SMG",
      assault_rifle: "Assault rifle",
      heavy: "LMG",
    };
    for (const [kind, name] of Object.entries(names)) {
      expect(weaponName(kind as WeaponKind)).toBe(name);
    }
  });

  test("ammoText keeps the dash convention for unknown ammo", () => {
    expect(ammoText(7, 8)).toBe("7/8");
    expect(ammoText(0, 8)).toBe("0/8");
    expect(ammoText(null, 8)).toBe("–/8");
  });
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

describe("duelHud", () => {
  const base = {
    attacker: { color: "white", kind: "bishop" },
    defender: { color: "black", kind: "pawn" },
    myHealth: 80,
    enemyHealth: 60,
    timeLeftMs: 42_000,
    waitingGraceMs: null,
    weapon: { kind: "pistol", ammo: 7, magazine: 8, reloading: false },
  } as const;

  test("matchup, time, healths and weapon", () => {
    expect(duelHud(base)).toEqual({
      banner: "White bishop vs Black pawn",
      timer: "0:42",
      myHealth: 80,
      enemyHealth: 60,
      weapon: "Pistol 7/8",
    });
  });

  test("a paused duel shows the grace countdown", () => {
    expect(duelHud({ ...base, waitingGraceMs: 12_000 }).timer).toBe("Waiting for opponent 0:12");
  });

  test("reloading and out-of-range healths", () => {
    const hud = duelHud({
      ...base,
      myHealth: -5,
      enemyHealth: 140,
      weapon: { ...base.weapon, reloading: true },
    });
    expect(hud.weapon).toBe("Pistol Reloading…");
    expect(duelHud({ ...base, timeLeftMs: -250 }).timer).toBe("0:00");
    expect([hud.myHealth, hud.enemyHealth]).toEqual([0, 100]);
  });
});

describe("duelEndedText", () => {
  const ended = (winner: DuelRole, reason: DuelEndReason) => ({ winner, reason });
  test("won or lost from my role", () => {
    expect(duelEndedText(ended("attacker", "eliminated"), "attacker")).toBe("Duel won — eliminated");
    expect(duelEndedText(ended("attacker", "eliminated"), "defender")).toBe("Duel lost — eliminated");
  });
  test("reasons", () => {
    expect(duelEndedText(ended("defender", "timeout"), "defender")).toBe("Duel won — time up");
    expect(duelEndedText(ended("defender", "abandoned"), "defender")).toBe("Duel won — opponent didn't return");
  });
});

describe("rejoinFailedText", () => {
  test("wording", () => {
    expect(rejoinFailedText()).toBe("Could not rejoin the match");
  });
});

describe("weaponHud", () => {
  test("weapon name and magazine, or reloading", () => {
    expect(weaponHud({ kind: "pistol", ammo: 8, magazine: 8, reloading: false })).toBe("Pistol 8/8");
    expect(weaponHud({ kind: "pistol", ammo: 0, magazine: 8, reloading: true })).toBe("Pistol Reloading…");
    const names = (["shotgun", "smg", "assault_rifle", "heavy"] as const).map((kind) =>
      weaponHud({ kind, ammo: 1, magazine: 1, reloading: false }),
    );
    expect(names).toEqual(["Shotgun 1/1", "SMG 1/1", "Assault rifle 1/1", "LMG 1/1"]);
  });
});

describe("fightPrompt", () => {
  test("names both pieces", () => {
    expect(fightPrompt("bishop", "pawn")).toBe("Click to fight — your bishop vs their pawn");
  });
});

describe("recordText", () => {
  test("duel tally wording", () => {
    expect(recordText({ won: 2, lost: 1 })).toBe("Duels: 2 won · 1 lost");
    expect(recordText({ won: 0, lost: 3 })).toBe("Duels: 0 won · 3 lost");
  });
});

describe("elapsedText", () => {
  test("floor-based m:ss", () => {
    expect(elapsedText(0)).toBe("0:00");
    expect(elapsedText(999)).toBe("0:00");
    expect(elapsedText(61_000)).toBe("1:01");
    expect(elapsedText(600_000)).toBe("10:00");
  });
});

describe("accountText", () => {
  test("the logged-in line shows rating and record", () => {
    expect(accountText({ username: "neo", matches_played: 3, matches_won: 2, rating: 1216 })).toBe(
      "Rating 1216 · 2 wins in 3 matches",
    );
    expect(accountText({ username: "neo", matches_played: 1, matches_won: 1, rating: 1216 })).toBe(
      "Rating 1216 · 1 win in 1 match",
    );
  });
});
