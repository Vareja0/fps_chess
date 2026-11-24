// Plays sound cues through the Web Audio API (plan game-audio D3-D5, D13,
// D14). The only side-effecting audio module: the context is made on the
// first gesture (autoplay rules), every cue is built from its recipe as a
// few short-lived nodes into one master gain, and the opponent's cues go
// through an HRTF panner placed in the arena, heard from the camera.
import type { Vec3 } from "../net/protocol";
import { aimDir } from "../game/aim";
import { RECIPES, type Cue, type Layer } from "./cues";
import { masterGain } from "./volume";

/** The part of `AudioContext` the engine uses (a fake stands in for tests). */
export interface AudioContextLike {
  readonly currentTime: number;
  /** "running" once resumed; "suspended" before that and while the tab is hidden. */
  readonly state: string;
  readonly sampleRate: number;
  readonly destination: AudioNode;
  readonly listener: AudioListener;
  resume(): Promise<void>;
  createGain(): GainNode;
  createOscillator(): OscillatorNode;
  createBufferSource(): AudioBufferSourceNode;
  createBiquadFilter(): BiquadFilterNode;
  createPanner(): PannerNode;
  createBuffer(channels: number, length: number, sampleRate: number): AudioBuffer;
}

/** An opponent's cue farther than this from the listener is not played, m (D3). */
export const AUDIBLE_M = 30;
/** Envelopes end here instead of 0 (an exponential ramp cannot reach 0). */
const SILENT = 1e-4;

export class AudioEngine {
  private ctx: AudioContextLike | null = null;
  private master: GainNode | null = null;
  private noise: AudioBuffer | null = null;
  private gain = masterGain(80);
  private ear: Vec3 = [0, 0, 0];
  /** The context could not be made (no Web Audio): every call is a no-op. */
  private unavailable = false;

  constructor(private readonly makeContext: () => AudioContextLike) {}

  /** Make and resume the context; call from a user gesture (D5). Later calls only resume it. */
  unlock(): void {
    if (this.unavailable) return;
    if (!this.ctx) {
      let ctx: AudioContextLike;
      try {
        ctx = this.makeContext();
      } catch {
        this.unavailable = true; // no Web Audio here: stay silent
        return;
      }
      const master = ctx.createGain();
      master.gain.value = this.gain;
      master.connect(ctx.destination);
      // One second of white noise, shared by every noise layer.
      const noise = ctx.createBuffer(1, ctx.sampleRate, ctx.sampleRate);
      const data = noise.getChannelData(0);
      for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;
      [this.ctx, this.master, this.noise] = [ctx, master, noise];
    }
    void this.ctx.resume().catch(() => {});
  }

  /** The Settings volume, 0..100 (D4); applies at once. */
  setVolume(volume: number): void {
    this.gain = masterGain(volume);
    if (this.master) this.master.gain.value = this.gain;
  }

  /** Hear from the first-person eye looking along yaw/pitch (roll ignored). */
  setListener(eye: Vec3, yaw: number, pitch: number): void {
    this.ear = [eye[0], eye[1], eye[2]];
    const l = this.ctx?.listener;
    if (!l) return;
    const f = aimDir(yaw, pitch);
    const u = aimDir(yaw, pitch + Math.PI / 2);
    if (!l.positionX) {
      // Browsers without the listener's AudioParams (older Firefox, Safari).
      l.setPosition(eye[0], eye[1], eye[2]);
      l.setOrientation(f[0], f[1], f[2], u[0], u[1], u[2]);
      return;
    }
    l.positionX.value = eye[0];
    l.positionY.value = eye[1];
    l.positionZ.value = eye[2];
    l.forwardX.value = f[0];
    l.forwardY.value = f[1];
    l.forwardZ.value = f[2];
    l.upX.value = u[0];
    l.upY.value = u[1];
    l.upZ.value = u[2];
  }

  /** Play `cue` now: centred, or from `at` in the arena (an opponent's cue). */
  play(cue: Cue, at?: Vec3): void {
    const { ctx, master } = this;
    // Suspended (still starting, or a hidden tab): drop the cue rather than queue it for a burst on resume.
    if (!ctx || !master || this.gain <= 0 || ctx.state !== "running") return;
    if (at && Math.hypot(at[0] - this.ear[0], at[1] - this.ear[1], at[2] - this.ear[2]) > AUDIBLE_M) return;
    let out: AudioNode = master;
    if (at) {
      const p = ctx.createPanner();
      p.panningModel = "HRTF";
      p.distanceModel = "inverse";
      p.refDistance = 2;
      p.rolloffFactor = 1;
      if (p.positionX) {
        p.positionX.value = at[0];
        p.positionY.value = at[1];
        p.positionZ.value = at[2];
      } else p.setPosition(at[0], at[1], at[2]); // browsers without the panner's AudioParams
      p.connect(master);
      out = p;
    }
    for (const layer of RECIPES[cue]) this.layer(ctx, layer, out);
  }

  /** Play each request (a director's output). */
  playAll(requests: readonly { cue: Cue; at?: Vec3 }[]): void {
    for (const r of requests) this.play(r.cue, r.at);
  }

  private layer(ctx: AudioContextLike, l: Layer, out: AudioNode): void {
    const t0 = ctx.currentTime + (l.delayMs ?? 0) / 1000;
    const peak = t0 + l.attackMs / 1000;
    const end = t0 + (l.attackMs + l.decayMs) / 1000;
    const env = ctx.createGain();
    env.gain.setValueAtTime(SILENT, t0);
    env.gain.linearRampToValueAtTime(l.gain, peak);
    env.gain.exponentialRampToValueAtTime(SILENT, end);
    env.connect(out);
    let source: AudioScheduledSourceNode;
    if (l.source.type === "osc") {
      const o = ctx.createOscillator();
      o.type = l.source.wave;
      o.frequency.setValueAtTime(l.source.from, t0);
      o.frequency.exponentialRampToValueAtTime(l.source.to, end);
      o.connect(env);
      source = o;
    } else {
      const n = ctx.createBufferSource();
      n.buffer = this.noise;
      const f = ctx.createBiquadFilter();
      f.type = l.source.filter;
      f.frequency.setValueAtTime(l.source.from, t0);
      f.frequency.exponentialRampToValueAtTime(l.source.to, end);
      n.connect(f);
      f.connect(env);
      source = n;
    }
    source.start(t0);
    source.stop(end + 0.05);
  }
}
