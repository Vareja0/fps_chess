// Client-side prediction for the local player: apply inputs immediately on
// the motion state (ADR-0007), then on each snapshot restart from the
// server's state and replay inputs the server has not yet acknowledged.
// Smoothing: the player is drawn between the start and end of the latest
// tick (plan: docs/plans/smooth-own-movement.md).
import type { Aabb, InputFrame, Ramp, Vec3 } from "../net/protocol";
import { TICK_DT } from "../net/protocol";
import { atRest, cloneState as copy, step, type MotionState, type Trait } from "./movement";

export class Predictor {
  private current: MotionState = atRest([0, 0, 0]);
  /** Position at the start of the latest tick. */
  private prev: Vec3 = [0, 0, 0];
  private pending: InputFrame[] = [];
  /** The duel's walls and cover (`setArena`; none until the first duel). */
  private boxes: readonly Aabb[] = [];
  /** The duel's ramps (`setArena`). */
  private ramps: readonly Ramp[] = [];
  /** Our piece's trait (`setTrait`; none until the first duel: the key does nothing). */
  private trait: Trait | null = null;

  /** The latest tick's motion state (a copy). */
  get state(): MotionState {
    return copy(this.current);
  }

  /** Start over at rest on the ground at `pos` (duel start, rejoin). */
  reset(pos: Vec3): void {
    this.current = atRest(pos);
    this.prev = [...pos];
    this.pending = [];
  }

  /** Forget unacknowledged inputs, keep the motion (resume, leaving first person). */
  dropPending(): void {
    this.pending = [];
    this.prev = [...this.current.pos];
  }

  /**
   * The duel's walls and cover, from the duel phase (plan arena D6, D8).
   * Idempotent; set before the duel's first step or reconcile, re-sent duel
   * states (pause, resume, rejoin) call it again with the same boxes.
   */
  setArena(boxes: readonly Aabb[], ramps: readonly Ramp[] = []): void {
    this.boxes = boxes;
    this.ramps = ramps;
  }

  /** Our piece's trait (plan traits D11); set with the arena, before any step or reconcile. */
  setTrait(trait: Trait): void {
    this.trait = trait;
  }

  /** Apply a locally generated input and remember it for replay. */
  apply(input: InputFrame): void {
    this.pending.push(input);
    this.prev = this.current.pos;
    this.current = step(this.current, input, TICK_DT, this.boxes, this.trait, this.ramps);
  }

  /** A tick with no input: nothing moves, so the blend settles. */
  hold(): void {
    this.prev = this.current.pos;
  }

  /** Correct against the server's motion state; the blend shifts with it. */
  reconcile(server: MotionState, ackSeq: number): void {
    this.pending = this.pending.filter((i) => i.seq > ackSeq);
    let s = copy(server);
    for (const input of this.pending) s = step(s, input, TICK_DT, this.boxes, this.trait, this.ramps);
    this.prev = add(this.prev, sub(s.pos, this.current.pos));
    this.current = s;
  }

  /** Where to draw the player, `alpha` (0..1) of the way through the latest tick. */
  drawn(alpha: number): Vec3 {
    const t = Math.min(1, Math.max(0, alpha));
    return lerp(this.prev, this.current.pos, t);
  }
}

const add = (a: Vec3, b: Vec3): Vec3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const sub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const lerp = (a: Vec3, b: Vec3, t: number): Vec3 => add(a, sub(b, a).map((v) => v * t) as Vec3);
