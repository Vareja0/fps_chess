// The **Connection indicator**'s reading (plan connection-indicator D9): the
// median of the last pongs' round-trip times, graded good, fair or poor.
// Pure: time comes in as `now` (performance.now() ms).

export type ConnectionTier = "good" | "fair" | "poor";

export interface ConnectionReading {
  tier: ConnectionTier | null;
  bars: 0 | 1 | 2 | 3;
  text: string;
  /** The poor-connection toast, on the one read at which it fires (D6). */
  warning: string | null;
}

/** Under 80 ms good, under 150 fair, else poor (D3). */
export function rttTier(ms: number): ConnectionTier {
  return ms < 80 ? "good" : ms < 150 ? "fair" : "poor";
}

const SAMPLES = 5;
/** No pong for this long is a stall (D5). */
const STALL_MS = 3000;
/** Poor this long warns; good or fair this long re-arms the warning (D6). */
const STREAK_MS = 5000;
const BARS: Record<ConnectionTier, 1 | 2 | 3> = { good: 3, fair: 2, poor: 1 };

export class ConnectionMeter {
  private samples: number[] = [];
  /** The last pong, or the reset when none came since (D5). */
  private heardAt = 0;
  /** The first read of the current poor streak, or null (D6). */
  private poorSince: number | null = null;
  /** The first read of the current good-or-fair streak, or null (D6). */
  private okSince: number | null = null;
  private armed = true;

  /** A new match or a rejoin (D4): no samples, the stall clock from `now`. */
  reset(now: number): void {
    this.samples = [];
    this.heardAt = now;
    this.poorSince = null;
    this.okSince = null;
    this.armed = true;
  }

  pong(rttMs: number, now: number): void {
    this.samples.push(rttMs);
    if (this.samples.length > SAMPLES) this.samples.shift();
    this.heardAt = now;
  }

  read(now: number): ConnectionReading {
    const stalled = now - this.heardAt >= STALL_MS;
    const ms = stalled ? null : median(this.samples);
    const tier = stalled ? "poor" : ms === null ? null : rttTier(ms);
    if (tier === null) return { tier, bars: 0, text: "— ms", warning: null };
    // `ms` is null here only when stalled.
    return { tier, bars: BARS[tier], text: ms === null ? "— ms" : `${ms} ms`, warning: this.warn(tier, ms, now) };
  }

  /** The toast once a poor streak reaches STREAK_MS while armed (D6). */
  private warn(tier: ConnectionTier, ms: number | null, now: number): string | null {
    if (tier !== "poor") {
      this.poorSince = null;
      this.okSince ??= now;
      if (now - this.okSince >= STREAK_MS) this.armed = true;
      return null;
    }
    this.okSince = null;
    this.poorSince ??= now;
    if (!this.armed || now - this.poorSince < STREAK_MS) return null;
    this.armed = false;
    return `Poor connection: ${ms === null ? "no response" : `${ms} ms`}`;
  }
}

/** The rounded median, or null with no samples (D4). */
function median(values: number[]): number | null {
  if (values.length === 0) return null;
  const sorted = [...values].sort((a, b) => a - b);
  const mid = sorted.length >> 1;
  const value = sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
  return Math.round(value);
}
