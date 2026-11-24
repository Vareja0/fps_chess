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

/** Pongs `rtt` at each of `times`, reading right after each; returns the warnings seen with their times. */
function play(m: ConnectionMeter, rtt: number, times: number[], seen: [number, string][] = []): [number, string][] {
  for (const t of times) {
    m.pong(rtt, t);
    const w = m.read(t).warning;
    if (w) seen.push([t, w]);
  }
  return seen;
}
const every = (from: number, to: number) => Array.from({ length: (to - from) / 1000 + 1 }, (_, i) => from + i * 1000);

describe("the poor-connection warning (M7, M9)", () => {
  test("M7: after 5 s poor, once", () => {
    const m = new ConnectionMeter();
    const seen = play(m, 200, every(0, 4000));
    expect(m.read(4999).warning).toBeNull();
    expect(m.read(5000).warning).toBe("Poor connection: 200 ms");
    expect(m.read(5001).warning).toBeNull();
    expect(play(m, 200, every(6000, 20_000), seen)).toEqual([]);
  });

  test("M9: a stall warns with no response, also when a poor streak turns into one", () => {
    const silent = new ConnectionMeter();
    expect(silent.read(3000).tier).toBe("poor");
    expect(silent.read(7999).warning).toBeNull();
    expect(silent.read(8000).warning).toBe("Poor connection: no response");

    const m = new ConnectionMeter();
    expect(play(m, 200, every(0, 2000))).toEqual([]);
    expect(m.read(5000).warning).toBe("Poor connection: no response");
  });
});

describe("streak breaks and re-arm (M8, M10, M11)", () => {
  /** M8's base: warned at 5000, then pongs of 20 make the median good from 8000. */
  function warnedThenGood(): ConnectionMeter {
    const m = new ConnectionMeter();
    expect(play(m, 200, every(0, 5000))).toEqual([[5000, "Poor connection: 200 ms"]]);
    play(m, 20, every(6000, 8000));
    expect(m.read(8000).tier).toBe("good");
    return m;
  }

  test("M8a: 5 s of good or fair re-arms the warning", () => {
    const m = warnedThenGood();
    play(m, 20, every(9000, 13_000));
    const seen = play(m, 300, every(14_000, 20_000));
    expect(m.read(16_000).tier).toBe("poor");
    expect(m.read(20_999).warning).toBeNull();
    expect(seen).toEqual([]);
    expect(m.read(21_000).warning).toBe("Poor connection: 300 ms");
  });

  test("M8b: a shorter good streak does not", () => {
    const m = warnedThenGood();
    expect(play(m, 300, every(9000, 30_000))).toEqual([]);
    expect(m.read(30_000).warning).toBeNull();
  });

  test("M8c: a poor reading (here a stall) breaks a good streak; the re-arm count starts again", () => {
    const m = warnedThenGood();
    play(m, 20, every(9000, 10_000));
    expect(m.read(13_000)).toMatchObject({ tier: "poor", text: "— ms" });
    play(m, 20, [13_500, 14_000]);
    expect(m.read(13_500).tier).toBe("good");
    const seen = play(m, 300, every(15_000, 40_000));
    expect(m.read(17_000).tier).toBe("poor");
    expect(seen).toEqual([]);
  });

  test("M10: a fair reading breaks a poor streak; the count starts again", () => {
    const m = new ConnectionMeter();
    const seen = play(m, 200, every(0, 2000));
    play(m, 100, every(3000, 5000), seen);
    expect(m.read(5000).tier).toBe("fair");
    play(m, 200, every(6000, 12_000), seen);
    expect(m.read(8000).tier).toBe("poor");
    expect(m.read(12_999).warning).toBeNull();
    expect(seen).toEqual([]);
    expect(m.read(13_000).warning).toBe("Poor connection: 200 ms");
  });

  test("M11: reset re-arms the warning and clears the streaks", () => {
    const m = new ConnectionMeter();
    play(m, 200, every(0, 5000));
    m.reset(5500);
    const seen = play(m, 200, every(6000, 10_000));
    expect(seen).toEqual([]);
    expect(m.read(10_999).warning).toBeNull();
    expect(m.read(11_000).warning).toBe("Poor connection: 200 ms");
  });
});
