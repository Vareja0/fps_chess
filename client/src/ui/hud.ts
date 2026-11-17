// Debug HUD, match status line, player cards, toast, promotion panel and
// click-to-play overlay. Text is always set with textContent (names are user-supplied).
import type { PieceKind } from "../net/protocol";
import type { PlayerCardView } from "../game/clientMatch";
import { ammoText, bannerText, clockText, pieceGlyph, recordText, type DrawButtons, type DuelHudView } from "./text";

const TOAST_MS = 2000;
/** How long "Confirm resign?" waits for the second click (plan D10). */
const RESIGN_CONFIRM_MS = 3000;

const byId = (id: string) => document.getElementById(id)!;

/** How long the outcome panel stays (plan D5). */
const OUTCOME_MS = 3000;

export interface ButtonHandlers {
  resign(): void;
  offerDraw(): void;
  acceptDraw(): void;
  declineDraw(): void;
}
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
  private buttons = byId("buttons");
  private resign = byId("resign") as HTMLButtonElement;
  private offerDraw = byId("offer-draw");
  private drawPending = byId("draw-pending");
  private acceptDraw = byId("accept-draw");
  private declineDraw = byId("decline-draw");
  private resignTimer: number | undefined;
  private gameover = byId("gameover");
  private gameoverText = byId("gameover-text");
  private gameoverRecord = byId("gameover-record");
  private playAgain = byId("play-again");
  private mainMenu = byId("gameover-menu");

  constructor() {
    this.outcome.addEventListener("click", (e) => {
      e.stopPropagation();
      this.hideOutcome();
    });
  }

  /** Wire the match buttons once. Resign needs a confirming second click. */
  onButtons(h: ButtonHandlers): void {
    this.resign.addEventListener("click", () => {
      if (this.resignTimer !== undefined) {
        this.resetResign();
        h.resign();
        return;
      }
      this.resign.textContent = "Confirm resign?";
      this.resignTimer = window.setTimeout(() => this.resetResign(), RESIGN_CONFIRM_MS);
    });
    this.offerDraw.addEventListener("click", h.offerDraw);
    this.acceptDraw.addEventListener("click", h.acceptDraw);
    this.declineDraw.addEventListener("click", h.declineDraw);
  }

  private resetResign(): void {
    clearTimeout(this.resignTimer);
    this.resignTimer = undefined;
    this.resign.textContent = "Resign";
  }

  /** Show the match buttons for this draw state (plan D7, D11). */
  setButtons(draw: DrawButtons): void {
    const hidden = draw === "hidden";
    this.buttons.classList.toggle("hidden", hidden);
    if (hidden) this.resetResign();
    this.offerDraw.hidden = draw !== "offer";
    this.drawPending.hidden = draw !== "pending";
    this.acceptDraw.hidden = draw !== "answer";
    this.declineDraw.hidden = draw !== "answer";
  }

  /** The game over screen (plan interface D6): result, duel tally, Play again / Main menu. */
  showGameOver(
    text: string,
    record: { won: number; lost: number },
    onPlayAgain: () => void,
    onMenu: () => void,
  ): void {
    this.gameoverText.textContent = text;
    this.gameoverRecord.textContent = record.won + record.lost > 0 ? recordText(record) : "";
    this.playAgain.onclick = () => {
      this.gameover.classList.add("hidden");
      onPlayAgain();
    };
    this.mainMenu.onclick = () => {
      this.gameover.classList.add("hidden");
      onMenu();
    };
    this.gameover.classList.remove("hidden");
  }

  /** Back to a clean HUD (Play again, plan D13). */
  reset(): void {
    this.setButtons("hidden");
    this.hidePromotion();
    this.clearToast();
    this.gameover.classList.add("hidden");
  }

  onOverlayClick(handler: () => void): void {
    this.overlay.addEventListener("click", handler);
  }

  setLocked(locked: boolean): void {
    this.overlay.classList.toggle("hidden", locked);
  }

  private outcome = byId("outcome");
  private outcomeTimer: number | undefined;

  /** The outcome panel for 3 s (plan D5); a new one replaces it. */
  showOutcome(lines: { headline: string; board: string | null }): void {
    byId("outcome-headline").textContent = lines.headline;
    byId("outcome-board").textContent = lines.board ?? "";
    this.outcome.classList.remove("hidden");
    clearTimeout(this.outcomeTimer);
    this.outcomeTimer = window.setTimeout(() => this.hideOutcome(), OUTCOME_MS);
  }

  hideOutcome(): void {
    clearTimeout(this.outcomeTimer);
    this.outcome.classList.add("hidden");
  }

  private damage = byId("damage");

  /** Red edges at `strength` (0..1), fading out over 300 ms (plan D4). */
  flashDamage(strength: number): void {
    this.damage.style.transition = "none";
    this.damage.style.opacity = String(strength);
    void this.damage.offsetWidth; // apply before starting the fade
    this.damage.style.transition = "opacity 300ms linear";
    this.damage.style.opacity = "0";
  }

  /** The click overlay's text. */
  setOverlayText(text: string): void {
    this.overlay.textContent = text;
  }

  /** Match status line. Plain text only: it can contain player names. */
  setStatus(text: string): void {
    this.status.textContent = text;
  }

  private duel = byId("duel-hud");
  private duelBanner = byId("duel-banner");
  private duelTimer = byId("duel-timer");
  private enemyBar = byId("enemy-health");
  private myBar = byId("my-health");
  private weaponText = byId("duel-weapon");
  private cardsRoot = byId("cards");
  private cardWhite = byId("card-white");
  private cardBlack = byId("card-black");

  /** The two board-view player cards (plan hud, D1), or hide them with null. */
  setCards(cards: { white: PlayerCardView; black: PlayerCardView } | null): void {
    this.cardsRoot.classList.toggle("hidden", cards === null);
    if (!cards) return;
    this.setCard(this.cardWhite, cards.white);
    this.setCard(this.cardBlack, cards.black);
  }

  private setCard(el: HTMLElement, v: PlayerCardView): void {
    el.classList.toggle("to-move", v.toMove);
    el.classList.toggle("checked", v.checked);
    el.classList.toggle("low", v.lowTime);
    (el.querySelector(".name") as HTMLElement).textContent = v.name;
    (el.querySelector(".clock") as HTMLElement).textContent = clockText(v.clockMs);
    // Captured row: glyphs of the opponent's lost pieces, tinted by their side (CSS).
    (el.querySelector(".captured") as HTMLElement).replaceChildren(
      ...v.captured.map((kind) => {
        const s = document.createElement("span");
        s.textContent = pieceGlyph(kind);
        return s;
      }),
    );
  }

  /** The duel HUD (plan D2), or hide it with null. */
  setDuelHud(view: DuelHudView | null): void {
    this.duel.classList.toggle("hidden", view === null);
    if (!view) return;
    const banner = bannerText(view.banner.attacker, view.banner.defender);
    this.duelBanner.textContent = banner;
    this.duelBanner.title = banner;
    this.duelTimer.textContent = view.timer;
    this.duelTimer.classList.toggle("urgent", view.urgent);
    setBar(this.enemyBar, view.enemyHealth);
    setBar(this.myBar, view.myHealth);
    const w = view.weapon;
    this.weaponText.textContent = `${w.name} ${w.reloadProgress !== null ? "Reloading…" : ammoText(w.ammo, w.magazine)}`;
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

  private hitTimer: number | undefined;

  /** Brief hit marker on the crosshair (one of my shots hit). */
  showHit(): void {
    clearTimeout(this.hitTimer);
    this.crosshair.classList.add("hit");
    this.hitTimer = window.setTimeout(() => this.crosshair.classList.remove("hit"), 120);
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

/** A health bar element: `.fill` width and `.value` text from 0..100; a dash while unknown. */
function setBar(bar: HTMLElement, health: number | null): void {
  (bar.querySelector(".fill") as HTMLElement).style.width = `${health ?? 0}%`;
  (bar.querySelector(".value") as HTMLElement).textContent = health === null ? "–" : String(health);
}
