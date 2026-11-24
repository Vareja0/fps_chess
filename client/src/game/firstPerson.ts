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

export interface FirstPersonSetup {
  arena: Arena;
  weapon: WeaponKind;
  /** Our own piece: its trait drives prediction (plan traits D3). */
  myPiece: PieceKind;
  spawnPos: Vec3;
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
}
