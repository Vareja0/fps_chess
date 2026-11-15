// Debug HUD, match status line and click-to-play overlay.

export class Hud {
  private hud = document.getElementById("hud")!;
  private overlay = document.getElementById("overlay")!;
  private status = document.getElementById("status")!;

  onOverlayClick(handler: () => void): void {
    this.overlay.addEventListener("click", handler);
  }

  setLocked(locked: boolean): void {
    this.overlay.classList.toggle("hidden", locked);
  }

  /** Match status line. Plain text only: it can contain player names. */
  setStatus(text: string): void {
    this.status.textContent = text;
  }

  setStats(stats: Record<string, string | number>): void {
    this.hud.textContent = Object.entries(stats)
      .map(([k, v]) => `${k}: ${v}`)
      .join("\n");
  }
}
