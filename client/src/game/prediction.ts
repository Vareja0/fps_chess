// Client-side prediction for the local player: apply inputs immediately,
// then on each snapshot rewind to the server position and replay inputs the
// server has not yet acknowledged. Smoothing: the player is drawn between
// the start and end of the latest tick (plan: docs/plans/smooth-own-movement.md).
import type { InputFrame, Vec3 } from "../net/protocol";
import { TICK_DT } from "../net/protocol";
import { stepPosition } from "./movement";

export class Predictor {
  /** Predicted position at the end of the latest tick. */
  pos: Vec3 = [0, 0, 0];
  /** Position at the start of the latest tick. */
  private prev: Vec3 = [0, 0, 0];
  private pending: InputFrame[] = [];

  /** Start over at `pos` with no inputs awaiting acknowledgement. */
  reset(pos: Vec3): void {
    this.pos = [...pos];
    this.prev = [...pos];
    this.pending = [];
  }

  /** Apply a locally generated input and remember it for replay. */
  apply(input: InputFrame): void {
    this.pending.push(input);
    this.prev = this.pos;
    this.pos = stepPosition(this.pos, input, TICK_DT);
  }

  /** A tick with no input: nothing moves, so the blend settles. */
  hold(): void {
    this.prev = this.pos;
  }

  /** Correct against authoritative state; the blend shifts with it. */
  reconcile(serverPos: Vec3, ackSeq: number): void {
    this.pending = this.pending.filter((i) => i.seq > ackSeq);
    let pos = serverPos;
    for (const input of this.pending) pos = stepPosition(pos, input, TICK_DT);
    this.prev = add(this.prev, sub(pos, this.pos));
    this.pos = [...pos];
  }

  /** Where to draw the player, `alpha` (0..1) of the way through the latest tick. */
  drawn(alpha: number): Vec3 {
    const t = Math.min(1, Math.max(0, alpha));
    return lerp(this.prev, this.pos, t);
  }
}

const add = (a: Vec3, b: Vec3): Vec3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const sub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const lerp = (a: Vec3, b: Vec3, t: number): Vec3 => add(a, sub(b, a).map((v) => v * t) as Vec3);
