// Remote entities are drawn slightly in the past, interpolated between the
// two snapshots that bracket the render time. Hides network jitter.
import type { EntityState, NetId } from "../net/protocol";

/** How far behind real time remote entities are rendered, ms. */
export const INTERP_DELAY_MS = 100;
const MAX_BUFFER = 32;

interface Timed {
  at: number;
  entities: Map<NetId, EntityState>;
}

export class Interpolator {
  private buffer: Timed[] = [];

  /** Forget all buffered snapshots (e.g. a new match starts). */
  clear(): void {
    this.buffer = [];
  }

  push(entities: EntityState[], at = performance.now()): void {
    this.buffer.push({ at, entities: new Map(entities.map((e) => [e.id, e])) });
    if (this.buffer.length > MAX_BUFFER) this.buffer.shift();
  }

  /** Interpolated entity states at `now - INTERP_DELAY_MS`. */
  sample(now = performance.now()): EntityState[] {
    const t = now - INTERP_DELAY_MS;
    const buf = this.buffer;
    if (buf.length === 0) return [];

    let i = buf.length - 1;
    while (i > 0 && buf[i - 1].at > t) i--;
    const b = buf[i];
    const a = i > 0 ? buf[i - 1] : b;
    const span = b.at - a.at;
    const alpha = span > 0 ? Math.min(1, Math.max(0, (t - a.at) / span)) : 1;

    const out: EntityState[] = [];
    for (const eb of b.entities.values()) {
      const ea = a.entities.get(eb.id) ?? eb;
      out.push({
        ...eb,
        pos: [
          ea.pos[0] + (eb.pos[0] - ea.pos[0]) * alpha,
          ea.pos[1] + (eb.pos[1] - ea.pos[1]) * alpha,
          ea.pos[2] + (eb.pos[2] - ea.pos[2]) * alpha,
        ],
        yaw: lerpAngle(ea.yaw, eb.yaw, alpha),
      });
    }
    return out;
  }
}

function lerpAngle(a: number, b: number, t: number): number {
  let d = b - a;
  while (d > Math.PI) d -= 2 * Math.PI;
  while (d < -Math.PI) d += 2 * Math.PI;
  return a + d * t;
}
