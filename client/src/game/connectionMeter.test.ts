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
