// Sound cues and their recipes (plan game-audio D1, D2; glossary: Sound cue).
// Every cue is synthesised: a recipe is one to three layers, each an
// oscillator sweeping between two frequencies or white noise through a
// sweeping filter, with its own gain, delay and attack/decay envelope.
// A recorded sample could later replace one recipe without touching the
// triggers (the director) or the engine's interface.
import type { WeaponKind } from "../net/protocol";
import type { Trait } from "../game/movement";

export type Cue =
  | `gunshot:${WeaponKind}`
  | "reload"
  | "hitMarker"
  | "hurt"
  | "step"
  | "land"
  | "jump"
  | `trait:${Trait}`
  | "countdownTick"
  | "fight"
  | "duelWon"
  | "duelLost"
  | "move"
  | "capture"
  | "check"
  | "lowTime"
  | "matchWon"
  | "matchLost"
  | "matchDrawn"
  | "matchFound"
  | "click";

export type Wave = "sine" | "square" | "triangle" | "sawtooth";
export type Filter = "lowpass" | "bandpass" | "highpass";

/** Where a layer's sound comes from: an oscillator or filtered noise, sweeping `from` → `to` Hz over the layer. */
export type Source = { type: "osc"; wave: Wave; from: number; to: number } | { type: "noise"; filter: Filter; from: number; to: number };

export interface Layer {
  source: Source;
  /** Peak gain, 0..1. */
  gain: number;
  /** Start after this long, ms (default 0). */
  delayMs?: number;
  attackMs: number;
  decayMs: number;
}

export type Recipe = Layer[];

/** How long a layer sounds, from the cue's start. */
export function layerLengthMs(l: Layer): number {
  return (l.delayMs ?? 0) + l.attackMs + l.decayMs;
}

const osc = (wave: Wave, from: number, to: number, gain: number, attackMs: number, decayMs: number, delayMs = 0): Layer => ({
  source: { type: "osc", wave, from, to },
  gain,
  delayMs,
  attackMs,
  decayMs,
});
const noise = (filter: Filter, from: number, to: number, gain: number, attackMs: number, decayMs: number, delayMs = 0): Layer => ({
  source: { type: "noise", filter, from, to },
  gain,
  delayMs,
  attackMs,
  decayMs,
});
/** A short tone: a note of a chime or jingle. */
const note = (hz: number, delayMs: number, decayMs: number, gain = 0.28, wave: Wave = "sine"): Layer => osc(wave, hz, hz, gain, 4, decayMs, delayMs);

export const RECIPES: Record<Cue, Recipe> = {
  // Gunshots: a noise crack over a falling body, one character per weapon (D2).
  "gunshot:pistol": [noise("bandpass", 1800, 600, 0.9, 1, 140), osc("square", 220, 80, 0.35, 1, 90)],
  "gunshot:shotgun": [noise("lowpass", 3000, 300, 1, 2, 320), osc("sine", 90, 40, 0.7, 2, 260)],
  "gunshot:smg": [noise("highpass", 2000, 1200, 0.7, 1, 70), osc("square", 330, 150, 0.25, 1, 50)],
  "gunshot:assault_rifle": [noise("bandpass", 1400, 500, 0.9, 1, 160), osc("sawtooth", 160, 60, 0.35, 1, 120)],
  "gunshot:heavy": [noise("lowpass", 2200, 400, 1, 1, 260), osc("sine", 70, 35, 0.8, 1, 220)],
  reload: [noise("bandpass", 3000, 3000, 0.4, 1, 40), noise("bandpass", 2000, 2000, 0.5, 1, 60, 180), osc("square", 600, 500, 0.15, 1, 40, 360)],
  hitMarker: [osc("triangle", 1800, 1800, 0.35, 1, 60)],
  hurt: [osc("sawtooth", 200, 90, 0.4, 3, 220), noise("lowpass", 800, 300, 0.3, 2, 180)],
  // Body.
  step: [noise("lowpass", 400, 200, 0.35, 2, 70)],
  land: [noise("lowpass", 300, 120, 0.6, 2, 160), osc("sine", 80, 50, 0.4, 2, 140)],
  jump: [noise("highpass", 1200, 1200, 0.15, 10, 90)],
  "trait:charge": [osc("sawtooth", 120, 300, 0.3, 20, 350)],
  "trait:double_jump": [osc("sine", 500, 1000, 0.3, 5, 180)],
  "trait:diagonal_dash": [noise("bandpass", 2500, 800, 0.4, 5, 220)],
  "trait:sprint": [noise("lowpass", 1500, 600, 0.3, 30, 300)],
  "trait:dash": [noise("bandpass", 3000, 900, 0.45, 5, 200)],
  "trait:blink": [osc("sine", 1200, 2400, 0.3, 5, 250), osc("triangle", 2400, 1200, 0.2, 5, 200, 60)],
  // Duel flow.
  countdownTick: [note(880, 0, 120, 0.4)],
  fight: [note(660, 0, 250, 0.25, "square"), note(990, 0, 300, 0.2, "square")],
  duelWon: [note(523, 0, 200), note(659, 120, 200), note(784, 240, 400)],
  duelLost: [note(392, 0, 250, 0.25, "triangle"), note(311, 150, 500, 0.25, "triangle")],
  // Chess.
  move: [noise("bandpass", 1500, 1500, 0.5, 1, 50), osc("triangle", 300, 200, 0.3, 1, 60)],
  capture: [osc("sine", 110, 55, 0.7, 2, 350), noise("lowpass", 900, 200, 0.5, 2, 250)],
  check: [note(740, 0, 150, 0.22, "square"), note(988, 160, 220, 0.22, "square")],
  lowTime: [note(1000, 0, 120, 0.3, "triangle"), note(1000, 200, 120, 0.3, "triangle"), note(1000, 400, 120, 0.3, "triangle")],
  matchWon: [note(523, 0, 300), note(659, 150, 300), note(1047, 450, 600)],
  matchLost: [note(440, 0, 300, 0.25, "triangle"), note(349, 250, 350, 0.25, "triangle"), note(262, 550, 700, 0.25, "triangle")],
  matchDrawn: [note(523, 0, 300), note(523, 300, 500)],
  // Menu.
  matchFound: [note(659, 0, 200), note(988, 140, 500)],
  click: [osc("triangle", 1200, 900, 0.2, 1, 30)],
};

/** Every cue name. */
export const CUES = Object.keys(RECIPES) as Cue[];
