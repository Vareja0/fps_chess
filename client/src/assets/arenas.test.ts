import { describe, expect, test, vi } from "vitest";
import { prefetchArenas } from "./arenas";

describe("prefetchArenas (plan render-performance D6)", () => {
  test("R1: one arena after another, each waited for", async () => {
    const log: string[] = [];
    const release: Record<string, () => void> = {};
    const load = (name: string) =>
      new Promise<void>((resolve) => {
        log.push(`start ${name}`);
        release[name] = () => (log.push(`end ${name}`), resolve());
      });
    const done = prefetchArenas(["a", "b", "c"], load);
    await Promise.resolve();
    expect(log).toEqual(["start a"]);
    release.a();
    await vi.waitFor(() => expect(log).toContain("start b"));
    expect(log).not.toContain("start c");
    release.b();
    await vi.waitFor(() => expect(log).toContain("start c"));
    release.c();
    await done;
    expect(log).toEqual(["start a", "end a", "start b", "end b", "start c", "end c"]);
  });

  test("R2: a failure warns and the rest still load", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const loaded: string[] = [];
    const load = async (name: string) => {
      if (name === "b") throw new Error("404");
      loaded.push(name);
    };
    await prefetchArenas(["a", "b", "c"], load);
    expect(loaded).toEqual(["a", "c"]);
    expect(warn).toHaveBeenCalledTimes(1);
    warn.mockRestore();
  });
});
