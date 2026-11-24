// Footsteps and landings from a body's successive samples (plan game-audio D9).
// Separate from `BodyFeel`'s stride (walk dust): dust steps every 0.6 m and
// lands on a fall-speed threshold; sound steps every 2.2 m and lands on airtime.
import type { Vec3 } from "../net/protocol";

/** Horizontal distance between footsteps, m. */
export const STEP_M = 2.2;
/** Shortest time in the air that ends in a landing, ms. */
export const MIN_AIRTIME_MS = 150;
/** A move longer than this between samples is a teleport (spawn, a king blink, a stall), m. */
export const TELEPORT_M = 3;

export class StepTracker {
  private prev: Vec3 | null = null;
  private grounded = true;
  private stride = 0;
  private leftAt = 0;

  /** The event this sample makes, if any: a footstep, a landing, or nothing. `nowMs` is the frame time. */
  sample(feet: Vec3, onGround: boolean, nowMs: number): "step" | "land" | null {
    const prev = this.prev;
    this.prev = [feet[0], feet[1], feet[2]];
    if (prev === null) {
      this.grounded = onGround;
      if (!onGround) this.leftAt = nowMs;
      return null;
    }
    const moved = Math.hypot(feet[0] - prev[0], feet[1] - prev[1], feet[2] - prev[2]);
    if (moved > TELEPORT_M) {
      this.grounded = onGround;
      this.stride = 0;
      if (!onGround) this.leftAt = nowMs;
      return null;
    }
    if (!onGround) {
      if (this.grounded) {
        this.grounded = false;
        this.leftAt = nowMs;
        this.stride = 0;
      }
      return null;
    }
    if (!this.grounded) {
      this.grounded = true;
      this.stride = 0;
      return nowMs - this.leftAt >= MIN_AIRTIME_MS ? "land" : null;
    }
    this.stride += Math.hypot(feet[0] - prev[0], feet[2] - prev[2]);
    if (this.stride >= STEP_M - 1e-9) {
      this.stride -= STEP_M;
      return "step";
    }
    return null;
  }

  /** Forget the body: the next sample only records where it is. */
  reset(): void {
    this.prev = null;
    this.grounded = true;
    this.stride = 0;
  }
}
