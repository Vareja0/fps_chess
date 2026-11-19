// Remote entities are drawn slightly in the past, interpolated between the
// two snapshots that bracket the render time. Snapshots are placed on the
// server's tick timeline (tick × TICK_MS), mapped to local time by the least
// delayed arrival seen, so uneven arrivals do not bend the motion (plan
// adaptive-interpolation D1). The sample also reports which server tick the
// view corresponds to, so inputs can carry it for lag compensation (plan
// lag-compensation D4).
import { TICK_DT, type EntityState, type NetId } from "../net/protocol";

/** One server tick, ms. */
const TICK_MS = TICK_DT * 1000;
/** The interpolation delay after a reset, ms (plan adaptive-interpolation D4). */
export const INITIAL_DELAY_MS = 100;
const MAX_BUFFER = 32;
/** Arrivals remembered for the timeline (2 s at 30 Hz, D1). */
const WINDOW = 60;
/** An arrival this much later than the timeline expects restarts it (D4). */
const RESET_LATE_MS = 500;

interface Timed {
  /** The server tick this snapshot carries (Snapshot.tick). */
  tick: number;
  entities: Map<NetId, EntityState>;
}

/** What `sample` saw: the interpolated entities and the tick of the view. */
export interface Sample {
  entities: EntityState[];
  tick: number;
}

export class Interpolator {
  private buffer: Timed[] = [];
  /** Recent arrival offsets, `at − tick × TICK_MS`, oldest first. */
  private offsets: number[] = [];
  /** The least delayed recent arrival offset. */
  private base = 0;
  /** Local time minus this is the drawn point of the timeline, ms; null before a push. */
  private renderOffset: number | null = null;

  /** The interpolation delay in use, ms. */
  get delayMs(): number {
    return this.renderOffset === null ? INITIAL_DELAY_MS : this.renderOffset - this.base;
  }

  /** The render offset in use, ms (tests). */
  get renderOffsetMs(): number {
    return this.renderOffset ?? INITIAL_DELAY_MS;
  }

  /** Forget all buffered snapshots and the timeline (e.g. a new match starts). */
  clear(): void {
    this.buffer = [];
    this.offsets = [];
    this.renderOffset = null;
  }

  push(entities: EntityState[], tick: number, at = performance.now()): void {
    this.buffer.push({ tick, entities: new Map(entities.map((e) => [e.id, e])) });
    if (this.buffer.length > MAX_BUFFER) this.buffer.shift();
    const offset = at - tick * TICK_MS;
    if (this.offsets.length === 0 || offset - this.base > RESET_LATE_MS) {
      this.offsets = [offset];
      this.base = offset;
      this.renderOffset = offset + INITIAL_DELAY_MS;
      return;
    }
    this.offsets.push(offset);
    if (this.offsets.length > WINDOW) this.offsets.shift();
    this.base = Math.min(...this.offsets);
  }

  /** Interpolated entity states at the render tick, and the view tick. */
  sample(now = performance.now()): Sample {
    const buf = this.buffer;
    if (buf.length === 0 || this.renderOffset === null) return { entities: [], tick: 0 };
    const r = (now - this.renderOffset) / TICK_MS;

    // The newest snapshot at or before the render tick (or the first), and the next.
    let i = buf.length - 1;
    while (i > 0 && buf[i].tick > r) i--;
    const a = buf[i];
    const b = buf[i + 1] ?? a;
    const span = b.tick - a.tick;
    const alpha = span > 0 ? Math.min(1, Math.max(0, (r - a.tick) / span)) : 0;
    const tick = Math.floor(a.tick + span * alpha);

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
    return { entities: out, tick };
  }
}

function lerpAngle(a: number, b: number, t: number): number {
  let d = b - a;
  while (d > Math.PI) d -= 2 * Math.PI;
  while (d < -Math.PI) d += 2 * Math.PI;
  return a + d * t;
}
