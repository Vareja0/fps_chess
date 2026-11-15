// Debug HUD, match status line, toast, promotion panel and click-to-play
// overlay. Text is always set with textContent (names are user-supplied).
import type { PieceKind } from "../net/protocol";

const TOAST_MS = 2000;
const PIECE_NAME: Record<PieceKind, string> = {
  pawn: "Pawn", knight: "Knight", bishop: "Bishop", rook: "Rook", queen: "Queen", king: "King",
};

export class Hud {
  private hud = document.getElementById("hud")!;
  private overlay = document.getElementById("overlay")!;
  private status = document.getElementById("status")!;
  private toast = document.getElementById("toast")!;
  private toastTimer: number | undefined;
  private promotion = document.getElementById("promotion")!;
  private promotionOptions = document.getElementById("promotion-options")!;
  private crosshair = document.getElementById("crosshair")!;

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

  /** Short message for 2 s (plan D9). */
  showToast(text: string): void {
    clearTimeout(this.toastTimer);
    this.toast.textContent = text;
    this.toastTimer = window.setTimeout(() => (this.toast.textContent = ""), TOAST_MS);
  }

  clearToast(): void {
    clearTimeout(this.toastTimer);
    this.toast.textContent = "";
  }

  /** Promotion panel (plan D5): a click outside it cancels. */
  showPromotion(options: PieceKind[], onPick: (kind: PieceKind) => void, onCancel: () => void): void {
    this.promotionOptions.replaceChildren(
      ...options.map((kind) => {
        const b = document.createElement("button");
        b.textContent = PIECE_NAME[kind];
        b.addEventListener("click", (e) => {
          e.stopPropagation();
          this.hidePromotion();
          onPick(kind);
        });
        return b;
      }),
    );
    this.promotion.onclick = (e) => {
      if (e.target === this.promotion) {
        this.hidePromotion();
        onCancel();
      }
    };
    this.promotion.classList.remove("hidden");
  }

  hidePromotion(): void {
    this.promotion.classList.add("hidden");
    this.promotion.onclick = null;
  }

  /** The crosshair belongs to the first-person view only (plan D18). */
  setCrosshair(visible: boolean): void {
    this.crosshair.classList.toggle("hidden", !visible);
  }

  setStats(stats: Record<string, string | number>): void {
    this.hud.textContent = Object.entries(stats)
      .map(([k, v]) => `${k}: ${v}`)
      .join("\n");
  }
}
