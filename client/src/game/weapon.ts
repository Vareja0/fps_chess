// Local model of the own weapon, so muzzle flash and tracers show at once.
// Same rules as the server (plan: docs/plans/weapons.md, D3, D4, D14); the
// server decides every hit, and `sync` corrects ammo and reloading. Pure.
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
