// The client's duel state (plan first-person): the own player's prediction,
// camera feel and landing dust, the opponent's interpolation, the duel's arena,
// the own weapon and trait, and the own shots to draw. One object per duel:
// created from the `enterDuel` effect, dropped when the duel ends, so nothing
// carries over to the next (GLOSSARY: First-person view). Pure: it returns
// what to draw, `main.ts` draws it.
import type { Aabb, Arena, EntityState, InputFrame, PieceKind, Ramp, Vec3, WeaponKind } from "../net/protocol";
import { Predictor } from "./prediction";
import { Interpolator, type Sample } from "./interpolation";
import { traitFor, type MotionState, type Trait } from "./movement";
import { CameraFeel, type Feel } from "./cameraFeel";
import { BodyFeel } from "./bodyFeel";
import { aimDir, cameraSpaceToWorld, EYE_HEIGHT, shotgunPattern } from "./aim";
import { ownTracerLength, surfaceAt, type Surface } from "./arena";
import { arrivalMs } from "../render/streak";

export interface FirstPersonSetup {
  arena: Arena;
  weapon: WeaponKind;
  /** Our own piece: its trait drives prediction (plan traits D3). */
  myPiece: PieceKind;
  spawnPos: Vec3;
}

/** The own shots of a frame, to draw (plans muzzle D3, bullet-effects D2/D4/D9, arena D5). */
export interface OwnShots {
  /** Trigger pulls: one casing each (a shotgun's pellets share theirs). */
  count: number;
  /** Where the tracers start. */
  muzzle: Vec3;
  /** One per bullet or pellet, ending at the first wall, cover, ramp or the floor. */
  tracers: { dir: Vec3; length: number }[];
}

/** What a frame draws of the own player. */
export interface FirstPersonFrame {
  /** The own feet, drawn between ticks. */
  feet: Vec3;
  feel: Feel;
  /** A landing's strength this frame (its dust, plan walk-dust D6), else null. */
  landing: number | null;
}

/** An impact as the effect gives it. */
export interface ImpactShot {
  origin: Vec3;
  dir: Vec3;
  length: number;
  /** Our own shot (its tracer started a round trip ago). */
  mine: boolean;
  /** It hit the world, not a body. */
  onWorld: boolean;
}

/**
 * When an impact lands and on what (plan bullet-effects D3, D5): when its tracer gets there; an own tracer started at
 * fire time, about a round trip ago. Free so that an impact after the duel ends uses an empty arena, as before.
 */
export function impactTiming(
  e: ImpactShot,
  rttMs: number,
  boxes: readonly Aabb[],
  ramps: readonly Ramp[],
): { delayMs: number; surface: Surface | null } {
  const arrival = arrivalMs(e.length);
  return {
    delayMs: e.mine ? Math.max(0, arrival - rttMs) : arrival,
    surface: e.onWorld ? surfaceAt(e.origin, e.dir, e.length, boxes, ramps) : null,
  };
}

export class FirstPerson {
  readonly weapon: WeaponKind;
  readonly trait: Trait;
  private readonly predictor = new Predictor();
  private readonly interp = new Interpolator();
  private readonly boxes: readonly Aabb[];
  private readonly ramps: readonly Ramp[];
  /** Own trigger pulls since the last `shots` call: their aims. */
  private readonly pulls: { yaw: number; pitch: number }[] = [];
  /** First-person bob, landing dip, strafe roll and FOV kick (cosmetic). */
  private readonly cameraFeel = new CameraFeel();
  /** The own body's motion, only for its landing dust (plan walk-dust D6). */
  private readonly ownFeet = new BodyFeel();
  /** The feel the last `frame` returned: `shots` runs before this frame's `frame`, so it is the previous frame's (muzzle D4). */
  private feel: Feel = { offsetY: 0, roll: 0, fovDelta: 0, swing: 0 };

  constructor(setup: FirstPersonSetup) {
    this.weapon = setup.weapon;
    this.trait = traitFor(setup.myPiece);
    this.boxes = setup.arena.boxes;
    this.ramps = setup.arena.ramps;
    this.predictor.setArena(this.boxes, this.ramps);
    this.predictor.setTrait(this.trait);
    this.predictor.reset(setup.spawnPos);
  }

  /** A snapshot: the opponent's interpolation, and our motion (when found) reconciles the prediction. */
  snapshot(entities: EntityState[], tick: number, me: MotionState | null, ackSeq: number, at = performance.now()): void {
    this.interp.push(entities, tick, at);
    if (me) this.predictor.reconcile(me, ackSeq);
  }

  /** A paused duel runs again: inputs sent before the pause were dropped by the server. */
  resumed(): void {
    this.predictor.dropPending();
  }

  /** What the player sees: the interpolated entities and the tick they show (lag compensation D4). */
  seen(now: number): Sample {
    return this.interp.sample(now);
  }

  /** A tick with no input (frozen). */
  hold(): void {
    this.predictor.hold();
  }

  /** A tick with `input`; `pulled` when the local weapon fired on it. */
  apply(input: InputFrame, pulled: boolean): void {
    this.predictor.apply(input);
    if (pulled) this.pulls.push({ yaw: input.yaw, pitch: input.pitch });
  }

  /** Own trigger pulls waiting to be drawn. */
  get pending(): number {
    return this.pulls.length;
  }

  /** The latest tick's own motion state. */
  get motion(): MotionState {
    return this.predictor.state;
  }

  /** The own feet, drawn between ticks (smoothing). */
  drawn(alpha: number): Vec3 {
    return this.predictor.drawn(alpha);
  }

  /**
   * The own pulls since the last call, to draw (null if none): kick the gun first and pass its muzzle's camera-space
   * offset (`scene.muzzleCameraSpace`), so this shot's kick is in the muzzle (muzzle D3). Clears the pulls.
   */
  shots(alpha: number, yaw: number, pitch: number, muzzleOffset: Vec3): OwnShots | null {
    if (this.pulls.length === 0) return null;
    const eye = this.eye(alpha);
    const off = cameraSpaceToWorld(yaw, pitch, this.feel.roll, muzzleOffset);
    const muzzle: Vec3 = [eye[0] + off[0], eye[1] + off[1], eye[2] + off[2]];
    const tracers: OwnShots["tracers"] = [];
    for (const aim of this.pulls) {
      // The aim from the eye, so tracers converge on the crosshair; the shotgun along the server's pattern.
      const dirs = this.weapon === "shotgun" ? shotgunPattern(aim.yaw, aim.pitch) : [aimDir(aim.yaw, aim.pitch)];
      for (const dir of dirs) tracers.push({ dir, length: ownTracerLength(muzzle, dir, this.boxes, this.ramps) });
    }
    const count = this.pulls.length;
    this.pulls.length = 0;
    return { count, muzzle, tracers };
  }

  /** One drawn frame: steps the camera feel and the own feet (`dtMs` 0 while paused). */
  frame(alpha: number, yaw: number, dtMs: number): FirstPersonFrame {
    this.feel = this.cameraFeel.update(this.predictor.state, yaw, dtMs);
    const feet = this.predictor.drawn(alpha);
    this.ownFeet.update(feet, yaw, this.predictor.state.onGround, dtMs);
    return { feet, feel: this.feel, landing: this.ownFeet.lastLanding };
  }

  /** The eye: the drawn feet, eye height, and the last frame's bob (the audio listener and the muzzle). */
  eye(alpha: number): Vec3 {
    const p = this.predictor.drawn(alpha);
    return [p[0], p[1] + EYE_HEIGHT + this.feel.offsetY, p[2]];
  }

  /** When an impact lands and on what, in this duel's arena. */
  impact(e: ImpactShot, rttMs: number): { delayMs: number; surface: Surface | null } {
    return impactTiming(e, rttMs, this.boxes, this.ramps);
  }
}
