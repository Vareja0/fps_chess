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
