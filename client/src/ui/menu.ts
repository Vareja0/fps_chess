// The menu screens around a match (plan interface D3): main menu / the
// player hub, how to play, matchmaking, splash and rejoining. DOM only: it
// renders the flow's view (plan client-flow D20) and turns clicks into flow
// events. Text is always set with textContent (names are user-supplied).
import type { FlowEvent, FlowView, Half } from "../game/clientFlow";
import { validateName } from "../game/name";
import type { Settings } from "../game/settings";
import { chipText, TIME_CONTROLS, type Category } from "../game/timeControl";
import type { HistoryEntry } from "../net/history";
import type { Profile } from "../net/profile";
import type { AccountSummary } from "../net/protocol";
import { graphLine, ratingPoints } from "./graph";
import { coversGame, hubBar } from "./hub";
import {
  accountRecordText,
  elapsedText,
  historyRow,
  memberSinceText,
  playedText,
  winRateText,
  type HistoryRow,
} from "./text";

const byId = (id: string) => document.getElementById(id)!;

export interface MenuHandlers {
  /** Every menu action is a flow event. */
  dispatch(event: FlowEvent): void;
  /** The settings to show when the settings screen opens. */
  onSettingsOpen(): Settings;
  /** A settings control changed; persists and applies immediately (D5). */
  onSettings(settings: Settings): void;
}

type PageId = "menu" | "profile" | "history" | "howto" | "settings";

export class Menu {
  private screens = ["menu", "profile", "howto", "history", "matchmaking", "splash", "rejoining", "settings"].map(byId);
  private status = byId("status");
  private menu = byId("menu");
  private nameInput = byId("menu-name") as HTMLInputElement;
  private error = byId("menu-error");
  private note = byId("menu-note");
  private play = byId("menu-play") as HTMLButtonElement;
  private mmTime = byId("mm-time");
  private mmControl = byId("mm-tc");
  private picker = byId("menu-tc");
  private splashText = byId("splash-text");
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
  private historyStatus = byId("history-status");
  private historyList = byId("history-list");
  /** The view last rendered: parts that did not change are not rewritten (D20). */
  private last: FlowView | null = null;

  constructor(private h: MenuHandlers) {
    const go = (page: PageId) => () => h.dispatch({ type: "openPage", page });
    this.nameInput.addEventListener("input", () => this.refreshPlay());
    this.play.addEventListener("click", () => {
      if (this.last?.account) return h.dispatch({ type: "play", name: "" });
      const result = validateName(this.nameInput.value);
      if (result.ok) h.dispatch({ type: "play", name: result.name });
    });
    const auth = (kind: "login" | "signup") =>
      h.dispatch({ type: "auth", kind, username: this.loginUser.value.trim(), password: this.loginPass.value });
    this.login.addEventListener("submit", (e) => {
      e.preventDefault();
      auth("login");
    });
    byId("login-up").addEventListener("click", () => auth("signup"));
    byId("hub-play").addEventListener("click", () => h.dispatch({ type: "play", name: "" }));
    byId("hub-logout").addEventListener("click", () => h.dispatch({ type: "logout" }));
    for (const button of this.bar.querySelectorAll<HTMLElement>("[data-page]")) {
      button.addEventListener("click", go(button.dataset.page as PageId));
    }
    // The bar wraps on a narrow window: screens pad by its live height (D2).
    if (typeof ResizeObserver !== "undefined") new ResizeObserver(() => this.measureBar()).observe(this.bar);
    byId("history-back").addEventListener("click", go("menu"));
    byId("home-see-all").addEventListener("click", go("history"));
    this.nameInput.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !this.play.disabled) this.play.click();
    });
    byId("menu-howto").addEventListener("click", go("howto"));
    byId("howto-back").addEventListener("click", go("menu"));
    byId("menu-settings").addEventListener("click", go("settings"));
    byId("settings-back").addEventListener("click", go("menu"));
    for (const input of [this.sens, this.fov, this.invert, this.vol]) {
      input.addEventListener("input", () => {
        this.updateSettingLabels();
        h.onSettings(this.readSettings());
      });
    }
    byId("mm-cancel").addEventListener("click", () => h.dispatch({ type: "cancel" }));
    this.buildPicker();
  }

  /** Draw `view`; only what changed since the last render is touched (plan client-flow D20). */
  render(view: FlowView): void {
    const last = this.last;
    this.last = view;
    if (!last || last.account !== view.account) this.layoutAccount(view.account, last?.account ?? null);
    if (!last || last.menuEntry !== view.menuEntry) this.nameInput.value = view.prefill;
    this.note.textContent = view.note;
    this.refreshPlay();
    if (!last || last.timeControl !== view.timeControl) this.selectTimeControl(view.timeControl);
    this.login.querySelectorAll("button").forEach((b) => (b.disabled = view.login.busy));
    this.loginError.textContent = view.login.error;
    if (view.account) {
      if (!last || last.home.stats !== view.home.stats || last.account !== view.account) this.renderHomeStats(view.home.stats, view.account);
      if (!last || last.home.recent !== view.home.recent) this.renderList(view.home.recent, this.homeRecent, this.homeRecentStatus);
      if (!last || last.profile.profile !== view.profile.profile || last.account !== view.account) this.renderProfile(view.profile.profile, view.account);
      if (!last || last.profile.graph !== view.profile.graph) this.renderGraph(view.profile.graph);
    }
    if (!last || last.history !== view.history) this.renderList(view.history, this.historyList, this.historyStatus);
    this.mmControl.textContent = view.searching;
    // A new search starts at 0:00, not at the last search's time.
    if (view.queuedAt !== null && last?.queuedAt !== view.queuedAt) this.mmTime.textContent = elapsedText(0);
    this.splashText.textContent = view.splash;
    if (view.screen === "settings" && last?.screen !== "settings") this.fillSettings(this.h.onSettingsOpen());
    if (!last || last.screen !== view.screen) this.showOnly(view.screen);
  }

  /** One chip per preset, grouped under its category (plan time-controls D10). */
  private buildPicker(): void {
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
      chip.addEventListener("click", () => this.h.dispatch({ type: "timeControl", id: tc.id }));
      row.append(chip);
    }
  }

  /** Press the chip of `id` and release the others. */
  private selectTimeControl(id: string): void {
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

  /** The settings form with the player's current values (D5). */
  private fillSettings(current: Settings): void {
    this.sens.value = String(current.sensitivity);
    this.fov.value = String(current.fov);
    this.invert.checked = current.invertY;
    this.vol.value = String(current.volume);
    this.updateSettingLabels();
  }

  /** Guest (name field, nudge, login) or account (Home's stats and recent list) layout. */
  private layoutAccount(account: AccountSummary | null, before: AccountSummary | null): void {
    const guest = account === null;
    for (const el of [this.guest, this.login, this.nudge]) el.classList.toggle("hidden", !guest);
    for (const el of [this.homeStats, this.homeRecentBox]) el.classList.toggle("hidden", guest);
    // The bar has How to play and Settings for an account.
    for (const el of this.guestOnly) el.classList.toggle("hidden", !guest);
    this.menu.classList.toggle("account", !guest);
    // Logged in just now: the password is done with (plan client-flow D9).
    if (account && !before) this.loginPass.value = "";
    this.applyBar();
  }

  /** The hub bar for the screen showing now (plan player-hub D2). */
  private applyBar(): void {
    const { visible, current } = hubBar(this.showing(), this.last?.account != null);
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

  private refreshPlay(): void {
    if (this.last?.account) {
      this.play.disabled = false;
      this.error.textContent = "";
      return;
    }
    const result = validateName(this.nameInput.value);
    this.play.disabled = !result.ok;
    this.error.textContent = result.ok ? "" : result.error;
  }

  /** Show one screen, or none (back to the game). The status line hides under a screen. */
  private showOnly(id: string | null): void {
    for (const s of this.screens) s.classList.toggle("hidden", s.id !== id);
    this.status.style.visibility = id === null ? "" : "hidden";
    this.applyBar();
  }

  /** Home's stats: the cached summary while loading or on error (with the reason), else the fresh ones (player-hub D6, D10, D11). */
  private renderHomeStats(stats: Half<Profile>, cached: AccountSummary): void {
    if (stats.state === "ok") {
      const p = stats.value;
      this.homeName.textContent = p.username;
      this.homeRating.textContent = `Rating ${p.rating}`;
      this.homeRecord.textContent = accountRecordText(p);
      this.homePlayed.textContent = `${playedText(p.matches_played)} · ${winRateText(p)} win rate`;
      this.homeStatsNote.textContent = "";
      return;
    }
    if (stats.state === "loading") {
      this.homeName.textContent = cached.username;
      this.homeRating.textContent = `Rating ${cached.rating}`;
      this.homeRecord.textContent = "—";
      this.homePlayed.textContent = `${playedText(cached.matches_played)} · — win rate`;
    }
    this.homeStatsNote.textContent = stats.state === "error" ? stats.text : "";
  }

  /** A match list (Home's last matches, the History screen): loading, rows, or its error. */
  private renderList(half: Half<HistoryEntry[]>, list: HTMLElement, status: HTMLElement): void {
    if (half.state === "ok") {
      const rows: HistoryRow[] = half.value.map((m) => historyRow(m));
      status.textContent = rows.length === 0 ? "No matches yet" : "";
      list.replaceChildren(...rows.map(historyItem));
      return;
    }
    list.replaceChildren();
    status.textContent = half.state === "loading" ? "Loading…" : half.text;
  }

  /** The Profile page: the cache's fields while loading (and on error, with the reason), else the fresh profile (D7, D10, D11). */
  private renderProfile(half: Half<Profile>, cached: AccountSummary): void {
    if (half.state === "ok") {
      const p = half.value;
      this.profileName.textContent = p.username;
      this.profileSince.textContent = `Member since ${memberSinceText(p.member_since)}`;
      this.profileRating.textContent = `Rating ${p.rating}`;
      this.profileRecord.textContent = accountRecordText(p);
      this.profileWinRate.textContent = `${playedText(p.matches_played)} · ${winRateText(p)} win rate`;
      this.profileStatus.textContent = "";
      return;
    }
    if (half.state === "loading") {
      this.profileName.textContent = cached.username;
      this.profileSince.textContent = "Member since —";
      this.profileRating.textContent = `Rating ${cached.rating}`;
      this.profileRecord.textContent = "—";
      this.profileWinRate.textContent = "— win rate";
    }
    this.profileStatus.textContent = half.state === "loading" ? "Loading…" : half.text;
  }

  /** The **Rating graph** (D12), or its note with fewer than 2 points, or the graph half's own error. */
  private renderGraph(half: Half<HistoryEntry[]>): void {
    if (half.state === "loading") return this.profileGraph.replaceChildren();
    if (half.state === "error") {
      this.profileGraph.textContent = half.text;
      return;
    }
    const points = ratingPoints(half.value);
    if (points.length < 2) this.profileGraph.textContent = "Play a match to see your rating over time";
    else this.profileGraph.replaceChildren(ratingGraph(points));
  }

  /** A full page hides the game: the scene need not render (D20). */
  coversGame(): boolean {
    return coversGame(this.showing());
  }

  /** The id of the screen showing, or `null` (the game). */
  showing(): string | null {
    return this.screens.find((s) => !s.classList.contains("hidden"))?.id ?? null;
  }

  /** Advance the matchmaking timer; called from the frame loop with `Date.now()` (the flow's clock). */
  tick(now: number): void {
    const queuedAt = this.last?.queuedAt ?? null;
    if (queuedAt === null) return;
    this.mmTime.textContent = elapsedText(now - queuedAt);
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
  li.append(span("badge", row.badge), who, span("rating", row.rating), span("reason", row.detail), span("when", row.when));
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
