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
const BARS: Record<ConnectionTier, 1 | 2 | 3> = { good: 3, fair: 2, poor: 1 };

export class ConnectionMeter {
  private samples: number[] = [];

  pong(rttMs: number, _now: number): void {
    this.samples.push(rttMs);
    if (this.samples.length > SAMPLES) this.samples.shift();
  }

  read(_now: number): ConnectionReading {
    const ms = median(this.samples);
    if (ms === null) return { tier: null, bars: 0, text: "— ms", warning: null };
    const tier = rttTier(ms);
    return { tier, bars: BARS[tier], text: `${ms} ms`, warning: null };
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
