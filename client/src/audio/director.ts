// Which sound cues to play (plan game-audio D6-D13): match effects and a
// per-frame observation in, cue requests out. Pure and stateful: it keeps
// the memory that turns per-frame values into edges (a check appearing, the
// countdown dropping a second, a landing) and the step trackers.
import type { Color, Vec3, WeaponKind } from "../net/protocol";
import type { Effect } from "../game/clientMatch";
import { diffMoves } from "../game/boardDiff";
import type { Trait } from "../game/movement";
import type { Cue } from "./cues";
import { StepTracker } from "./steps";

/** A cue to play: centred, or `at` a world point (the opponent's). */
export interface SoundRequest {
  cue: Cue;
  at?: Vec3;
}

/** What the frame shows, for the per-frame cues (plan game-audio R2). */
export interface FrameObservation {
  /** Frame time, ms (the step trackers' clock). */
  nowMs: number;
  /** The side in check, from the player cards; undefined while there are no cards (a duel, outside a match). */
  checked: Color | null | undefined;
  /** My own card's low-time flag; undefined while there are no cards. */
  lowTime: boolean | undefined;
  /** My duel's countdown left, ms (≤ 0: over); null without one (no duel, paused, waiting). */
  countdownMs: number | null;
  /** My reload's progress, null when not reloading or not in a duel. */
  reloadProgress: number | null;
  /** My piece's trait in this duel. */
  trait: Trait | null;
  /** My body in a duel: drawn feet, ground, vertical speed, the trait's cooldown (ticks). */
  own: { feet: Vec3; onGround: boolean; vy: number; cooldown: number } | null;
  /** The opponent's interpolated body in a duel. */
  enemy: { feet: Vec3; onGround: boolean } | null;
}

/** Not yet observed since construction or a reset: the next observation only seeds (D13). */
const UNSEEN = Symbol("unseen");
type Memory<T> = T | typeof UNSEEN;

export class SoundDirector {
  // Match memory (resetMatch).
  private checked: Memory<Color | null> = UNSEEN;
  private lowTime: Memory<boolean> = UNSEEN;
  // Duel memory (resetDuel).
  private countdown: Memory<number> = UNSEEN;
  private reload: Memory<number | null> = UNSEEN;
  private onGround: Memory<boolean> = UNSEEN;
  private cooldown: Memory<number> = UNSEEN;
  private ownSteps = new StepTracker();
  private enemySteps = new StepTracker();

  /** The cues these match effects make, in order; entering or leaving a duel or a match resets the memory. */
  effects(effects: readonly Effect[]): SoundRequest[] {
    const out: SoundRequest[] = [];
    for (const e of effects) {
      if (e.type === "enterDuel" || e.type === "leaveDuel") this.resetDuel();
      if (e.type === "matchStarted" || e.type === "gameOver") this.resetMatch();
      const cue = this.effectCue(e);
      if (cue) out.push(cue);
    }
    return out;
  }

  /** The cues this frame's edges make (D8-D11). */
  frame(o: FrameObservation): SoundRequest[] {
    const out: SoundRequest[] = [];
    const cue = (c: Cue, at?: Vec3) => out.push(at ? { cue: c, at } : { cue: c });

    if (o.checked !== undefined) {
      if (this.checked !== UNSEEN && o.checked !== null && o.checked !== this.checked) cue("check");
      this.checked = o.checked;
    }
    if (o.lowTime !== undefined) {
      if (this.lowTime === false && o.lowTime) cue("lowTime");
      this.lowTime = o.lowTime;
    }
    if (o.countdownMs !== null) {
      const prev = this.countdown;
      if (prev !== UNSEEN && prev > 0) {
        if (o.countdownMs <= 0) cue("fight");
        else if (Math.ceil(o.countdownMs / 1000) < Math.ceil(prev / 1000)) cue("countdownTick");
      }
      this.countdown = o.countdownMs;
    }
    if (this.reload === null && o.reloadProgress !== null) cue("reload");
    this.reload = o.reloadProgress;

    if (o.own) {
      if (this.onGround === true && !o.own.onGround && o.own.vy > 0) cue("jump");
      this.onGround = o.own.onGround;
      if (this.cooldown === 0 && o.own.cooldown > 0 && o.trait) cue(`trait:${o.trait}`);
      this.cooldown = o.own.cooldown;
      const step = this.ownSteps.sample(o.own.feet, o.own.onGround, o.nowMs);
      if (step) cue(step);
    }
    if (o.enemy) {
      const step = this.enemySteps.sample(o.enemy.feet, o.enemy.onGround, o.nowMs);
      if (step) cue(step, [o.enemy.feet[0], o.enemy.feet[1], o.enemy.feet[2]]);
    }
    return out;
  }

  /** Forget the duel: countdown, reload, ground, trait, both bodies (on entering or leaving one). */
  resetDuel(): void {
    this.countdown = this.reload = this.onGround = this.cooldown = UNSEEN;
    this.ownSteps.reset();
    this.enemySteps.reset();
  }

  /** Forget the match too: check and low time (on a match's start and end). */
  resetMatch(): void {
    this.checked = this.lowTime = UNSEEN;
    this.resetDuel();
  }

  /** `n` own shots fired this frame with `weapon` (D6): one centred gunshot each. */
  ownShots(n: number, weapon: WeaponKind): SoundRequest[] {
    return Array.from({ length: n }, (): SoundRequest => ({ cue: `gunshot:${weapon}` }));
  }

  private effectCue(e: Effect): SoundRequest | null {
    switch (e.type) {
      case "enemyFlash":
        return { cue: `gunshot:${e.weapon}`, at: e.origin };
      case "hitMarker":
        return { cue: "hitMarker" };
      case "damage":
        return { cue: "hurt" };
      case "duelEnded":
        return { cue: e.won ? "duelWon" : "duelLost" };
      case "gameOver":
        return { cue: e.result === "won" ? "matchWon" : e.result === "lost" ? "matchLost" : "matchDrawn" };
      case "matchStarted":
        return e.rejoined ? null : { cue: "matchFound" };
      case "enterDuel":
        return { cue: "capture" };
      case "board":
        return diffMoves(e.previous, e.board).length > 0 ? { cue: "move" } : null;
      default:
        return null;
    }
  }
}
