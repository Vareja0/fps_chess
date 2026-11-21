// The menu screens around a match (plan interface D3): main menu, how to
// play, matchmaking, splash and rejoining. DOM only — `main.ts` owns the
// flow between them. Text is always set with textContent (names are
// user-supplied).
import { validateName } from "../game/name";
import type { Settings } from "../game/settings";
import type { AccountSummary } from "../net/protocol";
import { accountText, elapsedText, type HistoryRow } from "./text";

const byId = (id: string) => document.getElementById(id)!;

export interface MenuHandlers {
  /** Play pressed: as the logged-in account, or as a guest with a valid name. */
  onPlay(name: string): void;
  /** Log in or sign up pressed; resolves to an error to show, or `null` on success (plan accounts D6). */
  onAuth(kind: "login" | "signup", username: string, password: string): Promise<string | null>;
  /** Log out pressed. */
  onLogout(): void;
  /** History pressed (logged in only, plan history-screen D2). */
  onHistoryOpen(): void;
  /** Back pressed on the History screen. */
  onHistoryBack(): void;
  /** Cancel pressed on the matchmaking screen. */
  onCancelQueue(): void;
  /** The settings to show when the settings screen opens. */
  onSettingsOpen(): Settings;
  /** A settings control changed; persists and applies immediately (D5). */
  onSettings(settings: Settings): void;
}

export class Menu {
  private screens = ["menu", "howto", "history", "matchmaking", "splash", "rejoining", "settings"].map(byId);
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
  private settings = byId("settings");
  private sens = byId("set-sens") as HTMLInputElement;
  private sensVal = byId("set-sens-val");
  private fov = byId("set-fov") as HTMLInputElement;
  private fovVal = byId("set-fov-val");
  private invert = byId("set-invert") as HTMLInputElement;
  private vol = byId("set-vol") as HTMLInputElement;
  private volVal = byId("set-vol-val");
  private guest = byId("menu-guest");
  private accountBox = byId("menu-account");
  private acctName = byId("acct-name");
  private acctStats = byId("acct-stats");
  private login = byId("menu-login") as HTMLFormElement;
  private loginUser = byId("login-user") as HTMLInputElement;
  private loginPass = byId("login-pass") as HTMLInputElement;
  private loginError = byId("login-error");
  private logout = byId("menu-logout");
  private historyButton = byId("menu-history");
  private history = byId("history");
  private historyStatus = byId("history-status");
  private historyList = byId("history-list");
  /** The logged-in account, or `null` for a guest. */
  private account: AccountSummary | null = null;
  /** When the matchmaking screen was shown, for the elapsed timer. */
  private queuedAt: number | null = null;

  constructor(h: MenuHandlers) {
    this.nameInput.addEventListener("input", () => this.refreshPlay());
    this.play.addEventListener("click", () => {
      if (this.account) return h.onPlay("");
      const result = validateName(this.nameInput.value);
      if (result.ok) h.onPlay(result.name);
    });
    const auth = async (kind: "login" | "signup") => {
      const buttons = this.login.querySelectorAll("button");
      buttons.forEach((b) => (b.disabled = true));
      this.loginError.textContent = "";
      try {
        const error = await h.onAuth(kind, this.loginUser.value.trim(), this.loginPass.value);
        if (error !== null) this.loginError.textContent = error;
        else this.loginPass.value = "";
      } finally {
        buttons.forEach((b) => (b.disabled = false));
      }
    };
    this.login.addEventListener("submit", (e) => {
      e.preventDefault();
      void auth("login");
    });
    byId("login-up").addEventListener("click", () => void auth("signup"));
    this.logout.addEventListener("click", () => h.onLogout());
    this.historyButton.addEventListener("click", () => h.onHistoryOpen());
    byId("history-back").addEventListener("click", () => h.onHistoryBack());
    this.nameInput.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !this.play.disabled) this.play.click();
    });
    byId("menu-howto").addEventListener("click", () => this.showOnly(this.byScreen("howto")));
    byId("howto-back").addEventListener("click", () => this.showOnly(this.menu));
    byId("menu-settings").addEventListener("click", () => this.showSettings(h.onSettingsOpen()));
    byId("settings-back").addEventListener("click", () => this.showOnly(this.menu));
    for (const input of [this.sens, this.fov, this.invert, this.vol]) {
      input.addEventListener("input", () => {
        this.updateSettingLabels();
        h.onSettings(this.readSettings());
      });
    }
    byId("mm-cancel").addEventListener("click", h.onCancelQueue);
  }

  private readSettings(): Settings {
    return {
      sensitivity: Number(this.sens.value),
      invertY: this.invert.checked,
      fov: Number(this.fov.value),
      volume: Number(this.vol.value),
    };
  }

  private updateSettingLabels(): void {
    this.sensVal.textContent = `${Number(this.sens.value).toFixed(2)}×`;
    this.fovVal.textContent = `${this.fov.value}°`;
    this.volVal.textContent = `${this.vol.value}%`;
  }

  /** Open the settings screen with the player's current values (D5). */
  showSettings(current: Settings): void {
    this.sens.value = String(current.sensitivity);
    this.fov.value = String(current.fov);
    this.invert.checked = current.invertY;
    this.vol.value = String(current.volume);
    this.updateSettingLabels();
    this.showOnly(this.settings);
  }

  private byScreen(id: string): HTMLElement {
    return this.screens.find((s) => s.id === id)!;
  }

  /** Show the logged-in panel for `account`, or the guest name field (plan accounts D6). */
  setAccount(account: AccountSummary | null): void {
    this.account = account;
    this.guest.classList.toggle("hidden", account !== null);
    this.login.classList.toggle("hidden", account !== null);
    this.accountBox.classList.toggle("hidden", account === null);
    this.logout.classList.toggle("hidden", account === null);
    this.historyButton.classList.toggle("hidden", account === null);
    if (account) {
      this.acctName.textContent = account.username;
      this.acctStats.textContent = accountText(account);
    }
    this.refreshPlay();
  }

  private refreshPlay(): void {
    if (this.account) {
      this.play.disabled = false;
      this.error.textContent = "";
      return;
    }
    const result = validateName(this.nameInput.value);
    this.play.disabled = !result.ok;
    this.error.textContent = result.ok ? "" : result.error;
  }

  /** Show one screen, or none (back to the game). The status line hides under a screen. */
  private showOnly(screen: HTMLElement | null): void {
    for (const s of this.screens) s.classList.toggle("hidden", s !== screen);
    this.status.style.visibility = screen === null ? "" : "hidden";
    if (screen !== this.matchmaking) this.queuedAt = null;
  }

  /** The main menu; `prefill` sets the name field, `note` sits under the buttons. */
  showMenu(prefill: string | null = null, note = ""): void {
    if (prefill !== null) this.nameInput.value = prefill;
    this.note.textContent = note;
    this.refreshPlay();
    this.showOnly(this.menu);
  }

  /** The History screen, empty, while its list loads (D6). */
  showHistoryLoading(): void {
    this.historyList.replaceChildren();
    this.historyStatus.textContent = "Loading…";
    this.showOnly(this.history);
  }

  /** The loaded list; textContent only, names are user-supplied (D11). */
  showHistory(rows: HistoryRow[]): void {
    this.historyStatus.textContent = rows.length === 0 ? "No matches yet" : "";
    this.historyList.replaceChildren(...rows.map(historyItem));
  }

  showHistoryError(text: string): void {
    this.historyList.replaceChildren();
    this.historyStatus.textContent = text;
  }

  /** Whether the screen with this id is the one showing (late answers, player-hub D11). */
  visible(screenId: string): boolean {
    return this.screens.some((s) => s.id === screenId && !s.classList.contains("hidden"));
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
    this.showOnly(null);
  }

  /** Advance the matchmaking timer; called from the frame loop. */
  tick(now: number): void {
    if (this.queuedAt === null) return;
    this.mmTime.textContent = elapsedText(now - this.queuedAt);
  }
}

/** One `<li>`: badge, opponent (+ guest tag), rating change; reason, when. */
function historyItem(row: HistoryRow): HTMLElement {
  const span = (cls: string, text: string) => {
    const el = document.createElement("span");
    el.className = cls;
    el.textContent = text;
    return el;
  };
  const who = span("who", `vs ${row.opponent}`);
  if (row.guest) who.append(span("tag", "guest"));
  const li = document.createElement("li");
  li.className = row.tone;
  li.append(span("badge", row.badge), who, span("rating", row.rating), span("reason", row.reason), span("when", row.when));
  return li;
}
