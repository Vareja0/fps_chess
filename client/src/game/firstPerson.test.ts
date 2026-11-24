// The client's duel state (plan first-person): real collaborators, no mocks.
import { describe, expect, test } from "vitest";
import type { Arena, EntityState, InputFrame, Vec3 } from "../net/protocol";
import { FirstPerson, impactTiming } from "./firstPerson";
import { aimDir, cameraSpaceToWorld, EYE_HEIGHT, SHOTGUN_PELLETS, shotgunPattern } from "./aim";
import { CameraFeel } from "./cameraFeel";
import { arrivalMs } from "../render/streak";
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
  pose: { hop: 0, forward: 0, right: 0, squash: 0 },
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
    for (let t = 0; t < 30; t++) first.apply(walk(true), false);
    first.apply(walk(false), true);
    first.snapshot([entity(1, [0, 0, -3])], 5, null, 0, 0);
    expect(first.pending).toBe(1);
    expect(first.seen(0).entities).toHaveLength(1);
    const second = new FirstPerson({ arena: WALLED, weapon: "smg", myPiece: "bishop", spawnPos: [3, 0, 3] });
    expect(second.drawn(1)).toEqual([3, 0, 3]);
    expect(second.seen(1000).entities).toEqual([]);
    expect(second.pending).toBe(0);
    expect(second.shots(1, 0, 0, [0, 0, 0])).toBeNull();
    second.apply(walk(true), false);
    expect(second.pending).toBe(0); // no pull, nothing to draw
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

describe("FirstPerson: own shots, feel and impacts (plan first-person)", () => {
  const ZERO: Vec3 = [0, 0, 0];

  test("F3: one pistol pull: one casing, one tracer that stops at the wall", () => {
    const d = pistolDuel();
    d.apply(walk(false), true);
    expect(d.pending).toBe(1);
    const s = d.shots(1, 0, 0, ZERO)!;
    expect(s.count).toBe(1);
    expect(s.muzzle).toEqual([0, EYE_HEIGHT, 0]);
    expect(s.tracers).toHaveLength(1);
    expect(s.tracers[0].dir).toEqual(aimDir(0, 0));
    expect(s.tracers[0].length).toBeCloseTo(5, 1); // the wall's face at z = -5
    expect(d.pending).toBe(0);
    expect(d.shots(1, 0, 0, ZERO)).toBeNull();
  });

  test("F4: a shotgun pull draws its pellets along the fixed pattern", () => {
    const d = new FirstPerson({ arena: WALLED, weapon: "shotgun", myPiece: "knight", spawnPos: ZERO });
    d.apply({ ...walk(false), yaw: 0.2, pitch: 0.1 }, true);
    const s = d.shots(1, 0.2, 0.1, ZERO)!;
    expect(s.count).toBe(1);
    expect(s.tracers.map((t) => t.dir)).toEqual(shotgunPattern(0.2, 0.1));
    expect(s.tracers).toHaveLength(SHOTGUN_PELLETS);
  });

  test("F5: two pulls before one draw: two casings, a tracer for each aim", () => {
    const d = pistolDuel();
    d.apply({ ...walk(false), yaw: 0.1 }, true);
    d.apply({ ...walk(false), yaw: -0.1 }, true);
    const s = d.shots(1, 0, 0, ZERO)!;
    expect(s.count).toBe(2);
    expect(s.tracers.map((t) => t.dir)).toEqual([aimDir(0.1, 0), aimDir(-0.1, 0)]);
    expect(d.pending).toBe(0);
  });

  test("F6: the muzzle rides on the previous frame's camera feel", () => {
    const d = pistolDuel();
    let feel = { offsetY: 0, roll: 0, fovDelta: 0 };
    for (let t = 0; t < 20; t++) {
      d.apply(walk(true), false);
      feel = d.frame(1, 0, 16).feel;
    }
    expect(feel.offsetY).not.toBe(0); // walking bobs the camera
    d.apply(walk(true), true);
    const s = d.shots(1, 0, 0, ZERO)!;
    expect(s.muzzle[1]).toBeCloseTo(d.drawn(1)[1] + EYE_HEIGHT + feel.offsetY, 9);
    expect(d.eye(1)[1]).toBeCloseTo(d.drawn(1)[1] + EYE_HEIGHT + feel.offsetY, 9);
  });

  test("F6b: the muzzle offset is turned by the aim and the previous frame's roll", () => {
    const d = pistolDuel();
    let feel = { offsetY: 0, roll: 0, fovDelta: 0 };
    for (let t = 0; t < 20; t++) {
      d.apply({ ...walk(false), move_x: 1 }, false); // strafing rolls the camera
      feel = d.frame(1, 0.3, 16).feel;
    }
    expect(feel.roll).not.toBe(0);
    d.apply({ ...walk(false), move_x: 1, yaw: 0.3, pitch: -0.1 }, true);
    const offset: Vec3 = [0.2, -0.1, -0.3];
    const eye = d.eye(1);
    const s = d.shots(1, 0.3, -0.1, offset)!;
    const off = cameraSpaceToWorld(0.3, -0.1, feel.roll, offset);
    const unrolled = cameraSpaceToWorld(0.3, -0.1, 0, offset);
    expect(off).not.toEqual(unrolled);
    s.muzzle.forEach((v, i) => expect(v).toBeCloseTo(eye[i] + off[i], 9));
  });

  test("F2 (rest): a new duel's camera feel and muzzle start from rest", () => {
    const first = pistolDuel();
    for (let t = 0; t < 30; t++) {
      first.apply(walk(true), false);
      first.frame(1, 0, 16);
    }
    const second = pistolDuel([3, 0, 3]);
    const fresh = new CameraFeel().update(second.motion, 0, 16);
    expect(second.frame(1, 0, 16).feel).toEqual(fresh);
    const third = pistolDuel([3, 0, 3]);
    third.apply(walk(false), true);
    expect(third.shots(1, 0, 0, ZERO)!.muzzle).toEqual([3, EYE_HEIGHT, 3]);
  });

  test("F11: a fall lands once", () => {
    const d = pistolDuel([0, 2, 0]);
    let landings = 0;
    for (let t = 0; t < 120; t++) {
      d.apply(walk(false), false);
      if (d.frame(1, 0, 16).landing !== null) landings++;
    }
    expect(d.motion.onGround).toBe(true);
    expect(landings).toBe(1);
  });

  test("F7: an impact lands when its tracer arrives; own ones a round trip early", () => {
    const d = pistolDuel();
    const at = { origin: [0, EYE_HEIGHT, 0] as Vec3, dir: [0, 0, -1] as Vec3, length: 5 };
    expect(d.impact({ ...at, mine: true, onWorld: true }, 40).delayMs).toBe(Math.max(0, arrivalMs(5) - 40));
    expect(d.impact({ ...at, mine: false, onWorld: true }, 40).delayMs).toBe(arrivalMs(5));
    expect(d.impact({ ...at, mine: true, onWorld: true }, 1e6).delayMs).toBe(0);
    expect(d.impact({ ...at, mine: false, onWorld: true }, 40).surface?.kind).toBe("box");
    expect(d.impact({ ...at, mine: false, onWorld: false }, 40).surface).toBeNull();
  });

  test("F10: with no duel, an impact still finds the floor", () => {
    const down = { origin: [0, EYE_HEIGHT, 0] as Vec3, dir: [0, -1, 0] as Vec3, length: EYE_HEIGHT, mine: false, onWorld: true };
    expect(impactTiming(down, 40, [], []).surface?.kind).toBe("floor");
    const d = pistolDuel();
    const ahead = { ...down, dir: [0, 0, -1] as Vec3, length: 5 };
    expect(d.impact(ahead, 40)).toEqual(impactTiming(ahead, 40, WALLED.boxes, WALLED.ramps));
  });
});
