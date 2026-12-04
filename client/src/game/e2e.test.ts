import { describe, expect, it } from "vitest";
import { e2eEnabled } from "./e2e";

describe("e2eEnabled (plan e2e-smoke D1)", () => {
  it("is on only with an e2e query parameter (C1)", () => {
    for (const s of ["?e2e", "?e2e=1", "?join=abc&e2e"]) expect(e2eEnabled(s), s).toBe(true);
    for (const s of ["", "?join=e2e", "?e2ex"]) expect(e2eEnabled(s), s).toBe(false);
  });
});
