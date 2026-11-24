import { describe, expect, test } from "vitest";
import type { Board, Piece } from "../net/protocol";
import type { Effect } from "../game/clientMatch";
import { SoundDirector, type FrameObservation } from "./director";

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


/** An observation with nothing in it but what `o` sets. */
const obs = (o: Partial<FrameObservation> = {}): FrameObservation => ({
  nowMs: 0,
  checked: undefined,
  lowTime: undefined,
  countdownMs: null,
  reloadProgress: null,
  trait: null,
  own: null,
  enemy: null,
  ...o,
});
const cuesOf = (d: SoundDirector, o: Partial<FrameObservation>) => d.frame(obs(o)).map((r) => r.cue);

describe("SoundDirector: per-frame edges (plan game-audio D8-D11, D13)", () => {
  test("D-d: check sounds when a side comes into check; frames without cards keep the memory", () => {
    const d = new SoundDirector();
    expect(cuesOf(d, { checked: null })).toEqual([]); // seed
    expect(cuesOf(d, { checked: "white" })).toEqual(["check"]);
    expect(cuesOf(d, { checked: "white" })).toEqual([]);
    expect(cuesOf(d, { checked: "black" })).toEqual(["check"]);
    expect(cuesOf(d, {})).toEqual([]); // no cards (a duel)
    expect(cuesOf(d, { checked: "black" })).toEqual([]);
    const fresh = new SoundDirector();
    expect(cuesOf(fresh, { checked: "white" })).toEqual([]); // the first frame only seeds
  });

  test("D-e: low time sounds once per crossing", () => {
    const d = new SoundDirector();
    expect(cuesOf(d, { lowTime: false })).toEqual([]);
    expect(cuesOf(d, { lowTime: true })).toEqual(["lowTime"]);
    expect(cuesOf(d, { lowTime: true })).toEqual([]);
    expect(cuesOf(d, { lowTime: false })).toEqual([]);
    expect(cuesOf(d, { lowTime: true })).toEqual(["lowTime"]);
    expect(cuesOf(new SoundDirector(), { lowTime: true })).toEqual([]);
  });

  test("D-f: the countdown ticks each second down and calls the fight at zero", () => {
    const d = new SoundDirector();
    const seq = [3000, 1900, 900, -10].map((ms) => cuesOf(d, { countdownMs: ms }));
    expect(seq).toEqual([[], ["countdownTick"], ["countdownTick"], ["fight"]]);
    const paused = new SoundDirector();
    const seq2 = [2500, null, 1500, 0].map((ms) => cuesOf(paused, { countdownMs: ms }));
    expect(seq2).toEqual([[], [], ["countdownTick"], ["fight"]]);
    expect(cuesOf(new SoundDirector(), { countdownMs: -50 })).toEqual([]);
  });

  test("D-g: jump, the trait, reload", () => {
    const d = new SoundDirector();
    const own = (onGround: boolean, vy: number, cooldown = 0) => ({ own: { feet: [0, 0, 0] as [number, number, number], onGround, vy, cooldown }, trait: "dash" as const });
    expect(cuesOf(d, own(true, 0))).toEqual([]);
    expect(cuesOf(d, own(false, 4))).toEqual(["jump"]);
    expect(cuesOf(d, own(true, 0))).toEqual([]);
    expect(cuesOf(d, own(false, -1))).toEqual([]); // walked off a ledge
    expect(cuesOf(d, own(true, 0, 0))).toEqual([]);
    expect(cuesOf(d, own(true, 0, 120))).toEqual(["trait:dash"]);
    expect(cuesOf(d, own(true, 0, 119))).toEqual([]);
    expect(cuesOf(d, own(true, 0, 120))).toEqual([]); // a correction, not a new activation
    const r = new SoundDirector();
    expect(cuesOf(r, { reloadProgress: null })).toEqual([]);
    expect(cuesOf(r, { reloadProgress: 0.1 })).toEqual(["reload"]);
    expect(cuesOf(r, { reloadProgress: 0.5 })).toEqual([]);
  });

  test("D-h: steps, own centred and the enemy's at its feet; the two resets", () => {
    const d = new SoundDirector();
    let enemySteps: unknown[] = [];
    let ownSteps: unknown[] = [];
    for (let i = 0; i <= 22; i++) {
      const p: [number, number, number] = [i * 0.1, 0, 0];
      const out = d.frame(obs({ nowMs: i * 16, own: { feet: p, onGround: true, vy: 0, cooldown: 0 }, enemy: { feet: [p[0], 0, 5], onGround: true } }));
      enemySteps = enemySteps.concat(out.filter((r) => r.at));
      ownSteps = ownSteps.concat(out.filter((r) => !r.at));
    }
    expect(enemySteps).toEqual([{ cue: "step", at: [2.2, 0, 5] }]);
    expect(ownSteps).toEqual([{ cue: "step" }]);

    const m = new SoundDirector();
    cuesOf(m, { checked: null, countdownMs: 2500 });
    cuesOf(m, { checked: "white" });
    m.resetDuel();
    expect(cuesOf(m, { checked: "white", countdownMs: 1500 })).toEqual([]); // check kept, countdown reseeded
    m.resetMatch();
    expect(cuesOf(m, { checked: "black" })).toEqual([]); // reseeded
  });

  test("effects drive the resets: entering a duel reseeds its memory", () => {
    const d = new SoundDirector();
    cuesOf(d, { countdownMs: 2500 });
    d.effects([fx({ type: "enterDuel" })]);
    expect(cuesOf(d, { countdownMs: 1500 })).toEqual([]);
  });
});
