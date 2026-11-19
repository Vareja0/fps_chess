import { beforeEach, describe, expect, test } from "vitest";
import type { TraitHudView } from "./text";
import { TraitRow, type RowElement } from "./traitRow";

/** A fake element that records every write (plan trait-row-reset D5). */
class Fake implements RowElement {
  writes: string[] = [];
  classes = new Set<string>();
  props = new Map<string, string>();
  private text = "";
  constructor(private label: string, initial: string[] = []) {
    initial.forEach((c) => this.classes.add(c));
  }
  get textContent(): string {
    return this.text;
  }
  set textContent(v: string) {
    this.writes.push(`${this.label}.text=${v}`);
    this.text = v;
  }
  classList = {
    toggle: (token: string, force: boolean) => {
      this.writes.push(`${this.label}.${token}=${force}`);
      if (force) this.classes.add(token);
      else this.classes.delete(token);
      return force;
    },
  };
  style = {
    setProperty: (name: string, value: string) => {
      this.writes.push(`${this.label}.${name}=${value}`);
      this.props.set(name, value);
    },
  };
}

const view = (over: Partial<TraitHudView> = {}): TraitHudView => ({
  name: "Dash",
  ready: true,
  cooldown: null,
  active: false,
  ...over,
});

describe("TraitRow (plan trait-row-reset)", () => {
  let name: Fake, row: Fake, ring: Fake, trait: TraitRow;
  const writes = () => [...name.writes, ...row.writes, ...ring.writes];
  const clearLog = () => [name, row, ring].forEach((e) => (e.writes = []));
  beforeEach(() => {
    // The markup's initial state: empty name, no classes, ring hidden.
    name = new Fake("name");
    row = new Fake("row");
    ring = new Fake("ring", ["hidden"]);
    trait = new TraitRow({ name, row, ring });
  });

  test("R1: null after a ready view clears the row", () => {
    trait.set(view({ ready: true }));
    trait.set(view({ ready: false, active: true, cooldown: 0.5 }));
    trait.set(null);
    expect(name.textContent).toBe("");
    expect(row.classes.has("ready")).toBe(false);
    expect(row.classes.has("active")).toBe(false);
    expect(ring.classes.has("hidden")).toBe(true);
  });

  test("R2: the same view twice writes nothing the second time", () => {
    trait.set(view({ cooldown: 0.5, ready: false }));
    clearLog();
    trait.set(view({ cooldown: 0.5, ready: false }));
    expect(writes()).toEqual([]);
  });

  test("R3: null twice writes nothing the second time, and nothing on a fresh row", () => {
    trait.set(null);
    expect(writes()).toEqual([]);
    trait.set(view());
    trait.set(null);
    clearLog();
    trait.set(null);
    expect(writes()).toEqual([]);
  });

  test("R4: a cooldown shows the ring; a new cooldown value writes only --p", () => {
    trait.set(view({ ready: false, cooldown: 0.5 }));
    expect(ring.classes.has("hidden")).toBe(false);
    expect(ring.props.get("--p")).toBe("0.5");
    clearLog();
    trait.set(view({ ready: false, cooldown: 0.4 }));
    expect(writes()).toEqual(["ring.--p=0.4"]);
    // No cooldown, then the same value again: --p is kept, not rewritten (D5).
    trait.set(view({ ready: true, cooldown: null }));
    clearLog();
    trait.set(view({ ready: false, cooldown: 0.4 }));
    expect(writes()).toEqual(["row.ready=false", "ring.hidden=false"]);
  });

  test("a running trait is shown active, not ready, even when it could start", () => {
    trait.set(view({ ready: true, active: true }));
    expect(row.classes.has("ready")).toBe(false);
    expect(row.classes.has("active")).toBe(true);
  });

  test("R5: after null, the next duel's first view is applied in full", () => {
    trait.set(view({ name: "Blink", ready: false, active: true, cooldown: 0.3 }));
    trait.set(null);
    clearLog();
    trait.set(view({ name: "Blink", ready: false, active: true, cooldown: 0.3 }));
    expect(name.textContent).toBe("Blink");
    expect(row.classes.has("active")).toBe(true);
    expect(ring.classes.has("hidden")).toBe(false);
    expect(writes()).toContain("ring.--p=0.3");
  });
});
