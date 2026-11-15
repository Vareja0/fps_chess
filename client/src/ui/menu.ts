// The menu screens around a match (plan interface D3): main menu, how to
// play, matchmaking, splash and rejoining. DOM only — `main.ts` owns the
// flow between them. Text is always set with textContent (names are
// user-supplied).
import { validateName } from "../game/name";
import { elapsedText } from "./text";

const byId = (id: string) => document.getElementById(id)!;

export interface MenuHandlers {
  /** Play pressed with a valid name. */
  onPlay(name: string): void;
  /** Cancel pressed on the matchmaking screen. */
  onCancelQueue(): void;
}

export class Menu {
  private screens = ["menu", "howto", "matchmaking", "splash", "rejoining"].map(byId);
  private status = byId("status");
  private menu = byId("menu");
  private nameInput = byId("menu-name") as HTMLInputElement;
  private error = byId("menu-error");
  private note = byId("menu-note");
  private play = byId("menu-play") as HTMLButtonElement;
  private matchmaking = byId("matchmaking");
  private mmTime = byId("mm-time");
  private splash = byId("splash");
  private splashText = byId("splash-text");
  /** When the matchmaking screen was shown, for the elapsed timer. */
  private queuedAt: number | null = null;

  constructor(h: MenuHandlers) {
    this.nameInput.addEventListener("input", () => this.refreshPlay());
    this.play.addEventListener("click", () => {
      const result = validateName(this.nameInput.value);
      if (result.ok) h.onPlay(result.name);
    });
    this.nameInput.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !this.play.disabled) this.play.click();
    });
    byId("menu-howto").addEventListener("click", () => this.showOnly(this.byScreen("howto")));
    byId("howto-back").addEventListener("click", () => this.showOnly(this.menu));
    byId("mm-cancel").addEventListener("click", h.onCancelQueue);
  }

  private byScreen(id: string): HTMLElement {
    return this.screens.find((s) => s.id === id)!;
  }

  private refreshPlay(): void {
    const result = validateName(this.nameInput.value);
    this.play.disabled = !result.ok;
    this.error.textContent = result.ok ? "" : result.error;
  }

  /** Show one screen, or none (back to the game). The status line hides under a screen. */
  private showOnly(screen: HTMLElement | null): void {
    for (const s of this.screens) s.classList.toggle("hidden", s !== screen);
    this.status.style.visibility = screen === null ? "" : "hidden";
  }

  /** The main menu; `prefill` sets the name field, `note` sits under the buttons. */
  showMenu(prefill: string | null = null, note = ""): void {
    if (prefill !== null) this.nameInput.value = prefill;
    this.note.textContent = note;
    this.refreshPlay();
    this.showOnly(this.menu);
  }

  showMatchmaking(): void {
    this.queuedAt = performance.now();
    this.mmTime.textContent = "0:00";
    this.showOnly(this.matchmaking);
  }

  /** The match-found splash (D4): `main.ts` times how long it stays. */
  showSplash(text: string): void {
    this.splashText.textContent = text;
    this.showOnly(this.splash);
  }

  showRejoining(): void {
    this.showOnly(this.byScreen("rejoining"));
  }

  hideScreens(): void {
    this.queuedAt = null;
    this.showOnly(null);
  }

  /** Advance the matchmaking timer; called from the frame loop. */
  tick(now: number): void {
    if (this.queuedAt === null) return;
    this.mmTime.textContent = elapsedText(now - this.queuedAt);
  }
}
