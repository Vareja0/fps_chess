// The menu screens around a match (plan interface D3): main menu, how to
// play, matchmaking, splash and rejoining. DOM only — `main.ts` owns the
// flow between them. Text is always set with textContent (names are
// user-supplied).
import { validateName } from "../game/name";
import { chipText, TIME_CONTROLS, type Category } from "../game/timeControl";
import type { Settings } from "../game/settings";
import type { Profile } from "../net/profile";
import type { AccountSummary } from "../net/protocol";
import { graphLine } from "./graph";
import { coversGame, hubBar } from "./hub";
import {
  accountRecordText,
  elapsedText,
  memberSinceText,
  playedText,
  winRateText,
  type HistoryRow,
} from "./text";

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
  /** Home just showed for a logged-in account: fetch its fresh stats (plan player-hub D6). */
  onHomeShown(): void;
  /** Profile pressed in the hub bar (D7). */
  onProfileOpen(): void;
  /** A time control chip pressed (plan time-controls D10): remember it and select it. */
  onTimeControl(id: string): void;
  /** Cancel pressed on the matchmaking screen. */
  onCancelQueue(): void;
  /** The settings to show when the settings screen opens. */
  onSettingsOpen(): Settings;
  /** A settings control changed; persists and applies immediately (D5). */
  onSettings(settings: Settings): void;
}

export class Menu {
  private screens = ["menu", "profile", "howto", "history", "matchmaking", "splash", "rejoining", "settings"].map(byId);
  private status = byId("status");
  private menu = byId("menu");
  private nameInput = byId("menu-name") as HTMLInputElement;
  private error = byId("menu-error");
  private note = byId("menu-note");
  private play = byId("menu-play") as HTMLButtonElement;
  private matchmaking = byId("matchmaking");
  private mmTime = byId("mm-time");
  private mmControl = byId("mm-tc");
  private picker = byId("menu-tc");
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
  private nudge = byId("menu-nudge");
  private homeStats = byId("home-stats");
  private homeName = byId("home-name");
  private homeRating = byId("home-rating");
  private homeRecord = byId("home-record");
  private homePlayed = byId("home-played");
  private homeStatsNote = byId("home-stats-note");
  private homeRecentBox = byId("home-recent-box");
  private homeRecentStatus = byId("home-recent-status");
  private homeRecent = byId("home-recent");
  private profile = byId("profile");
  private profileName = byId("profile-name");
  private profileSince = byId("profile-since");
  private profileRating = byId("profile-rating");
  private profileRecord = byId("profile-record");
  private profileWinRate = byId("profile-winrate");
  private profileStatus = byId("profile-status");
  private profileGraph = byId("profile-graph");
  private login = byId("menu-login") as HTMLFormElement;
  private loginUser = byId("login-user") as HTMLInputElement;
  private loginPass = byId("login-pass") as HTMLInputElement;
  private loginError = byId("login-error");
  private bar = byId("hub-bar");
  private guestOnly = ["menu-howto", "menu-settings"].map(byId);
  private history = byId("history");
  private historyStatus = byId("history-status");
  private historyList = byId("history-list");
  /** The logged-in account, or `null` for a guest. */
  private account: AccountSummary | null = null;
  /** When the matchmaking screen was shown, for the elapsed timer. */
  private queuedAt: number | null = null;
  private onHomeShown: () => void;

  constructor(h: MenuHandlers) {
    this.onHomeShown = h.onHomeShown;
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
    byId("hub-play").addEventListener("click", () => h.onPlay(""));
    byId("hub-logout").addEventListener("click", () => h.onLogout());
    const pages: Record<string, () => void> = {
      menu: () => this.showMenu(),
      profile: () => h.onProfileOpen(),
      history: () => h.onHistoryOpen(),
      howto: () => this.showOnly(this.byScreen("howto")),
      settings: () => this.showSettings(h.onSettingsOpen()),
    };
    for (const button of this.bar.querySelectorAll<HTMLElement>("[data-page]")) {
      button.addEventListener("click", () => pages[button.dataset.page!]());
    }
    // The bar wraps on a narrow window: screens pad by its live height (D2).
    if (typeof ResizeObserver !== "undefined") new ResizeObserver(() => this.measureBar()).observe(this.bar);
    byId("history-back").addEventListener("click", () => h.onHistoryBack());
    byId("home-see-all").addEventListener("click", () => h.onHistoryOpen());
    this.nameInput.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !this.play.disabled) this.play.click();
    });
    byId("menu-howto").addEventListener("click", () => this.showOnly(this.byScreen("howto")));
    byId("howto-back").addEventListener("click", () => this.showMenu());
    byId("menu-settings").addEventListener("click", () => this.showSettings(h.onSettingsOpen()));
    byId("settings-back").addEventListener("click", () => this.showMenu());
    for (const input of [this.sens, this.fov, this.invert, this.vol]) {
      input.addEventListener("input", () => {
        this.updateSettingLabels();
        h.onSettings(this.readSettings());
      });
    }
    byId("mm-cancel").addEventListener("click", h.onCancelQueue);
    this.buildPicker(h.onTimeControl);
  }

  /** One chip per preset, grouped under its category (plan time-controls D10). */
  private buildPicker(onPick: (id: string) => void): void {
    const groups = new Map<Category, HTMLElement>();
    for (const tc of TIME_CONTROLS) {
      let row = groups.get(tc.category);
      if (!row) {
        const group = document.createElement("div");
        group.className = "tc-group";
        const cat = document.createElement("div");
        cat.className = "tc-cat";
        cat.textContent = tc.category;
        row = document.createElement("div");
        row.className = "tc-row";
        group.append(cat, row);
        this.picker.append(group);
        groups.set(tc.category, row);
      }
      const chip = document.createElement("button");
      chip.type = "button";
      chip.dataset.tc = tc.id;
      chip.textContent = chipText(tc);
      chip.setAttribute("aria-pressed", "false");
      chip.addEventListener("click", () => onPick(tc.id));
      row.append(chip);
    }
  }

  /** Press the chip of `id` and release the others. */
  selectTimeControl(id: string): void {
    for (const chip of this.picker.querySelectorAll<HTMLElement>("[data-tc]")) {
      chip.setAttribute("aria-pressed", String(chip.dataset.tc === id));
    }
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

  /**
   * Lay the menu out for `account` (Home's stats and recent list) or for a
   * guest (name field, nudge, login). Writes no stats and never fetches:
   * `showMenu` and the fetched answers do (plan player-hub D6).
   */
  setAccount(account: AccountSummary | null): void {
    this.account = account;
    const guest = account === null;
    for (const el of [this.guest, this.login, this.nudge]) el.classList.toggle("hidden", !guest);
    for (const el of [this.homeStats, this.homeRecentBox]) el.classList.toggle("hidden", guest);
    // The bar has How to play and Settings for an account.
    for (const el of this.guestOnly) el.classList.toggle("hidden", !guest);
    this.menu.classList.toggle("account", !guest);
    this.refreshPlay();
    this.applyBar();
  }

  /** The hub bar for the screen showing now (plan player-hub D2). */
  private applyBar(): void {
    const { visible, current } = hubBar(this.showing(), this.account !== null);
    this.bar.classList.toggle("hidden", !visible);
    document.body.classList.toggle("hub", visible);
    for (const button of this.bar.querySelectorAll<HTMLElement>("[data-page]")) {
      if (button.dataset.page === current) button.setAttribute("aria-current", "page");
      else button.removeAttribute("aria-current");
    }
    this.measureBar();
  }

  /** `--hub-h` = the bar's height; a hidden bar measures 0, so it is skipped. */
  private measureBar(): void {
    if (this.bar.classList.contains("hidden")) return;
    document.body.style.setProperty("--hub-h", `${this.bar.offsetHeight}px`);
  }

  /** Home's stats from the cached summary while the fresh ones load (D6): record and win rate unknown. */
  private showCachedStats(account: AccountSummary): void {
    this.homeName.textContent = account.username;
    this.homeRating.textContent = `Rating ${account.rating}`;
    this.homeRecord.textContent = "—";
    this.homePlayed.textContent = `${playedText(account.matches_played)} · — win rate`;
    this.homeStatsNote.textContent = "";
    this.homeRecent.replaceChildren();
    this.homeRecentStatus.textContent = "Loading…";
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
    this.applyBar();
  }

  /**
   * The main menu (Home when logged in); `prefill` sets the guest name field,
   * `note` sits under the buttons. Home shows the cached stats, then asks for
   * fresh ones (D6).
   */
  showMenu(prefill: string | null = null, note = ""): void {
    if (prefill !== null) this.nameInput.value = prefill;
    this.note.textContent = note;
    this.refreshPlay();
    if (this.account) this.showCachedStats(this.account);
    this.showOnly(this.menu);
    if (this.account) this.onHomeShown();
  }

  /** Home's fresh stats (plan player-hub D6, D10). */
  showHomeStats(p: Profile): void {
    this.homeName.textContent = p.username;
    this.homeRating.textContent = `Rating ${p.rating}`;
    this.homeRecord.textContent = accountRecordText(p);
    this.homePlayed.textContent = `${playedText(p.matches_played)} · ${winRateText(p)} win rate`;
    this.homeStatsNote.textContent = "";
  }

  /** The stats could not be refreshed: the cached ones stay, with the reason under them (D11). */
  showHomeStatsError(text: string): void {
    this.homeStatsNote.textContent = text;
  }

  /** Home's last matches (D9). */
  showHomeRecent(rows: HistoryRow[]): void {
    this.homeRecentStatus.textContent = rows.length === 0 ? "No matches yet" : "";
    this.homeRecent.replaceChildren(...rows.map(historyItem));
  }

  showHomeRecentError(text: string): void {
    this.homeRecent.replaceChildren();
    this.homeRecentStatus.textContent = text;
  }

  /** The Profile page with what the cache knows, while the fresh profile loads (D7). */
  showProfileLoading(cached: AccountSummary): void {
    this.profileName.textContent = cached.username;
    this.profileSince.textContent = "Member since —";
    this.profileRating.textContent = `Rating ${cached.rating}`;
    this.profileRecord.textContent = "—";
    this.profileWinRate.textContent = "— win rate";
    this.profileStatus.textContent = "Loading…";
    this.profileGraph.replaceChildren();
    this.showOnly(this.profile);
  }

  /** The fresh profile (D10, D14). */
  showProfile(p: Profile): void {
    this.profileName.textContent = p.username;
    this.profileSince.textContent = `Member since ${memberSinceText(p.member_since)}`;
    this.profileRating.textContent = `Rating ${p.rating}`;
    this.profileRecord.textContent = accountRecordText(p);
    this.profileWinRate.textContent = `${playedText(p.matches_played)} · ${winRateText(p)} win rate`;
    this.profileStatus.textContent = "";
  }

  /** The **Rating graph** for oldest-first `points`, or its note with fewer than 2 (D12). */
  showProfileGraph(points: number[]): void {
    if (points.length < 2) {
      this.profileGraph.textContent = "Play a match to see your rating over time";
      return;
    }
    this.profileGraph.replaceChildren(ratingGraph(points));
  }

  /** The profile half failed: its reason in the status line; the cached fields stay (D11). */
  showProfileError(text: string): void {
    this.profileStatus.textContent = text;
  }

  /** The graph half failed: its reason where the graph would be, so neither half's text hides the other's. */
  showProfileGraphError(text: string): void {
    this.profileGraph.textContent = text;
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

  /** A full page hides the game: the scene need not render (D20). */
  coversGame(): boolean {
    return coversGame(this.showing());
  }

  /** The id of the screen showing, or `null` (the game). */
  showing(): string | null {
    return this.screens.find((s) => !s.classList.contains("hidden"))?.id ?? null;
  }

  /** Whether the screen with this id is the one showing (late answers, player-hub D11). */
  visible(screenId: string): boolean {
    return this.screens.some((s) => s.id === screenId && !s.classList.contains("hidden"));
  }

  /** The matchmaking page, naming the control searched for (`"Blitz 3 + 2"`, D12). */
  showMatchmaking(control: string): void {
    this.mmControl.textContent = control;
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
  li.append(span("badge", row.badge), who, span("rating", row.rating), span("reason", `${row.reason} · ${row.control}`), span("when", row.when));
  return li;
}

const SVG = "http://www.w3.org/2000/svg";
/** The line keeps clear of a right gutter where the high and low labels sit. */
const GRAPH = { width: 300, height: 120, pad: 8, gutter: 36 };

/** The rating line as SVG: numbers only, labels via textContent (D12, D15). */
function ratingGraph(points: number[]): SVGSVGElement {
  const { width, height, pad, gutter } = GRAPH;
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
  svg.setAttribute("role", "img");
  svg.setAttribute("aria-label", "Rating over recent matches");
  const line = document.createElementNS(SVG, "polyline");
  line.setAttribute("points", graphLine(points, width - gutter, height, pad).map(([x, y]) => `${x},${y}`).join(" "));
  svg.append(line);
  const label = (value: number, y: number, baseline: string) => {
    const text = document.createElementNS(SVG, "text");
    text.setAttribute("x", String(width - pad));
    text.setAttribute("y", String(y));
    text.setAttribute("text-anchor", "end");
    text.setAttribute("dominant-baseline", baseline);
    text.textContent = String(value);
    svg.append(text);
  };
  const high = Math.max(...points);
  const low = Math.min(...points);
  label(high, pad, "hanging");
  if (low !== high) label(low, height - pad, "auto");
  return svg;
}
