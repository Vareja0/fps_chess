// Debug HUD, match status line, player cards, toast, promotion panel and
// click-to-play overlay. Text is always set with textContent (names are user-supplied).
import { tr } from "../i18n/i18n";
import type { PieceKind } from "../net/protocol";
import type { PlayerCardView } from "../game/clientMatch";
import { ammoText, bannerText, clockText, pieceGlyph, recordText, type DrawButtons, type DuelHudView, type TraitHudView } from "./text";
import { TraitRow } from "./traitRow";
import type { ConnectionReading } from "../game/connectionMeter";
import type { RematchControls } from "../game/clientFlow";
import { keyStorage } from "../game/keyStorage";
import { startCollapsed, type MoveCell, type MoveListView } from "../game/moveList";

const TOAST_MS = 2000;
/** How long "Confirm resign?" waits for the second click (plan D10). */
const RESIGN_CONFIRM_MS = 3000;

const byId = (id: string) => document.getElementById(id)!;

/** How long the outcome panel stays (plan D5). */
const OUTCOME_MS = 3000;

/** The game over screen's buttons (plan interface D6, rematch D16). */
export interface GameOverHandlers {
  playAgain(): void;
  menu(): void;
  offerRematch(): void;
  acceptRematch(): void;
  declineRematch(): void;
}

export interface ButtonHandlers {
  resign(): void;
  offerDraw(): void;
  acceptDraw(): void;
  declineDraw(): void;
}

export class Hud {
  private hud = document.getElementById("hud")!;
  private statsVisible = false;
  private overlay = document.getElementById("overlay")!;
  private status = document.getElementById("status")!;
  private toast = document.getElementById("toast")!;
  private toastTimer: number | undefined;
  private promotion = document.getElementById("promotion")!;
  private promotionOptions = document.getElementById("promotion-options")!;
  private crosshair = document.getElementById("crosshair")!;
  /** The duel intro / outro's full-screen fade (plan duel-board-animations D6, D7). */
  private fade = document.getElementById("fade")!;
  private fadeShown = -1;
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
  private rematch = byId("rematch") as HTMLButtonElement;
  private rematchAccept = byId("rematch-accept");
  private rematchDecline = byId("rematch-decline");
  /** The practice range's panel and Leave button (plan practice-range D5, D10). */
  private practiceHud = byId("practice-hud");
  private practiceShown = "";
  private net = byId("net");
  private netText = this.net.querySelector<HTMLElement>(".ms")!;
  /** What the connection indicator last showed, so a frame without a change writes nothing (plan connection-indicator D10). */
  private netShown = "";

  private moves = byId("moves");
  private movesToggle = byId("moves-toggle") as HTMLButtonElement;
  private movesList = byId("moves-list");
  private movesShown = "";
  /** The **Move list**'s collapsed state, stored (plan move-list D11); `movesCollapsed` reads the store, so it is declared after it. */
  private movesStore = keyStorage(() => localStorage, "fps-chess-moves-collapsed");
  private movesCollapsed = startCollapsed(this.movesStore.get(), window.innerWidth);

  constructor() {
    this.outcome.addEventListener("click", (e) => {
      e.stopPropagation();
      this.hideOutcome();
    });
    this.setMovesCollapsed(this.movesCollapsed);
    this.movesToggle.addEventListener("click", (e) => {
      e.stopPropagation();
      this.setMovesCollapsed(!this.movesCollapsed);
      this.movesStore.set(this.movesCollapsed ? "1" : "0");
      if (!this.movesCollapsed) this.movesList.scrollTop = this.movesList.scrollHeight;
    });
  }

  private setMovesCollapsed(collapsed: boolean): void {
    this.movesCollapsed = collapsed;
    this.movesToggle.setAttribute("aria-expanded", String(!collapsed));
    this.movesList.hidden = collapsed;
  }

  /** The **Move list** panel (plan move-list D9–D13), or hide it with null; rebuilt only when what it shows changed. */
  setMoveList(view: MoveListView | null): void {
    this.moves.classList.toggle("hidden", view === null);
    if (!view) return;
    const t = tr().moves;
    // What it shows, plus the language (its title text names it), so a language switch rebuilds too.
    const language = t.title(0);
    const key = JSON.stringify([view, language]);
    if (key === this.movesShown) return;
    this.movesShown = key;
    this.movesToggle.textContent = t.title(view.count);
    const list = this.movesList;
    // Follow the newest move unless the player scrolled up (D10).
    const atBottom = list.scrollTop + list.clientHeight >= list.scrollHeight - 4;
    const cell = (c: MoveCell | null): HTMLElement => {
      const span = document.createElement("span");
      if (!c) return span;
      if (c.mark === "lost") {
        const s = document.createElement("s");
        s.textContent = c.text;
        span.append(s, " ✗");
        span.className = "lost";
        span.title = t.lost;
      } else {
        span.textContent = c.mark === "won" ? `${c.text} ⚔` : c.text;
        if (c.mark === "won") {
          span.className = "won";
          span.title = t.won;
        }
      }
      return span;
    };
    const rows = view.rows.map((r) => {
      const li = document.createElement("li");
      const num = document.createElement("span");
      num.className = "num";
      num.textContent = `${r.number}.`;
      li.append(num, cell(r.white), cell(r.black));
      return li;
    });
    if (view.score !== null) {
      const li = document.createElement("li");
      li.className = "score";
      li.textContent = view.score;
      rows.push(li);
    }
    list.replaceChildren(...rows);
    if (atBottom && !this.movesCollapsed) list.scrollTop = list.scrollHeight;
  }

  /** Wire the match buttons once. Resign needs a confirming second click. */
  onButtons(h: ButtonHandlers): void {
    this.resign.addEventListener("click", () => {
      if (this.resignTimer !== undefined) {
        this.resetResign();
        h.resign();
        return;
      }
      this.resign.textContent = tr().hud.confirmResign;
      this.resignTimer = window.setTimeout(() => this.resetResign(), RESIGN_CONFIRM_MS);
    });
    this.offerDraw.addEventListener("click", h.offerDraw);
    this.acceptDraw.addEventListener("click", h.acceptDraw);
    this.declineDraw.addEventListener("click", h.declineDraw);
  }

  /** Wire Leave practice once (one click, no confirm: plan practice-range D5). */
  onLeavePractice(leave: () => void): void {
    byId("leave-practice").addEventListener("click", leave);
  }

  /** The practice stats panel, or `null` outside a practice (D10). Texts only (`textContent`). */
  setPractice(view: { shots: string; hits: string; accuracy: string; last: string; best: string; mode: string } | null): void {
    const key = view === null ? "" : JSON.stringify(view);
    if (key === this.practiceShown) return;
    this.practiceShown = key;
    this.practiceHud.classList.toggle("hidden", view === null);
    if (!view) return;
    byId("ps-shots").textContent = view.shots;
    byId("ps-hits").textContent = view.hits;
    byId("ps-accuracy").textContent = view.accuracy;
    byId("ps-last").textContent = view.last;
    byId("ps-best").textContent = view.best;
    byId("ps-mode").textContent = view.mode;
  }

  private resetResign(): void {
    clearTimeout(this.resignTimer);
    this.resignTimer = undefined;
    this.resign.textContent = tr().hud.resign;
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

  /**
   * The game over screen (plan interface D6): result, duel tally, the
   * rematch buttons for `rematch` (plan rematch D16), Play again / Main menu.
   * Drawn again whenever the rematch state changes.
   */
  showGameOver(text: string, record: { won: number; lost: number }, rematch: RematchControls, h: GameOverHandlers): void {
    this.gameoverText.textContent = text;
    this.gameoverRecord.textContent = record.won + record.lost > 0 ? recordText(record) : "";
    this.rematch.hidden = rematch !== "offer" && rematch !== "offered";
    this.rematch.disabled = rematch === "offered";
    this.rematch.textContent = rematch === "offered" ? tr().hud.rematchOffered : tr().hud.rematch;
    this.rematchAccept.hidden = rematch !== "answer";
    this.rematchDecline.hidden = rematch !== "answer";
    this.rematch.onclick = h.offerRematch;
    this.rematchAccept.onclick = h.acceptRematch;
    this.rematchDecline.onclick = h.declineRematch;
    this.playAgain.onclick = () => {
      this.hideGameOver();
      h.playAgain();
    };
    this.mainMenu.onclick = () => {
      this.hideGameOver();
      h.menu();
    };
    this.gameover.classList.remove("hidden");
  }

  hideGameOver(): void {
    this.gameover.classList.add("hidden");
  }

  /** Back to a clean HUD (Play again, plan D13). */
  reset(): void {
    this.setButtons("hidden");
    this.hidePromotion();
    this.clearToast();
    this.hideGameOver();
    this.barMemory = null;
    this.status.textContent = ""; // plan hud, D12: the retired line must not linger into the next match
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

  /** The duel HUD's trait key chip (plan key-bindings D3). */
  setTraitKey(label: string): void {
    byId("trait-key").textContent = label;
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
  private duelCountdown = byId("duel-countdown");
  private enemyBar = byId("enemy-health");
  private myBar = byId("my-health");
  private weaponName = byId("weapon-name");
  private ammoCount = byId("ammo-count");
  private reloadRing = byId("reload-ring");
  private reloadLabel = byId("reload-label");
  private traitRow = new TraitRow({ name: byId("trait-name"), row: byId("trait-row"), ring: byId("trait-ring") });
  private cardsRoot = byId("cards");
  private tcLabel = byId("tc-label");
  private cardWhite = byId("card-white");
  private cardBlack = byId("card-black");
  /** Last healths shown, for the chip-off effect (plan hud, D6); cleared with the duel. */
  private barMemory: { my?: number | null; enemy?: number | null } | null = null;
  /** The crosshair's current weapon class, so it is not churned per frame. */
  private crosshairWeapon = "";

  private static WEAPON_CLASSES = ["weapon-pistol", "weapon-shotgun", "weapon-smg", "weapon-assault_rifle", "weapon-heavy"];

  /** The duel HUD (plan hud, D8), or hide it with null. */
  setDuelHud(view: DuelHudView | null): void {
    this.duel.classList.toggle("hidden", view === null);
    if (!view) {
      this.barMemory = null;
      if (this.crosshairWeapon) {
        this.crosshair.classList.remove(...Hud.WEAPON_CLASSES);
        this.crosshairWeapon = "";
      }
      return;
    }
    if (this.crosshairWeapon !== view.weapon.kind) {
      this.crosshair.classList.remove(...Hud.WEAPON_CLASSES);
      this.crosshair.classList.add(`weapon-${view.weapon.kind}`);
      this.crosshairWeapon = view.weapon.kind;
    }
    this.setBanner(view);
    if (this.duelTimer.textContent !== view.timer) this.duelTimer.textContent = view.timer;
    this.duelTimer.classList.toggle("urgent", view.urgent);
    const countdown = view.countdown ?? "";
    if (this.duelCountdown.textContent !== countdown) this.duelCountdown.textContent = countdown;
    this.duelCountdown.classList.toggle("hidden", view.countdown === null);
    this.duelCountdown.classList.toggle("fight", view.countdown === tr().duel.fight);
    const prev = this.barMemory ?? {};
    this.setBar(this.enemyBar, view.enemyHealth, prev.enemy);
    this.setBar(this.myBar, view.myHealth, prev.my);
    this.barMemory = { my: view.myHealth, enemy: view.enemyHealth };
    const w = view.weapon;
    if (this.weaponName.textContent !== w.name) this.weaponName.textContent = w.name;
    const ammo = ammoText(w.ammo, w.magazine);
    if (this.ammoCount.textContent !== ammo) this.ammoCount.textContent = ammo;
    const reloading = w.reloadProgress !== null;
    this.reloadLabel.classList.toggle("hidden", !reloading);
    this.reloadRing.classList.toggle("hidden", !reloading);
    if (reloading) this.reloadRing.style.setProperty("--p", String(w.reloadProgress));
  }

  /** Our trait and its cooldown (plan traits D12); `null` outside a duel clears the row; writes only on change (plan trait-row-reset). */
  setTrait(view: TraitHudView | null): void {
    this.traitRow.set(view);
  }

  private setBanner(view: DuelHudView): void {
    const a = this.duelBanner.querySelector(".attacker") as HTMLElement;
    const d = this.duelBanner.querySelector(".defender") as HTMLElement;
    const same =
      a.textContent === pieceGlyph(view.banner.attacker.kind) &&
      d.textContent === pieceGlyph(view.banner.defender.kind) &&
      a.className === `glyph attacker side-${view.banner.attacker.color}` &&
      d.className === `glyph defender side-${view.banner.defender.color}`;
    if (same) return; // the banner is static for a whole duel
    a.textContent = pieceGlyph(view.banner.attacker.kind);
    d.textContent = pieceGlyph(view.banner.defender.kind);
    a.className = `glyph attacker side-${view.banner.attacker.color}`;
    d.className = `glyph defender side-${view.banner.defender.color}`;
    this.duelBanner.title = bannerText(view.banner.attacker, view.banner.defender);
  }

  /** A health bar: fill + value, with the chip-off layer fading on damage (plan hud, D6). */
  private setBar(bar: HTMLElement, health: number | null, prev: number | null | undefined): void {
    if (health === prev) return; // unchanged: leave a running chip transition alone, skip the reflow
    const fill = bar.querySelector(".fill") as HTMLElement;
    const chip = bar.querySelector(".chip") as HTMLElement;
    const value = bar.querySelector(".value") as HTMLElement;
    const width = health ?? 0;
    if (prev !== undefined && health !== null && prev !== null && health < prev) {
      // The lost part lingers at the old width, then shrinks away fading.
      chip.style.transition = "none";
      chip.style.width = `${prev}%`;
      chip.style.opacity = "1";
      void chip.offsetWidth;
      chip.style.transition = "width 400ms ease-out, opacity 400ms ease-out";
      chip.style.width = `${width}%`;
      chip.style.opacity = "0";
    } else {
      // First sight or a rise: park the chip at the new width, invisible, no transition.
      chip.style.transition = "none";
      chip.style.width = `${width}%`;
      chip.style.opacity = "0";
    }
    fill.style.width = `${width}%`;
    value.textContent = health === null ? "–" : String(health);
  }

  /** The match's time control between the player cards (`"Blitz 3 + 2"`, plan time-controls D12). */
  setTimeControl(label: string): void {
    this.tcLabel.textContent = label;
  }

  /** The two board-view player cards (plan hud, D1), or hide them with null. */
  setCards(cards: { white: PlayerCardView; black: PlayerCardView } | null): void {
    this.cardsRoot.classList.toggle("hidden", cards === null);
    if (!cards) return;
    this.setCard(this.cardWhite, cards.white);
    this.setCard(this.cardBlack, cards.black);
  }

  private setCard(el: HTMLElement, v: PlayerCardView): void {
    // The card is rebuilt only when something it shows changed (clock ticks once a second).
    const key = [v.name, clockText(v.clockMs), v.captured.join(), v.toMove, v.checked, v.lowTime].join("|");
    if (el.dataset.view === key) return;
    el.dataset.view = key;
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

  /** Short message for 2 s (plan D9). */
  showToast(text: string): void {
    clearTimeout(this.toastTimer);
    this.toast.textContent = text;
    this.toastTimer = window.setTimeout(() => (this.toast.textContent = ""), TOAST_MS);
  }

  /** The **Connection indicator** (plan connection-indicator D1, D2); `null` hides it. In a duel it sits above the health bar. */
  setConnection(reading: ConnectionReading | null, inDuel: boolean): void {
    const key = reading ? `${reading.tier}|${reading.bars}|${reading.text}|${inDuel}` : "hidden";
    if (key === this.netShown) return;
    this.netShown = key;
    this.net.classList.toggle("hidden", reading === null);
    if (!reading) return;
    for (const tier of ["good", "fair", "poor", "none"]) this.net.classList.toggle(`tier-${tier}`, (reading.tier ?? "none") === tier);
    for (const bars of [0, 1, 2, 3]) this.net.classList.toggle(`bars-${bars}`, reading.bars === bars);
    this.net.classList.toggle("duel", inDuel);
    this.netText.textContent = reading.text;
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
        b.textContent = tr().pieceLabel(kind);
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

  /** How dark the screen is (0 clear .. 1 dark), for the duel intro and outro; written only on a change. */
  setFade(level: number): void {
    const v = Math.round(level * 100) / 100;
    if (v === this.fadeShown) return;
    this.fadeShown = v;
    this.fade.style.opacity = String(v);
  }

  /** The crosshair belongs to the first-person view only (plan D18). */
  setCrosshair(visible: boolean): void {
    this.crosshair.classList.toggle("hidden", !visible);
  }

  setStats(stats: Record<string, string | number>): void {
    if (!this.statsVisible) return; // hidden by default; F3 toggles (plan hud, D10)
    this.hud.textContent = Object.entries(stats)
      .map(([k, v]) => `${k}: ${v}`)
      .join("\n");
  }

  /** F3 shows/hides the debug stats; a reload starts hidden (plan hud, D10). */
  toggleStats(): void {
    this.statsVisible = !this.statsVisible;
    this.hud.classList.toggle("hidden", !this.statsVisible);
    if (!this.statsVisible) this.hud.textContent = "";
  }
}
