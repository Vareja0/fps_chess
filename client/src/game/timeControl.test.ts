import { describe, expect, test } from "vitest";
import { chipText, DEFAULT_TIME_CONTROL, storedTimeControl, TIME_CONTROLS, timeControlLabel } from "./timeControl";

describe("time controls (plan time-controls)", () => {
  test("the seven presets in menu order, with their categories (mirror of shared::time_control, D15)", () => {
    expect(TIME_CONTROLS.map((t) => t.id)).toEqual(["1+0", "2+1", "3+0", "3+2", "5+0", "10+0", "15+10"]);
    expect(TIME_CONTROLS.map((t) => t.category)).toEqual(["Bullet", "Bullet", "Blitz", "Blitz", "Blitz", "Rapid", "Rapid"]);
    expect(TIME_CONTROLS.find((t) => t.id === "15+10")).toMatchObject({ minutes: 15, increment: 10 });
    expect(DEFAULT_TIME_CONTROL).toBe("10+0");
  });

  test("a chip shows minutes + increment", () => {
    expect(chipText(TIME_CONTROLS[3])).toBe("3 + 2");
  });

  test("a stored choice is kept only if it is a preset id (D11)", () => {
    expect(storedTimeControl("3+2")).toBe("3+2");
    for (const junk of [null, "", "4+0", "3 + 2"]) expect(storedTimeControl(junk)).toBe("10+0");
  });

  test("labels name the category; an unknown id is shown as is (D4, D14)", () => {
    expect(timeControlLabel("3+2")).toBe("Blitz 3 + 2");
    expect(timeControlLabel("1+0")).toBe("Bullet 1 + 0");
    expect(timeControlLabel("15+10")).toBe("Rapid 15 + 10");
    expect(timeControlLabel("9+9")).toBe("9+9");
  });
});
