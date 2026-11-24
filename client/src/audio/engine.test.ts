import { describe, expect, test } from "vitest";
import { RECIPES } from "./cues";
import { AudioEngine, type AudioContextLike } from "./engine";

/** A recording stand-in for the Web Audio context: every node it makes and what each connects to. */
class FakeParam {
  value = 0;
  setValueAtTime(v: number) {
    this.value = v;
    return this;
  }
  linearRampToValueAtTime(v: number) {
    this.value = v;
    return this;
  }
  exponentialRampToValueAtTime(v: number) {
    this.value = v;
    return this;
  }
}
class FakeNode {
  out: FakeNode[] = [];
  constructor(
    public kind: string,
    public ctx: FakeContext,
  ) {
    ctx.nodes.push(this);
  }
  connect(n: FakeNode) {
    this.out.push(n);
    return n;
  }
  gain = new FakeParam();
  frequency = new FakeParam();
  Q = new FakeParam();
  type = "";
  buffer: unknown = null;
  panningModel = "";
  distanceModel = "";
  refDistance = 0;
  rolloffFactor = 0;
  positionX = new FakeParam();
  positionY = new FakeParam();
  positionZ = new FakeParam();
  started: number | null = null;
  stopped: number | null = null;
  start(t: number) {
    this.started = t;
  }
  stop(t: number) {
    this.stopped = t;
  }
}
class FakeContext {
  nodes: FakeNode[] = [];
  currentTime = 0;
  sampleRate = 8000;
  state = "suspended";
  destination: FakeNode;
  listener = {
    positionX: new FakeParam(),
    positionY: new FakeParam(),
    positionZ: new FakeParam(),
    forwardX: new FakeParam(),
    forwardY: new FakeParam(),
    forwardZ: new FakeParam(),
    upX: new FakeParam(),
    upY: new FakeParam(),
    upZ: new FakeParam(),
  };
  constructor() {
    this.destination = new FakeNode("destination", this);
  }
  resume() {
    this.state = "running";
    return Promise.resolve();
  }
  createGain() {
    return new FakeNode("gain", this);
  }
  createOscillator() {
    return new FakeNode("osc", this);
  }
  createBufferSource() {
    return new FakeNode("noise", this);
  }
  createBiquadFilter() {
    return new FakeNode("filter", this);
  }
  createPanner() {
    return new FakeNode("panner", this);
  }
  createBuffer(_channels: number, length: number) {
    return { getChannelData: () => new Float32Array(length) };
  }
}

function engine(): { e: AudioEngine; ctx: () => FakeContext | null } {
  let made: FakeContext | null = null;
  const e = new AudioEngine(() => (made = new FakeContext()) as unknown as AudioContextLike);
  return { e, ctx: () => made };
}
const sources = (c: FakeContext) => c.nodes.filter((n) => n.kind === "osc" || n.kind === "noise");
/** Does `n` reach `target` through its connections? */
const reaches = (n: FakeNode, target: FakeNode): boolean => n === target || n.out.some((o) => reaches(o, target));

/** A context like older browsers': listener and panner positions only through setPosition/setOrientation. */
class LegacyContext extends FakeContext {
  calls: string[] = [];
  constructor() {
    super();
    const calls = this.calls;
    this.listener = {
      setPosition: (...a: number[]) => calls.push(`listener.setPosition ${a.join(",")}`),
      setOrientation: (...a: number[]) => calls.push(`listener.setOrientation ${a.map((v) => Math.round(v * 1e6) / 1e6 + 0).join(",")}`),
    } as unknown as FakeContext["listener"];
  }
  createPanner() {
    const p = super.createPanner();
    (p as unknown as Record<string, unknown>).positionX = undefined;
    (p as unknown as Record<string, unknown>).setPosition = (...a: number[]) => this.calls.push(`panner.setPosition ${a.join(",")}`);
    return p;
  }
}

describe("AudioEngine (plan game-audio D3-D5, D14)", () => {
  test("E1: nothing plays before the first gesture unlocks the context", () => {
    const { e, ctx } = engine();
    e.play("click");
    expect(ctx()).toBeNull();
    e.unlock();
    const before = ctx()!.nodes.length;
    e.play("click");
    expect(ctx()!.nodes.length).toBeGreaterThan(before);
  });

  test("E2: volume 0 builds nothing", () => {
    const { e, ctx } = engine();
    e.unlock();
    e.setVolume(0);
    const before = ctx()!.nodes.length;
    e.play("gunshot:pistol");
    expect(ctx()!.nodes.length).toBe(before);
  });

  test("E3: an opponent's cue beyond 30 m is not played; within, it goes through a panner", () => {
    const { e, ctx } = engine();
    e.unlock();
    e.setListener([0, 1.6, 0], 0, 0);
    const before = ctx()!.nodes.length;
    e.play("gunshot:pistol", [0, 1.6, -31]);
    expect(ctx()!.nodes.length).toBe(before);
    e.play("gunshot:pistol", [0, 1.6, -10]);
    const panner = ctx()!.nodes.find((n) => n.kind === "panner")!;
    expect(panner).toBeDefined();
    expect([panner.panningModel, panner.distanceModel, panner.refDistance, panner.rolloffFactor]).toEqual(["HRTF", "inverse", 2, 1]);
    expect([panner.positionX.value, panner.positionZ.value]).toEqual([0, -10]);
  });

  test("E4: a cue builds one source per recipe layer, each reaching the master gain", () => {
    const { e, ctx } = engine();
    e.unlock();
    e.setVolume(50);
    const c = ctx()!;
    const master = c.nodes.find((n) => n.kind === "gain" && n.out.includes(c.destination))!;
    expect(master.gain.value).toBeCloseTo(0.25);
    e.play("gunshot:shotgun");
    const made = sources(c);
    expect(made).toHaveLength(RECIPES["gunshot:shotgun"].length);
    for (const s of made) expect(reaches(s, master)).toBe(true);
  });

  test("E5: the listener stands at the eye, looking along the aim (yaw 0 looks down -z, yaw π/2 down -x)", () => {
    const { e, ctx } = engine();
    e.unlock();
    const l = ctx()!.listener;
    e.setListener([1, 1.6, 2], 0, 0);
    expect([l.positionX.value, l.positionY.value, l.positionZ.value]).toEqual([1, 1.6, 2]);
    expect([l.forwardX.value, l.forwardY.value, l.forwardZ.value].map((v) => Math.round(v * 1e6) / 1e6 + 0)).toEqual([0, 0, -1]);
    expect([l.upX.value, l.upY.value, l.upZ.value].map((v) => Math.round(v * 1e6) / 1e6 + 0)).toEqual([0, 1, 0]);
    e.setListener([0, 0, 0], Math.PI / 2, 0);
    expect([l.forwardX.value, l.forwardZ.value].map((v) => Math.round(v * 1e6) / 1e6 + 0)).toEqual([-1, 0]);
  });

  test("E6: browsers without the position params get setPosition/setOrientation instead of a crash", () => {
    let made: LegacyContext | null = null;
    const e = new AudioEngine(() => (made = new LegacyContext()) as unknown as AudioContextLike);
    e.unlock();
    e.setListener([1, 2, 3], 0, 0);
    e.play("gunshot:pistol", [0, 2, -10]);
    expect(made!.calls).toEqual(["listener.setPosition 1,2,3", "listener.setOrientation 0,0,-1,0,1,0", "panner.setPosition 0,2,-10"]);
  });

  test("E7: every source starts and stops after its envelope; the volume applies before and after unlock", () => {
    const { e, ctx } = engine();
    e.setVolume(50); // before unlock
    e.unlock();
    const c = ctx()!;
    const master = c.nodes.find((n) => n.kind === "gain" && n.out.includes(c.destination))!;
    expect(master.gain.value).toBeCloseTo(0.25);
    e.setVolume(100);
    expect(master.gain.value).toBeCloseTo(1);
    e.play("reload");
    const made = sources(c);
    expect(made.length).toBe(RECIPES.reload.length);
    for (const [i, s] of made.entries()) {
      const l = RECIPES.reload[i];
      expect(s.started).toBeCloseTo((l.delayMs ?? 0) / 1000);
      expect(s.stopped).toBeGreaterThan(((l.delayMs ?? 0) + l.attackMs + l.decayMs) / 1000);
    }
  });

  test("E8: a suspended context (a hidden tab) plays nothing, so nothing bursts out on resume", () => {
    const { e, ctx } = engine();
    e.unlock();
    const c = ctx()!;
    c.state = "suspended";
    const before = c.nodes.length;
    e.play("click");
    expect(c.nodes.length).toBe(before);
  });

  test("E9: a browser that cannot make an audio context stays silent instead of throwing", () => {
    const e = new AudioEngine(() => {
      throw new Error("no Web Audio");
    });
    expect(() => {
      e.unlock();
      e.setListener([0, 0, 0], 0, 0);
      e.play("click");
    }).not.toThrow();
  });
});
