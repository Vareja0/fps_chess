import { describe, expect, test } from "vitest";
import type { Board, Piece } from "../net/protocol";
import type { Effect } from "../game/clientMatch";
import { SoundDirector } from "./director";

const empty = (): Board => Array.from({ length: 8 }, () => Array<Piece | null>(8).fill(null));
const fx = (e: Partial<Effect> & { type: Effect["type"] }) => e as Effect;

describe("SoundDirector: effects (plan game-audio D6-D8, D12, R4)", () => {
  test("D-a: an enemy flash sounds its gun at the muzzle; own shots sound centred, one per shot", () => {
    const d = new SoundDirector();
    expect(d.effects([fx({ type: "enemyFlash", origin: [1, 2, 3], dir: [0, 0, 1], weapon: "pistol" })])).toEqual([
      { cue: "gunshot:pistol", at: [1, 2, 3] },
    ]);
    expect(d.ownShots(2, "heavy")).toEqual([{ cue: "gunshot:heavy" }, { cue: "gunshot:heavy" }]);
    expect(d.ownShots(0, "heavy")).toEqual([]);
  });

  test("D-b: hits, damage, duel and match ends, match found, capture", () => {
    const d = new SoundDirector();
    const cues = (e: Effect) => d.effects([e]).map((r) => r.cue);
    expect(cues(fx({ type: "hitMarker" }))).toEqual(["hitMarker"]);
    expect(cues(fx({ type: "damage", strength: 0.5 }))).toEqual(["hurt"]);
    expect(cues(fx({ type: "duelEnded", won: true }))).toEqual(["duelWon"]);
    expect(cues(fx({ type: "duelEnded", won: false }))).toEqual(["duelLost"]);
    expect(cues(fx({ type: "gameOver", text: "", record: { won: 0, lost: 0 }, result: "won" }))).toEqual(["matchWon"]);
    expect(cues(fx({ type: "gameOver", text: "", record: { won: 0, lost: 0 }, result: "lost" }))).toEqual(["matchLost"]);
    expect(cues(fx({ type: "gameOver", text: "", record: { won: 0, lost: 0 }, result: "drawn" }))).toEqual(["matchDrawn"]);
    expect(cues(fx({ type: "matchStarted", rejoined: false }))).toEqual(["matchFound"]);
    expect(cues(fx({ type: "matchStarted", rejoined: true }))).toEqual([]);
    expect(cues(fx({ type: "enterDuel" }))).toEqual(["capture"]);
    expect(cues(fx({ type: "toast", text: "x" }))).toEqual([]);
  });

  test("D-c: a board change by a move clicks; the first board of a match does not", () => {
    const d = new SoundDirector();
    const before = empty();
    before[1][4] = { color: "white", kind: "pawn" };
    const after = empty();
    after[3][4] = { color: "white", kind: "pawn" };
    expect(d.effects([fx({ type: "board", board: before, previous: null })])).toEqual([]);
    expect(d.effects([fx({ type: "board", board: after, previous: before })])).toEqual([{ cue: "move" }]);
    expect(d.effects([fx({ type: "board", board: after, previous: after })])).toEqual([]);
  });
});
