// The menu around a match (plan menu-redesign): the Header, the Play page
// (Board preview, Ready card, guest cards or Home), How to play, Settings,
// Profile and History, plus the splash and rejoining cards. DOM only: it
// renders the flow's view (plan client-flow D20) and turns clicks into flow
// events. Text is always set with textContent (names are user-supplied).
import { parseLanguage, tr, type Language } from "../i18n/i18n";
import { DIFFICULTIES, type FlowEvent, type FlowView, type Half, type InviteView, type OpenMatch, type Screen } from "../game/clientFlow";
import { inviteLink } from "../game/inviteLink";
import { PRACTICE_PIECES } from "../game/practice";
import { ARENA_POOL } from "../assets/arenas";
import { validateName } from "../game/name";
import { DEFAULT_SETTINGS, defaultSettings, type Settings } from "../game/settings";
import { ACTIONS, DEFAULT_KEYS, actionName, armKey, keyLabel, type Action, type KeyBindings } from "../game/keyBindings";
import { chipText, TIME_CONTROLS, timeControlLabel, type Category } from "../game/timeControl";
import type { HistoryEntry, MatchDetail } from "../net/history";
import type { Leaderboard } from "../net/leaderboard";
import type { Profile } from "../net/profile";
import type { AccountSummary, Difficulty, PieceKind } from "../net/protocol";
import { boardSvg } from "./boardSvg";
import { cssHex, DEFAULT_THEME_ID, THEMES, themeById, type ThemeId } from "../render/theme";
import { graphLine, ratingPoints } from "./graph";
import { coversGame, header, loginFocus, page, type HeaderItem } from "./hub";
import {
  accountRecordText,
  duelRows,
  elapsedText,
  historyRow,
  homeTiles,
  leaderboardView,
  type LeaderboardRow,
  memberSinceText,
  openMatchText,
  playedText,
  ratingText,
  winRateText,
  type HistoryRow,
  practicePieceText,
} from "./text";

const byId = (id: string) => document.getElementById(id)!;
/** As Resign's confirm in `hud.ts` (`RESIGN_CONFIRM_MS`): the second click must come within 3 s (plan account-settings D1). */
const DELETE_CONFIRM_MS = 3000;

export interface MenuHandlers {
  /** Every menu action is a flow event. */
  dispatch(event: FlowEvent): void;
  /** The settings to show when the settings screen opens. */
  onSettingsOpen(): Settings;
  /** A settings control changed; persists and applies immediately (D5). */
  onSettings(settings: Settings): void;
}

type PageId = "menu" | "profile" | "history" | "leaderboard" | "howto" | "settings" | "practice";

/** The flow's page for a Header item (`play` is the flow's `menu`). */
const PAGE_OF: Record<HeaderItem, PageId> = { play: "menu", practice: "practice", profile: "profile", history: "history", leaderboard: "leaderboard", howto: "howto", settings: "settings" };

export class Menu {
  /** The menu shell (plan menu-redesign D1b): Header, one page section, footer. */
  private root = byId("m-root");
  /** The page sections inside the shell. */
  private sections = ["menu", "practice", "profile", "howto", "history", "leaderboard", "settings"].map(byId);
  /** The **Practice range** page (plan practice-range D5, D13). */
  private practicePieces = byId("practice-pieces");
  private practiceArenas = byId("practice-arenas");
  private practiceStart = byId("practice-start") as HTMLButtonElement;
  private practiceNote = byId("practice-note");
  /** The picks shown; the flow's last choice until the player changes them. */
  private practicePick: { piece: PieceKind; arena: string | null } | null = null;
  /** Screens drawn as overlays outside the shell: the splash and rejoining cards (plan menu-redesign D6). */
  private overlays = ["splash", "rejoining"].map(byId);
  private readyIdle = byId("ready-idle");
  private readySearch = byId("ready-search");
  private nav = [...byId("m-nav").querySelectorAll<HTMLButtonElement>("[data-item]")];
  /** Locked with the Header while searching (plan menu-redesign D2); See all sits under the searching Ready card. */
  private headerButtons = [byId("m-wordmark"), byId("m-login"), byId("m-logout"), byId("m-learn"), byId("home-see-all")] as HTMLButtonElement[];
  private status = byId("status");
  private nameInput = byId("menu-name") as HTMLInputElement;
  private error = byId("menu-error");
  private note = byId("menu-note");
  private play = byId("menu-play") as HTMLButtonElement;
  /** **Private match** (plan private-match D4, D5). */
  private create = byId("menu-create") as HTMLButtonElement;
  /** Play vs bot and its Difficulty chips (plan bot D9). */
  private botPlay = byId("menu-bot-play") as HTMLButtonElement;
  private botField = byId("menu-bot-field");
  private botChips = byId("menu-bot").querySelector(".tc-row") as HTMLElement;
  private joinBtn = byId("menu-join") as HTMLButtonElement;
  private dismiss = byId("menu-dismiss") as HTMLButtonElement;
  private readyJoin = byId("ready-join");
  /** The **Invite preview** line (plan invite-preview D5). */
  private joinPreview = byId("join-preview");
  private joinHost = byId("join-host");
  private joinTc = byId("join-tc");
  private tcField = byId("menu-tc-field");
  private mmTitle = byId("mm-title");
  private mmInvite = byId("mm-invite");
  private mmCode = byId("mm-code");
  private mmLink = byId("mm-link") as HTMLInputElement;
  private mmCancel = byId("mm-cancel") as HTMLButtonElement;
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
  private lang = byId("set-lang") as HTMLSelectElement;
  private volVal = byId("set-vol-val");
  private guest = byId("menu-guest");
  private readyAccount = byId("ready-account");
  private readyUser = byId("ready-user");
  private guestBelow = byId("m-guest-below");
  private home = byId("m-home");
  private homeRating = byId("home-rating");
  private homeRecord = byId("home-record");
  private homeWinRate = byId("home-winrate");
  private homePlayed = byId("home-played");
  private homeStatsNote = byId("home-stats-note");
  private homeRecentStatus = byId("home-recent-status");
  private homeRecent = byId("home-recent");
  private profileName = byId("profile-name");
  private profileSince = byId("profile-since");
  private profileRating = byId("profile-rating");
  private profileRecord = byId("profile-record");
  private profileWinRate = byId("profile-winrate");
  private profileStatus = byId("profile-status");
  /** Account settings (plan account-settings D1). */
  private acctPassword = byId("acct-password") as HTMLFormElement;
  private acctCurrent = byId("acct-current") as HTMLInputElement;
  private acctNew = byId("acct-new") as HTMLInputElement;
  private acctRepeat = byId("acct-repeat") as HTMLInputElement;
  private acctLogoutAll = byId("acct-logout-all") as HTMLButtonElement;
  private acctDelete = byId("acct-delete") as HTMLFormElement;
  private acctDeletePassword = byId("acct-delete-password") as HTMLInputElement;
  private acctDeleteBtn = byId("acct-delete-btn") as HTMLButtonElement;
  private acctError = byId("acct-error");
  private acctDone = byId("acct-done");
  /** Delete needs a second click within DELETE_CONFIRM_MS (D1); local, like Resign's. */
  private deleteTimer: number | undefined;
  private profileGraph = byId("profile-graph");
  private login = byId("menu-login") as HTMLFormElement;
  private loginUser = byId("login-user") as HTMLInputElement;
  private loginPass = byId("login-pass") as HTMLInputElement;
  private loginError = byId("login-error");
  private historyStatus = byId("history-status");
  /** The **Leaderboard** page (plan leaderboard D6). */
  private lbStatus = byId("lb-status");
  private lbHead = byId("lb-head");
  private lbList = byId("lb-list");
  private lbGap = byId("lb-gap");
  private lbTail = byId("lb-tail");
  private lbNote = byId("lb-note");
  private historyList = byId("history-list");
  /** Header Log in asked for the login field; the next render focuses it if it shows (D17). */
  private loginPending = false;
  /** The Board preview turned 180° (local UI state, plan menu-redesign D8). */
  private boardFlipped = false;
  /** The **Board theme** shown and kept with the other settings (plan board-themes D8). */
  private theme: ThemeId = DEFAULT_THEME_ID;
  /** The Settings language choice; null follows the browser (plan translations D9). */
  private languageChoice: Language | null = null;
  /** The **Key binding**s shown and kept with the other settings (plan key-bindings D4, D6). */
  private bindings: KeyBindings = { ...DEFAULT_KEYS };
  /** The player's keyboard layout, once the browser reports it (plan key-bindings D3). */
  private layout: ReadonlyMap<string, string> | undefined;
  private controlButtons = new Map<Action, HTMLButtonElement>();
  private controlsNote = byId("controls-note");
  /** Keys taken while armed whose key-up is still to come: swallowed too (D4). */
  private swallowed = new Set<string>();
  /** The action whose button waits for a key, and how to stop waiting (D4). */
  private armed: { action: Action; stop: () => void } | null = null;
  /** The view last rendered: parts that did not change are not rewritten (D20). */
  private last: FlowView | null = null;

  constructor(private h: MenuHandlers) {
    const go = (page: PageId) => () => h.dispatch({ type: "openPage", page });
    this.acctPassword.addEventListener("submit", (e) => {
      e.preventDefault();
      h.dispatch({ type: "accountAction", action: { kind: "password", current: this.acctCurrent.value, next: this.acctNew.value, repeat: this.acctRepeat.value } });
    });
    this.acctLogoutAll.addEventListener("click", () => h.dispatch({ type: "accountAction", action: { kind: "logoutAll" } }));
    this.acctDelete.addEventListener("submit", (e) => {
      e.preventDefault();
      // An empty password is refused at once, before arming (the flow says why).
      if (this.deleteTimer === undefined && this.acctDeletePassword.value !== "") {
        this.acctDeleteBtn.textContent = tr().menu.confirmDelete;
        this.deleteTimer = window.setTimeout(() => this.disarmDelete(), DELETE_CONFIRM_MS);
        return;
      }
      this.disarmDelete();
      h.dispatch({ type: "accountAction", action: { kind: "delete", password: this.acctDeletePassword.value } });
    });
    // A History row opens or closes its match's duels (plan history-duels D1).
    this.historyList.addEventListener("click", (e) => {
      const id = (e.target as Element).closest("button.row")?.closest("li")?.dataset.id;
      if (id) h.dispatch({ type: "toggleMatch", id });
    });
    this.nameInput.addEventListener("input", () => this.refreshPlay());
    /** The name a Ready card start sends, or `null` for a guest name that is not valid. */
    const startName = (): string | null => {
      if (this.last?.account) return "";
      const result = validateName(this.nameInput.value);
      return result.ok ? result.name : null;
    };
    this.play.addEventListener("click", () => {
      const name = startName();
      if (name !== null) h.dispatch({ type: "play", name });
    });
    this.create.addEventListener("click", () => {
      const name = startName();
      if (name !== null) h.dispatch({ type: "createInvite", name });
    });
    this.botPlay.addEventListener("click", () => {
      const name = startName();
      if (name !== null) h.dispatch({ type: "playBot", name });
    });
    for (const level of DIFFICULTIES) {
      const chip = document.createElement("button");
      chip.type = "button";
      chip.dataset.bot = level;
      chip.textContent = tr().bot.difficulty[level];
      chip.setAttribute("aria-pressed", "false");
      chip.addEventListener("click", () => h.dispatch({ type: "botDifficulty", level }));
      this.botChips.append(chip);
    }
    this.joinBtn.addEventListener("click", () => {
      const name = startName();
      if (name !== null) h.dispatch({ type: "joinInvite", name });
    });
    this.dismiss.addEventListener("click", () => h.dispatch({ type: "dismissInvite" }));
    byId("mm-copy").addEventListener("click", () => h.dispatch({ type: "copyLink", origin: location.origin }));
    const auth = (kind: "login" | "signup") =>
      h.dispatch({ type: "auth", kind, username: this.loginUser.value.trim(), password: this.loginPass.value });
    this.login.addEventListener("submit", (e) => {
      e.preventDefault();
      auth("login");
    });
    byId("login-up").addEventListener("click", () => auth("signup"));
    // The Header only navigates; the page already shown is a no-op (plan menu-redesign D2).
    const open = (item: HeaderItem) => () => {
      if (this.last && page(this.last.screen) === item) return;
      h.dispatch({ type: "openPage", page: PAGE_OF[item] });
    };
    for (const button of this.nav) button.addEventListener("click", open(button.dataset.item as HeaderItem));
    byId("m-wordmark").addEventListener("click", open("play"));
    byId("m-learn").addEventListener("click", open("howto"));
    byId("m-login").addEventListener("click", () => {
      if (this.last?.screen === "menu") return this.focusLogin();
      this.loginPending = true;
      h.dispatch({ type: "openPage", page: "menu" });
    });
    byId("m-logout").addEventListener("click", () => h.dispatch({ type: "logout" }));
    byId("home-see-all").addEventListener("click", go("history"));
    this.nameInput.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !this.play.disabled) this.play.click();
    });
    byId("howto-back").addEventListener("click", go("menu"));
    byId("settings-back").addEventListener("click", go("menu"));
    // Restore defaults: setting inputs from code fires no input event, so apply it here (D7).
    byId("settings-restore").addEventListener("click", () => {
      this.disarm();
      this.controlsNote.textContent = "";
      this.fillSettings(DEFAULT_SETTINGS);
      h.onSettings(defaultSettings());
    });
    this.buildThemes();
    this.buildControls();
    // One listener for the key-ups of keys taken while armed: never a click on the focused button, never seen by the game.
    addEventListener(
      "keyup",
      (e) => {
        if (!this.swallowed.delete(e.code)) return;
        e.preventDefault();
        e.stopImmediatePropagation();
      },
      true,
    );
    addEventListener("blur", () => this.swallowed.clear());
    byId("controls-reset").addEventListener("click", () => {
      this.disarm();
      this.setBindings({ ...DEFAULT_KEYS }, "");
    });
    for (const input of [this.sens, this.fov, this.invert, this.vol]) {
      input.addEventListener("input", () => {
        this.updateSettingLabels();
        h.onSettings(this.readSettings());
      });
    }
    // The language applies at once, like the other settings (plan translations D9).
    this.lang.addEventListener("change", () => {
      this.languageChoice = parseLanguage(this.lang.value);
      h.onSettings(this.readSettings());
    });
    byId("mm-cancel").addEventListener("click", () => h.dispatch({ type: "cancel" }));
    this.buildPicker();
    this.buildPractice();
    this.showTheme(h.onSettingsOpen().theme);
    byId("m-board-turn").addEventListener("click", () => {
      this.boardFlipped = !this.boardFlipped;
      this.drawBoard();
    });
  }

  /** The language changed (plan translations D9): the texts built once, then every part of the view, drawn again. */
  relabel(): void {
    for (const card of this.practicePieces.querySelectorAll<HTMLElement>("[data-piece]")) card.textContent = practicePieceText(card.dataset.piece as PieceKind);
    const random = this.practiceArenas.querySelector<HTMLElement>('[data-arena=""]');
    if (random) random.textContent = tr().menu.random;
    for (const name of document.querySelectorAll<HTMLElement>("[data-theme-name]")) name.textContent = tr().theme[name.dataset.themeName as ThemeId];
    for (const name of byId("set-controls").querySelectorAll<HTMLElement>("[data-action]")) name.textContent = actionName(name.dataset.action as Action);
    for (const chip of this.botChips.querySelectorAll<HTMLElement>("[data-bot]")) chip.textContent = tr().bot.difficulty[chip.dataset.bot as Difficulty];
    this.drawControls();
    const view = this.last;
    this.last = null;
    if (view) this.render(view);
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
    if (!last || last.botDifficulty !== view.botDifficulty) {
      for (const chip of this.botChips.querySelectorAll<HTMLElement>("[data-bot]")) chip.setAttribute("aria-pressed", String(chip.dataset.bot === view.botDifficulty));
    }
    this.login.querySelectorAll("button").forEach((b) => (b.disabled = view.login.busy));
    this.loginError.textContent = view.login.error;
    if (view.account) {
      if (!last || last.home.stats !== view.home.stats || last.account !== view.account) this.renderHomeStats(view.home.stats, view.account);
      if (!last || last.home.recent !== view.home.recent) this.renderList(view.home.recent, this.homeRecent, this.homeRecentStatus);
      if (!last || last.profile.profile !== view.profile.profile || last.account !== view.account) this.renderProfile(view.profile.profile, view.account);
      if (!last || last.profile.graph !== view.profile.graph) this.renderGraph(view.profile.graph);
    }
    if (!last || last.leaderboard !== view.leaderboard) this.renderLeaderboard(view.leaderboard);
    if (!last || last.accountForm !== view.accountForm || last.screen !== view.screen) this.renderAccountForm(view, last);
    if (!last || last.history !== view.history || last.historyOpen !== view.historyOpen) this.renderHistory(view.history, view.historyOpen);
    if (!last || last.invite !== view.invite) this.renderInvite(view.invite);
    this.mmControl.textContent = view.invite?.mode === "join" ? "" : view.searching;
    this.renderPractice(view);
    // A new search starts at 0:00, not at the last search's time.
    if (view.queuedAt !== null && last?.queuedAt !== view.queuedAt) this.mmTime.textContent = elapsedText(0);
    this.splashText.textContent = view.splash;
    if (view.screen === "settings" && last?.screen !== "settings") this.fillSettings(this.h.onSettingsOpen());
    if (view.screen !== "settings") this.disarm();
    if (!last || last.screen !== view.screen) this.showOnly(view.screen, last?.screen ?? null);
    const was = last ? header(last.screen, last.account, last.stage === "practiceStarting") : null;
    const now = header(view.screen, view.account, view.stage === "practiceStarting");
    if (!was || was.current !== now.current || was.locked !== now.locked || was.items.join() !== now.items.join()) this.applyHeader(now);
    if (!last || last.account !== view.account) this.applyWho(view.account);
    if (loginFocus(this.loginPending, view.screen, view.account)) this.focusLogin();
    this.loginPending = false;
  }

  /** Bring the login card into view and put the cursor in its username field. */
  private focusLogin(): void {
    this.login.scrollIntoView({ block: "center" });
    this.loginUser.focus({ preventScroll: true });
  }

  /** The Header's nav: which items, which one is current, locked while searching (plan menu-redesign D2). */
  private applyHeader(view: ReturnType<typeof header>): void {
    for (const button of this.nav) {
      const item = button.dataset.item as HeaderItem;
      button.classList.toggle("hidden", !view.items.includes(item));
      if (item === view.current) button.setAttribute("aria-current", "page");
      else button.removeAttribute("aria-current");
      button.disabled = view.locked;
    }
    for (const button of this.headerButtons) button.disabled = view.locked;
  }

  /** The Header's right side: a guest with Log in, or the account's name, rating and Log out. */
  private applyWho(account: AccountSummary | null): void {
    for (const id of ["m-guest", "m-login"]) byId(id).classList.toggle("hidden", account !== null);
    for (const id of ["m-user", "m-rating", "m-logout"]) byId(id).classList.toggle("hidden", account === null);
    byId("m-user").textContent = account?.username ?? "";
    byId("m-rating").textContent = account ? tr().menu.rating(ratingText(account.rating, account.provisional)) : "";
  }

  /** One button per **Board theme** with its name and a 2×2 swatch (plan board-themes D4). */
  private buildThemes(): void {
    const row = byId("set-theme");
    for (const t of THEMES) {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "m-theme";
      button.dataset.theme = t.id;
      button.setAttribute("aria-pressed", "false");
      const swatch = document.createElement("span");
      swatch.className = "m-swatch";
      swatch.setAttribute("aria-hidden", "true");
      // Light / dark square on top, dark / light below; the white piece on the light squares.
      for (const [square, piece] of [
        [t.lightSquare, t.whitePiece],
        [t.darkSquare, t.blackPiece],
        [t.darkSquare, t.whitePiece],
        [t.lightSquare, t.blackPiece],
      ]) {
        const cell = document.createElement("span");
        cell.style.background = cssHex(square);
        const dot = document.createElement("i");
        dot.style.background = cssHex(piece);
        cell.append(dot);
        swatch.append(cell);
      }
      const name = document.createElement("span");
      name.dataset.themeName = t.id;
      name.textContent = tr().theme[t.id];
      button.append(swatch, name);
      // Applied and stored at once, like the sliders (D3, D8).
      button.addEventListener("click", () => {
        this.showTheme(t.id);
        this.h.onSettings(this.readSettings());
      });
      row.append(button);
    }
  }

  /** `id` is the theme: its button pressed, the Board preview redrawn in it (D8). */
  private showTheme(id: ThemeId): void {
    this.theme = id;
    for (const button of byId("set-theme").querySelectorAll<HTMLElement>("[data-theme]")) {
      button.setAttribute("aria-pressed", String(button.dataset.theme === id));
    }
    this.drawBoard();
  }

  /** The Board preview, turned as the player left it, in the current theme. */
  private drawBoard(): void {
    byId("m-board").replaceChildren(boardSvg(this.boardFlipped, themeById(this.theme)));
  }

  /** One chip per preset, grouped under its category (plan time-controls D10). */
  /** The piece cards and arena chips (plan practice-range D13). */
  private buildPractice(): void {
    for (const kind of PRACTICE_PIECES) {
      const card = document.createElement("button");
      card.type = "button";
      card.dataset.piece = kind;
      card.textContent = practicePieceText(kind);
      card.addEventListener("click", () => this.pickPractice({ piece: kind }));
      this.practicePieces.append(card);
    }
    for (const name of [null, ...ARENA_POOL]) {
      const chip = document.createElement("button");
      chip.type = "button";
      chip.dataset.arena = name ?? "";
      chip.textContent = name === null ? tr().menu.random : name[0].toUpperCase() + name.slice(1);
      chip.addEventListener("click", () => this.pickPractice({ arena: name }));
      this.practiceArenas.append(chip);
    }
    this.practiceStart.addEventListener("click", () => {
      const view = this.last;
      if (!view) return;
      const { piece, arena } = this.practicePick ?? view.practice;
      // A guest plays under the name they last chose (its prefill); an account by its token.
      this.h.dispatch({ type: "startPractice", name: view.account ? "" : view.prefill, piece, arena });
    });
  }

  private pickPractice(change: Partial<{ piece: PieceKind; arena: string | null }>): void {
    const base = this.practicePick ?? this.last?.practice ?? { piece: "pawn", arena: null };
    this.practicePick = { piece: base.piece, arena: base.arena, ...change };
    if (this.last) this.renderPractice(this.last);
  }

  private renderPractice(view: FlowView): void {
    const pick = this.practicePick ?? view.practice;
    for (const b of this.practicePieces.querySelectorAll<HTMLButtonElement>("button")) b.setAttribute("aria-pressed", String(b.dataset.piece === pick.piece));
    for (const b of this.practiceArenas.querySelectorAll<HTMLButtonElement>("button")) b.setAttribute("aria-pressed", String((b.dataset.arena || null) === pick.arena));
    this.practiceStart.disabled = view.stage === "practiceStarting";
    this.practiceStart.textContent = view.stage === "practiceStarting" ? tr().menu.starting : tr().menu.startPractice;
    this.practiceNote.textContent = view.screen === "practice" ? view.note : "";
  }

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
      // A slider change never resets the stored theme (D8).
      theme: this.theme,
      bindings: { ...this.bindings },
      language: this.languageChoice,
    };
  }

  private updateSettingLabels(): void {
    this.sensVal.textContent = `${Number(this.sens.value).toFixed(2)}×`;
    this.fovVal.textContent = `${this.fov.value}°`;
    this.volVal.textContent = `${this.vol.value}%`;
  }

  /** One row per duel action: its name and a button showing its key (plan key-bindings D4). */
  private buildControls(): void {
    const list = byId("set-controls");
    for (const action of ACTIONS) {
      const name = document.createElement("span");
      name.dataset.action = action;
      name.textContent = actionName(action);
      const button = document.createElement("button");
      button.type = "button";
      button.setAttribute("aria-pressed", "false");
      button.addEventListener("click", () => (this.armed?.action === action ? this.disarm() : this.arm(action)));
      this.controlButtons.set(action, button);
      list.append(name, button);
    }
    this.drawControls();
  }

  /** The player's layout arrived or the keys changed: key names and How to play follow (D3). */
  setKeyLabels(layout: ReadonlyMap<string, string> | undefined, howToPlay: string): void {
    this.layout = layout;
    byId("howto-controls").textContent = howToPlay;
    this.drawControls();
  }

  /** The buttons as the bindings and the armed state say. */
  private drawControls(): void {
    for (const [action, button] of this.controlButtons) {
      const armed = this.armed?.action === action;
      button.textContent = armed ? tr().menu.pressKey : keyLabel(this.bindings[action], this.layout);
      button.setAttribute("aria-pressed", String(armed));
      button.setAttribute("aria-label", `${actionName(action)}: ${button.textContent}`);
      button.disabled = this.armed !== null && !armed;
    }
  }

  /**
   * Wait for `action`'s key (D4): while armed, a capture-phase listener takes
   * the next key press (and its key-up) before the duel controls or any other
   * handler; a click elsewhere or the window losing focus cancels.
   */
  private arm(action: Action): void {
    this.disarm();
    this.controlsNote.textContent = "";
    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.repeat) return;
      this.swallowed.add(e.code);
      const result = armKey(this.bindings, action, e.code);
      if (result.kind === "refused") {
        this.controlsNote.textContent = tr().menu.keyRefused;
        return;
      }
      this.disarm();
      if (result.kind === "cancelled") return;
      this.setBindings(result.keys, result.kind === "swapped" ? tr().menu.swapped(actionName(result.with)) : "");
    };
    const onPointer = (e: Event) => {
      if (e.target !== this.controlButtons.get(action)) this.disarm();
    };
    const onBlur = () => this.disarm();
    addEventListener("keydown", onKeyDown, true);
    addEventListener("pointerdown", onPointer, true);
    addEventListener("blur", onBlur);
    this.armed = {
      action,
      stop: () => {
        removeEventListener("keydown", onKeyDown, true);
        removeEventListener("pointerdown", onPointer, true);
        removeEventListener("blur", onBlur);
      },
    };
    this.drawControls();
  }

  private disarm(): void {
    if (this.armed === null) return;
    const { stop } = this.armed;
    this.armed = null;
    stop();
    this.drawControls();
  }

  /** New bindings: shown, noted, applied and saved with the other settings (D4, D7). */
  private setBindings(bindings: KeyBindings, note: string): void {
    this.bindings = bindings;
    this.controlsNote.textContent = note;
    this.drawControls();
    this.h.onSettings(this.readSettings());
  }

  /** The settings form with the player's current values (D5). */
  private fillSettings(current: Settings): void {
    this.sens.value = String(current.sensitivity);
    this.fov.value = String(current.fov);
    this.invert.checked = current.invertY;
    this.vol.value = String(current.volume);
    this.showTheme(current.theme);
    this.languageChoice = current.language;
    this.lang.value = current.language ?? "";
    this.bindings = { ...current.bindings };
    this.drawControls();
    this.updateSettingLabels();
  }

  /** Guest (name field, steps and login card) or account (read-only name, Home) layout. */
  private layoutAccount(account: AccountSummary | null, before: AccountSummary | null): void {
    const guest = account === null;
    for (const el of [this.guest, this.guestBelow]) el.classList.toggle("hidden", !guest);
    for (const el of [this.home, this.readyAccount]) el.classList.toggle("hidden", guest);
    this.readyUser.textContent = account?.username ?? "";
    // Logged in just now: the password is done with (plan client-flow D9).
    if (account && !before) this.loginPass.value = "";
  }

  private refreshPlay(): void {
    const result = this.last?.account ? { ok: true as const } : validateName(this.nameInput.value);
    for (const b of [this.play, this.create, this.joinBtn, this.botPlay]) b.disabled = !result.ok;
    this.error.textContent = result.ok ? "" : result.error;
  }

  /**
   * The Ready card's private match parts (plan private-match D4, D5): join mode shows only the name, Join match
   * and Dismiss; hosting shows the code, the link and Copy link in the search panel; a join in flight has no Cancel.
   */
  private renderInvite(invite: InviteView): void {
    const joining = invite?.mode === "join";
    this.readyJoin.classList.toggle("hidden", !joining);
    for (const el of [this.play, this.create, this.tcField, this.botField]) el.classList.toggle("hidden", joining);
    for (const el of [this.joinBtn, this.dismiss]) el.classList.toggle("hidden", !joining);
    const preview = invite?.mode === "join" && invite.preview.state === "ok" ? invite.preview : null;
    this.joinPreview.classList.toggle("hidden", preview === null);
    // Text only: the host's name comes from another player (D5).
    this.joinHost.textContent = preview?.host ?? "";
    this.joinTc.textContent = preview ? timeControlLabel(preview.timeControl) : "";
    const hosting = invite?.mode === "host";
    this.mmInvite.classList.toggle("hidden", !hosting);
    this.mmCancel.classList.toggle("hidden", joining);
    this.mmTitle.textContent = hosting ? tr().menu.waitingFriend : joining ? tr().menu.joining : tr().menu.searching;
    const code = hosting ? invite.code : null;
    this.mmCode.textContent = code ?? "…";
    this.mmLink.value = code ? inviteLink(location.origin, code) : "";
  }

  /**
   * Show the screen: a page in the shell (searching is the Play page with the Ready card searching,
   * plan menu-redesign D6), or an overlay; none = back to the game. The status line hides under any screen.
   */
  private showOnly(screen: Screen, before: Screen | null): void {
    const shown = page(screen);
    const section = shown === null ? null : PAGE_OF[shown];
    this.root.classList.toggle("hidden", section === null);
    for (const s of this.sections) s.classList.toggle("hidden", s.id !== section);
    for (const s of this.overlays) s.classList.toggle("hidden", s.id !== screen);
    const searching = screen === "matchmaking";
    this.readyIdle.classList.toggle("hidden", searching);
    this.readySearch.classList.toggle("hidden", !searching);
    if (section !== null && shown !== page(before)) this.root.scrollTop = 0;
    this.status.style.visibility = screen === null ? "" : "hidden";
  }

  /** Home's four tiles (plan menu-redesign D13): fresh, or the cached summary while loading or on error. */
  private renderHomeStats(stats: Half<Profile>, cached: AccountSummary): void {
    const t = homeTiles(stats, cached);
    this.homeRating.textContent = t.rating;
    this.homeRecord.textContent = t.record;
    this.homeWinRate.textContent = t.winRate;
    this.homePlayed.textContent = t.played;
    this.homeStatsNote.textContent = t.note;
  }

  /** A match list (Home's last matches, the History screen): loading, rows, or its error. */
  private renderList(half: Half<HistoryEntry[]>, list: HTMLElement, status: HTMLElement): void {
    if (half.state === "ok") {
      const rows: HistoryRow[] = half.value.map((m) => historyRow(m));
      status.textContent = rows.length === 0 ? tr().menu.noMatches : "";
      list.replaceChildren(...rows.map((r) => historyItem(r)));
      return;
    }
    list.replaceChildren();
    status.textContent = half.state === "loading" ? tr().history.loading : half.text;
  }

  /** Account settings (D1, D12): busy, error, done; fields cleared on success and on opening the page. */
  private renderAccountForm(view: FlowView, last: FlowView | null): void {
    const form = view.accountForm;
    const opened = view.screen === "profile" && last?.screen !== "profile";
    if (opened || (form.done !== "" && last?.accountForm.done !== form.done)) {
      for (const input of [this.acctCurrent, this.acctNew, this.acctRepeat, this.acctDeletePassword]) input.value = "";
    }
    if (form.busy || view.screen !== "profile") this.disarmDelete();
    for (const el of [...this.acctPassword.elements, ...this.acctDelete.elements, this.acctLogoutAll]) {
      (el as HTMLInputElement | HTMLButtonElement).disabled = form.busy;
    }
    this.acctError.textContent = form.error;
    this.acctDone.textContent = form.done;
  }

  private disarmDelete(): void {
    clearTimeout(this.deleteTimer);
    this.deleteTimer = undefined;
    this.acctDeleteBtn.textContent = tr().menu.deleteAccount;
  }

  /** The Leaderboard (D6): loading or its error, else the rows, the own row below them, and the lines. */
  private renderLeaderboard(half: Half<Leaderboard>): void {
    const view = half.state === "ok" ? leaderboardView(half.value) : null;
    this.lbList.replaceChildren(...(view?.rows ?? []).map(leaderboardItem));
    this.lbTail.replaceChildren(...(view?.tail ? [leaderboardItem(view.tail)] : []));
    this.lbHead.classList.toggle("hidden", !view || view.rows.length === 0);
    this.lbGap.classList.toggle("hidden", !view?.tail);
    this.lbStatus.textContent = half.state === "loading" ? tr().history.loading : half.state === "error" ? half.text : (view?.empty ?? "");
    this.lbNote.textContent = view?.note ?? "";
  }

  /** The History screen: its rows as buttons, the open match's duels under its row; focus stays on the row (plan history-duels D1). */
  private renderHistory(half: Half<HistoryEntry[]>, open: OpenMatch): void {
    if (half.state !== "ok") return this.renderList(half, this.historyList, this.historyStatus);
    const focused = document.activeElement?.closest<HTMLElement>("#history-list li")?.dataset.id;
    this.historyStatus.textContent = half.value.length === 0 ? tr().menu.noMatches : "";
    this.historyList.replaceChildren(
      ...half.value.map((m, i) => historyMatchItem(historyRow(m), m.id, i, open?.id === m.id ? open.detail : null)),
    );
    if (focused === undefined) return;
    for (const li of this.historyList.children) {
      if ((li as HTMLElement).dataset.id === focused) li.querySelector<HTMLButtonElement>("button.row")?.focus({ preventScroll: true });
    }
  }

  /** The Profile page: the cache's fields while loading (and on error, with the reason), else the fresh profile (D7, D10, D11). */
  private renderProfile(half: Half<Profile>, cached: AccountSummary): void {
    if (half.state === "ok") {
      const p = half.value;
      this.profileName.textContent = p.username;
      this.profileSince.textContent = tr().menu.memberSince(memberSinceText(p.member_since));
      this.profileRating.textContent = tr().menu.rating(ratingText(p.rating, p.provisional));
      this.profileRecord.textContent = accountRecordText(p);
      this.profileWinRate.textContent = `${playedText(p.matches_played)} · ${tr().menu.winRate(winRateText(p))}`;
      this.profileStatus.textContent = "";
      return;
    }
    if (half.state === "loading") {
      this.profileName.textContent = cached.username;
      this.profileSince.textContent = tr().menu.memberSince("—");
      this.profileRating.textContent = tr().menu.rating(ratingText(cached.rating, cached.provisional));
      this.profileRecord.textContent = "—";
      this.profileWinRate.textContent = tr().menu.winRate("—");
    }
    this.profileStatus.textContent = half.state === "loading" ? tr().history.loading : half.text;
  }

  /** The **Rating graph** (D12), or its note with fewer than 2 points, or the graph half's own error. */
  private renderGraph(half: Half<HistoryEntry[]>): void {
    if (half.state === "loading") return this.profileGraph.replaceChildren();
    if (half.state === "error") {
      this.profileGraph.textContent = half.text;
      return;
    }
    const points = ratingPoints(half.value);
    if (points.length < 2) this.profileGraph.textContent = tr().menu.graphEmpty;
    else this.profileGraph.replaceChildren(ratingGraph(points));
  }

  /** A full page hides the game: the scene need not render (D20). */
  coversGame(): boolean {
    return coversGame(this.showing());
  }

  /** The screen showing: the last rendered view's (plan menu-redesign D15), or `null` (the game). */
  showing(): string | null {
    return this.last?.screen ?? null;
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
  const li = document.createElement("li");
  li.className = row.tone;
  li.append(...rowSpans(row));
  return li;
}

/** A match row's spans: badge, opponent (+ guest tag), rating change, reason, when. */
function rowSpans(row: HistoryRow): HTMLElement[] {
  const who = span("who", `vs ${row.opponent}`);
  if (row.guest) who.append(span("tag", "guest"));
  return [span("badge", row.badge), who, span("rating", row.rating), span("reason", row.detail), span("when", row.when)];
}

const span = (cls: string, text: string) => {
  const el = document.createElement("span");
  el.className = cls;
  el.textContent = text;
  return el;
};

/** One Leaderboard `<li>`: rank, name, rating, played, win rate; the own row marked. */
function leaderboardItem(row: LeaderboardRow): HTMLElement {
  const li = document.createElement("li");
  li.className = row.mine ? "lb-row mine" : "lb-row";
  if (row.mine) li.setAttribute("aria-current", "true");
  li.append(span("rank", row.rank), span("name", row.name), span("rating", row.rating), span("played", row.played), span("win", row.winRate));
  return li;
}

/** A History `<li>`: the row as a button and, while open, the region with its duels or their status (D1, D5). */
function historyMatchItem(row: HistoryRow, id: string, index: number, detail: Half<MatchDetail> | null): HTMLElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "row";
  button.setAttribute("aria-expanded", String(detail !== null));
  button.append(...rowSpans(row));
  const li = document.createElement("li");
  li.className = `${row.tone} match`;
  li.dataset.id = id;
  li.append(button);
  if (detail === null) return li;
  const region = document.createElement("div");
  region.id = `duels-${index}`;
  region.className = "duels";
  region.setAttribute("role", "region");
  region.setAttribute("aria-label", tr().menu.duelsLabel);
  button.setAttribute("aria-controls", region.id);
  const status = openMatchText(detail);
  if (status !== null) region.append(span("m-note", status));
  else if (detail.state === "ok") {
    const list = document.createElement("ol");
    for (const d of duelRows(detail.value)) {
      const item = document.createElement("li");
      item.className = d.tone;
      item.append(span("title", d.title), span("outcome", d.outcome), span("why", d.reason), span("matchup", d.matchup), span("stats", d.you), span("stats", d.them));
      list.append(item);
    }
    region.append(list);
  }
  li.append(region);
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
  svg.setAttribute("aria-label", tr().menu.graphLabel);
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

