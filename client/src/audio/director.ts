// Which sound cues to play (plan game-audio D6-D13): match effects and a
// per-frame observation in, cue requests out. Pure and stateful: it keeps
// the memory that turns per-frame values into edges (a check appearing, the
// countdown dropping a second, a landing) and the step trackers.
import type { Vec3, WeaponKind } from "../net/protocol";
import type { Effect } from "../game/clientMatch";
import { diffMoves } from "../game/boardDiff";
import type { Cue } from "./cues";

/** A cue to play: centred, or `at` a world point (the opponent's). */
export interface SoundRequest {
  cue: Cue;
  at?: Vec3;
}

export class SoundDirector {
  /** The cues these match effects make, in order. */
  effects(effects: readonly Effect[]): SoundRequest[] {
    const out: SoundRequest[] = [];
    for (const e of effects) {
      const cue = this.effectCue(e);
      if (cue) out.push(cue);
    }
    return out;
  }

  /** `n` own shots fired this frame with `weapon` (D6): one centred gunshot each. */
  ownShots(n: number, weapon: WeaponKind): SoundRequest[] {
    return Array.from({ length: n }, () => ({ cue: `gunshot:${weapon}` as Cue }));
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
