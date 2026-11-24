import { expect, test } from "vitest";
import { renderQuality } from "./quality";

test("Q1: the pixel ratio is capped at 2, and antialiasing is off where pixels are already dense (plan render-performance D3)", () => {
  expect(renderQuality(1)).toEqual({ pixelRatio: 1, antialias: true });
  expect(renderQuality(1.5)).toEqual({ pixelRatio: 1.5, antialias: true });
  expect(renderQuality(2)).toEqual({ pixelRatio: 2, antialias: false });
  expect(renderQuality(3)).toEqual({ pixelRatio: 2, antialias: false });
});
