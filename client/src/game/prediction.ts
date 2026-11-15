// Client-side prediction for the local player: apply inputs immediately,
// then on each snapshot rewind to the server position and replay inputs the
// server has not yet acknowledged.
import type { InputFrame, Vec3 } from "../net/protocol";
import { TICK_DT } from "../net/protocol";
import { step } from "./movement";

export class Predictor {
  pos: Vec3 = [0, 0, 0];
  private pending: InputFrame[] = [];

  /** Start over at `pos` with no inputs awaiting acknowledgement. */
  reset(pos: Vec3): void {
    this.pos = pos;
    this.pending = [];
  }

  /** Apply a locally generated input and remember it for replay. */
  apply(input: InputFrame): void {
    this.pending.push(input);
    this.pos = step(this.pos, input, TICK_DT);
  }

  /** Correct against authoritative state. */
  reconcile(serverPos: Vec3, ackSeq: number): void {
    this.pending = this.pending.filter((i) => i.seq > ackSeq);
    let pos = serverPos;
    for (const input of this.pending) pos = step(pos, input, TICK_DT);
    this.pos = pos;
  }
}
