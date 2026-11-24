// The client's duel state (plan first-person): real collaborators, no mocks.
import { describe, expect, test } from "vitest";
import type { Arena, EntityState, InputFrame, Vec3 } from "../net/protocol";
import { FirstPerson } from "./firstPerson";
import { neutralFrame, readyAbility, traitFor, type MotionState } from "./movement";

/** A wall across the aim line 5 m ahead of a spawn at the origin facing -z. */
const WALLED: Arena = {
  name: "walled",
  spawns: [
    [0, 0, 0],
    [0, 0, -20],
  ],
  boxes: [{ min: [-5, 0, -6], max: [5, 4, -5] }],
  ramps: [],
};

const pistolDuel = (spawnPos: Vec3 = [0, 0, 0]) =>
  new FirstPerson({ arena: WALLED, weapon: "pistol", myPiece: "pawn", spawnPos });

let seq = 0;
/** One input frame walking or standing still. */
const walk = (forward: boolean): InputFrame => ({ ...neutralFrame(++seq, 0, 0), move_z: forward ? -1 : 0 });

const entity = (id: number, pos: Vec3): EntityState => ({
  id,
  kind: { type: "player", name: "n", health: 100, ammo: 8, reloading: false },
  pos,
  vel: [0, 0, 0],
  on_ground: true,
  ability: { cooldown: 0, active: 0, dir: [0, 0], air_jump_used: false, held: false },
  yaw: 0,
});

const motion = (pos: Vec3): MotionState => ({ pos, vel: [0, 0, 0], onGround: true, ability: readyAbility() });

describe("FirstPerson (plan first-person)", () => {
  test("F1: a new duel stands at its spawn with its piece's trait and its weapon", () => {
    const d = new FirstPerson({ arena: WALLED, weapon: "shotgun", myPiece: "knight", spawnPos: [1, 0, 2] });
    expect(d.drawn(1)).toEqual([1, 0, 2]);
    expect(d.trait).toBe(traitFor("knight"));
    expect(d.weapon).toBe("shotgun");
    expect(d.seen(1000).entities).toEqual([]);
  });

  test("F2 (part): a second duel starts at its own spawn, untouched by the first", () => {
    const first = pistolDuel();
    for (let t = 0; t < 30; t++) first.apply(walk(true), t === 10);
    first.snapshot([entity(1, [0, 0, -3])], 5, null, 0, 0);
    expect(Math.abs(first.drawn(1)[2])).toBeGreaterThan(1); // it walked
    const second = new FirstPerson({ arena: WALLED, weapon: "smg", myPiece: "bishop", spawnPos: [3, 0, 3] });
    expect(second.drawn(1)).toEqual([3, 0, 3]);
    expect(second.seen(1000).entities).toEqual([]);
    expect(second.pending).toBe(0);
  });

  test("F8: a snapshot of the own motion reconciles the prediction", () => {
    const d = pistolDuel();
    d.snapshot([], 5, motion([1, 0, 0]), 0, 0);
    expect(d.drawn(1)).toEqual([1, 0, 0]);
  });

  test("F9: snapshots feed the interpolated view; a resume drops unsent inputs", () => {
    const d = pistolDuel();
    d.snapshot([entity(7, [2, 0, 0])], 5, null, 0, 0);
    expect(d.seen(0).entities.map((e) => e.id)).toEqual([7]);

    const r = pistolDuel();
    for (let t = 0; t < 3; t++) r.apply(walk(true), false);
    r.resumed();
    r.snapshot([], 6, motion([0, 0, 0]), 0, 0);
    expect(r.drawn(1)).toEqual([0, 0, 0]);
  });
});
