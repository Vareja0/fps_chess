// Local model of the own weapon, so muzzle flash and tracers show at once.
// Same rules as the server (plan: docs/plans/weapons.md, D3, D4, D14): one
// `step` per input frame, mirrored by hand in `Duelist::step_weapon`
// (server/src/game/duel/combat.rs, plan per-frame-fire D1); the server
// decides every hit, and `sync` corrects ammo and reloading. Pure.
import type { WeaponView } from "../net/protocol";

export class WeaponModel {
  ammo: number;
  private tick = 0;
  private readyAt = 1;
  /** Client tick the running reload completes at. */
  private reloadUntil: number | null = null;

  constructor(private view: WeaponView) {
    this.ammo = view.magazine;
  }

  get reloading(): boolean {
    return this.reloadUntil !== null;
  }

  /** Fraction of the running reload elapsed (0..1), or null when not reloading (plan hud, D5). */
  get reloadProgress(): number | null {
    if (this.reloadUntil === null) return null;
    const left = this.reloadUntil - this.tick;
    if (left <= 0) return 1;
    return Math.min(1, Math.max(0, 1 - left / this.view.reload_ticks));
  }

  /** One sampled input frame; true if it fires. */
  step(fire: boolean, reload: boolean): boolean {
    this.tick++;
    if (this.reloadUntil !== null && this.tick >= this.reloadUntil) {
      this.reloadUntil = null;
      this.ammo = this.view.magazine;
    }
    if (reload && this.reloadUntil === null && this.ammo < this.view.magazine) this.startReload();
    if (!fire || this.reloadUntil !== null || this.ammo === 0 || this.tick < this.readyAt) return false;
    this.readyAt = this.tick + this.view.interval_ticks;
    this.ammo--;
    if (this.ammo === 0) this.startReload();
    return true;
  }

  /** The server's own-player state from a snapshot. */
  sync(ammo: number, reloading: boolean): void {
    this.ammo = ammo;
    if (reloading && this.reloadUntil === null) this.startReload();
    if (!reloading) this.reloadUntil = null;
  }

  private startReload(): void {
    this.reloadUntil = this.tick + this.view.reload_ticks;
  }
}
