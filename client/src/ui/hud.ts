// Debug HUD and click-to-play overlay.

export class Hud {
  private hud = document.getElementById("hud")!;
  private overlay = document.getElementById("overlay")!;

  onOverlayClick(handler: () => void): void {
    this.overlay.addEventListener("click", handler);
  }

  setLocked(locked: boolean): void {
    this.overlay.classList.toggle("hidden", locked);
  }

  setStats(stats: Record<string, string | number>): void {
    this.hud.textContent = Object.entries(stats)
      .map(([k, v]) => `${k}: ${v}`)
      .join("\n");
  }
}
