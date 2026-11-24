import { describe, expect, test } from "vitest";
import { ConnectionMeter, rttTier } from "./connectionMeter";

/** A meter fed `rtts` as pongs at `at`, `at + step`, …; returns it. */
function fed(rtts: number[], at = 0, step = 1000, meter = new ConnectionMeter()): ConnectionMeter {
  rtts.forEach((rtt, i) => meter.pong(rtt, at + i * step));
  return meter;
}

describe("tiers and median (plan connection-indicator M1–M5)", () => {
  test("M1: tier boundaries", () => {
    expect([0, 79, 80, 149, 150, 900].map(rttTier)).toEqual(["good", "good", "fair", "fair", "poor", "poor"]);
  });

  test("M2: a fresh meter has no reading yet", () => {
    expect(new ConnectionMeter().read(0)).toEqual({ tier: null, bars: 0, text: "— ms", warning: null });
  });

  test("M3: the median of the last five samples", () => {
    const m = fed([40, 300, 50]);
    expect(m.read(2000)).toEqual({ tier: "good", bars: 3, text: "50 ms", warning: null });
    m.pong(60, 2500);
    m.pong(70, 2600);
    expect(m.read(2600).text).toBe("60 ms");
    m.pong(200, 2700);
    expect(m.read(2700).text).toBe("70 ms");
  });

  test("M4: an even count takes the mean of the middle two, rounded", () => {
    expect(fed([40, 61]).read(1000).text).toBe("51 ms");
    expect(fed([100.4]).read(0)).toMatchObject({ tier: "fair", text: "100 ms" });
  });

  test("M5: fair and poor", () => {
    expect(fed([100]).read(0)).toMatchObject({ tier: "fair", bars: 2, text: "100 ms" });
    expect(fed([180]).read(0)).toMatchObject({ tier: "poor", bars: 1, text: "180 ms" });
  });
});

describe("stall and reset (M6, M11)", () => {
  test("M6: no pong for 3 s is a stall, shown as poor; a pong ends it", () => {
    const silent = new ConnectionMeter();
    silent.reset(0);
    expect(silent.read(2999).tier).toBeNull();
    expect(silent.read(3000)).toEqual({ tier: "poor", bars: 1, text: "— ms", warning: null });

    const m = new ConnectionMeter();
    m.reset(0);
    m.pong(40, 1000);
    expect(m.read(3999).tier).toBe("good");
    expect(m.read(4000)).toMatchObject({ tier: "poor", text: "— ms" });
    m.pong(100, 4500);
    expect(m.read(4500)).toMatchObject({ tier: "good", text: "70 ms" });
  });

  test("M11: reset forgets the samples and restarts the stall clock", () => {
    const m = fed([200, 200, 200]);
    m.reset(10_000);
    expect(m.read(12_999)).toEqual({ tier: null, bars: 0, text: "— ms", warning: null });
    expect(m.read(13_000).tier).toBe("poor");
  });
});

/** What `play` saw: the tier at each read and the warnings with their times. */
interface Log {
  tiers: Map<number, string | null>;
  warnings: [number, string][];
}
const newLog = (): Log => ({ tiers: new Map(), warnings: [] });

/** Pongs `rtt` at each of `times`, reading right after each (time only moves forward); logs into `log`. */
function play(m: ConnectionMeter, rtt: number, times: number[], log: Log = newLog()): Log {
  for (const t of times) {
    m.pong(rtt, t);
    look(m, t, log);
  }
  return log;
}
/** One read at `t`, logged. */
function look(m: ConnectionMeter, t: number, log: Log): ReturnType<ConnectionMeter["read"]> {
  const r = m.read(t);
  log.tiers.set(t, r.tier);
  if (r.warning) log.warnings.push([t, r.warning]);
  return r;
}
const every = (from: number, to: number) => Array.from({ length: (to - from) / 1000 + 1 }, (_, i) => from + i * 1000);

describe("the poor-connection warning (M7, M9)", () => {
  test("M7: after 5 s poor, once", () => {
    const m = new ConnectionMeter();
    const log = play(m, 200, every(0, 4000));
    look(m, 4999, log);
    expect(log.warnings).toEqual([]);
    look(m, 5000, log);
    look(m, 5001, log);
    play(m, 200, every(6000, 20_000), log);
    expect(log.warnings).toEqual([[5000, "Poor connection: 200 ms"]]);
  });

  test("M9: a stall warns with no response, also when a poor streak turns into one", () => {
    const silent = new ConnectionMeter();
    const log = newLog();
    look(silent, 3000, log);
    look(silent, 7999, log);
    look(silent, 8000, log);
    expect(log.tiers.get(3000)).toBe("poor");
    expect(log.warnings).toEqual([[8000, "Poor connection: no response"]]);

    const m = new ConnectionMeter();
    const poor = play(m, 200, every(0, 2000));
    look(m, 5000, poor);
    expect(poor.warnings).toEqual([[5000, "Poor connection: no response"]]);
  });
});

describe("streak breaks and re-arm (M8, M10, M11)", () => {
  /** M8's base: warned at 5000, then pongs of 20 make the median good from 8000. */
  function warnedThenGood(): ConnectionMeter {
    const m = new ConnectionMeter();
    expect(play(m, 200, every(0, 5000)).warnings).toEqual([[5000, "Poor connection: 200 ms"]]);
    const log = play(m, 20, every(6000, 8000));
    expect([log.tiers.get(7000), log.tiers.get(8000)]).toEqual(["poor", "good"]);
    return m;
  }

  test("M8a: 5 s of good or fair re-arms the warning", () => {
    const m = warnedThenGood();
    const log = play(m, 20, every(9000, 13_000));
    play(m, 300, every(14_000, 20_000), log);
    look(m, 20_999, log);
    expect([log.tiers.get(15_000), log.tiers.get(16_000)]).toEqual(["good", "poor"]);
    expect(log.warnings).toEqual([]);
    look(m, 21_000, log);
    expect(log.warnings).toEqual([[21_000, "Poor connection: 300 ms"]]);
  });

  test("M8b: a shorter good streak does not", () => {
    const m = warnedThenGood();
    const log = play(m, 300, every(9000, 30_000));
    expect([log.tiers.get(10_000), log.tiers.get(11_000)]).toEqual(["good", "poor"]);
    expect(log.warnings).toEqual([]);
  });

  test("M8c: a poor reading (here a stall) breaks a good streak; the re-arm count starts again", () => {
    const m = warnedThenGood();
    const log = play(m, 20, every(9000, 10_000));
    expect(look(m, 13_000, log)).toMatchObject({ tier: "poor", text: "— ms" });
    play(m, 20, [13_500, 14_000], log);
    play(m, 300, every(15_000, 40_000), log);
    expect([log.tiers.get(13_500), log.tiers.get(16_000), log.tiers.get(17_000)]).toEqual(["good", "good", "poor"]);
    expect(log.warnings).toEqual([]);
  });

  test("M10: a fair reading breaks a poor streak; the count starts again", () => {
    const m = new ConnectionMeter();
    const log = play(m, 200, every(0, 2000));
    play(m, 100, every(3000, 5000), log);
    play(m, 200, every(6000, 12_000), log);
    look(m, 12_999, log);
    expect([log.tiers.get(4000), log.tiers.get(5000), log.tiers.get(7000), log.tiers.get(8000)]).toEqual(["poor", "fair", "fair", "poor"]);
    expect(log.warnings).toEqual([]);
    look(m, 13_000, log);
    expect(log.warnings).toEqual([[13_000, "Poor connection: 200 ms"]]);
  });

  test("M11: reset re-arms the warning and clears the streaks", () => {
    const m = new ConnectionMeter();
    expect(play(m, 200, every(0, 5000)).warnings).toHaveLength(1);
    m.reset(5500);
    const log = play(m, 200, every(6000, 10_000));
    look(m, 10_999, log);
    expect(log.warnings).toEqual([]);
    look(m, 11_000, log);
    expect(log.warnings).toEqual([[11_000, "Poor connection: 200 ms"]]);
  });
});
