// Remote entities are drawn slightly in the past, interpolated between the
// two snapshots that bracket the render time. Snapshots are placed on the
// server's tick timeline (tick × TICK_MS), mapped to local time by the least
// delayed arrival seen, so uneven arrivals do not bend the motion (plan
// adaptive-interpolation D1). The sample also reports which server tick the
// view corresponds to, so inputs can carry it for lag compensation (plan
// lag-compensation D4).
import { TICK_DT, ticks, type EntityState, type NetId } from "../net/protocol";

/** One server tick, ms. */
const TICK_MS = TICK_DT * 1000;
/** The interpolation delay after a reset, ms (plan adaptive-interpolation D4). */
export const INITIAL_DELAY_MS = 100;
/** The delay's clamp, ms (D2). */
export const MIN_DELAY_MS = 50;
export const MAX_DELAY_MS = 150;
/** How fast the render offset eases toward its target, ms per second (D3). */
export const SLEW_MS_PER_S = 20;
/** A gap this large (a stall's backlog) is closed at once (D3). */
export const SNAP_MS = 250;
/** Margin over a tick plus the 95th-percentile lateness, ms (D2). */
const MARGIN_MS = 10;
/** Easing starts above this gap and stops at or below the next, ms (D3). */
const SLEW_START_MS = 5;
const SLEW_STOP_MS = 0.5;
/** Longest time step one sample may ease by, ms (D3). */
const MAX_DT_MS = 100;
/** Snapshots kept (≈ 1 s, plan tick-60 D2). */
const MAX_BUFFER = ticks(1067);
/** Arrivals remembered for the timeline (2 s, D1; plan tick-60 D2). */
const WINDOW = ticks(2000);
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
  /** Where the render offset is heading: `base` + the target delay (D2). */
  private target = 0;
  private slewing = false;
  /** The previous sample's time; null after a reset (its step is 0). */
  private lastNow: number | null = null;

  /** The interpolation delay in use, ms. */
  get delayMs(): number {
    return this.renderOffset === null ? INITIAL_DELAY_MS : this.renderOffset - this.base;
  }

  /** The render offset in use, ms (tests; before any push, the initial delay as a placeholder). */
  get renderOffsetMs(): number {
    return this.renderOffset ?? INITIAL_DELAY_MS;
  }

  /** Forget all buffered snapshots and the timeline (e.g. a new match starts). */
  clear(): void {
    this.buffer = [];
    this.offsets = [];
    this.renderOffset = null;
    this.slewing = false;
    this.lastNow = null;
  }

  push(entities: EntityState[], tick: number, at = performance.now()): void {
    this.buffer.push({ tick, entities: new Map(entities.map((e) => [e.id, e])) });
    if (this.buffer.length > MAX_BUFFER) this.buffer.shift();
    const offset = at - tick * TICK_MS;
    if (this.offsets.length === 0 || offset - this.base > RESET_LATE_MS) {
      this.restart(offset);
    } else {
      this.offsets.push(offset);
      if (this.offsets.length > WINDOW) this.offsets.shift();
      this.base = Math.min(...this.offsets);
    }
    this.retarget();
  }

  /** A new timeline from `offset` at the initial delay; the snapshot buffer is kept (D4). */
  private restart(offset: number): void {
    this.offsets = [offset];
    this.base = offset;
    this.renderOffset = offset + INITIAL_DELAY_MS;
    this.slewing = false;
    this.lastNow = null;
  }

  /** The target offset: `base` + 1 tick + p95 lateness + margin, clamped (D2). */
  private retarget(): void {
    const late = this.offsets.map((o) => o - this.base).sort((x, y) => x - y);
    const p95 = late.length < 2 ? 0 : late[Math.floor(0.95 * (late.length - 1))];
    const delay = Math.min(MAX_DELAY_MS, Math.max(MIN_DELAY_MS, TICK_MS + p95 + MARGIN_MS));
    this.target = this.base + delay;
  }

  /** Ease the render offset toward its target by `now`'s time step, or snap (D3). */
  private ease(now: number): void {
    if (this.renderOffset === null) return;
    // The time step: 0 on the first sample after a reset, never negative,
    // at most MAX_DT_MS; the previous time only moves forward.
    const dt = this.lastNow === null ? 0 : Math.min(MAX_DT_MS, Math.max(0, now - this.lastNow));
    this.lastNow = this.lastNow === null ? now : Math.max(this.lastNow, now);
    const gap = this.target - this.renderOffset;
    if (Math.abs(gap) > SNAP_MS) {
      this.renderOffset = this.target;
      this.slewing = false;
      return;
    }
    if (Math.abs(gap) > SLEW_START_MS) this.slewing = true;
    if (!this.slewing) return;
    this.renderOffset += Math.sign(gap) * Math.min(Math.abs(gap), (SLEW_MS_PER_S * dt) / 1000);
    if (Math.abs(this.target - this.renderOffset) <= SLEW_STOP_MS) this.slewing = false;
  }

  /** Interpolated entity states at the render tick, and the view tick. */
  sample(now = performance.now()): Sample {
    this.ease(now);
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
        // Blended like the position (plan hitbox-pose D7).
        pose: {
          hop: ea.pose.hop + (eb.pose.hop - ea.pose.hop) * alpha,
          forward: ea.pose.forward + (eb.pose.forward - ea.pose.forward) * alpha,
          right: ea.pose.right + (eb.pose.right - ea.pose.right) * alpha,
          squash: ea.pose.squash + (eb.pose.squash - ea.pose.squash) * alpha,
        },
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
