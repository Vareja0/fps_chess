// The **Client stage** machine (plan client-flow): menu, queued, splash, in
// match, rejoining, game over — with the login, the hub page fetches and
// their late answers, the rejoin retries and the stored choices. Pure: time
// comes in as `now`, everything it wants done goes out as commands; the
// adapter (`main.ts`) owns the socket, fetch, timers, storage and DOM.
import type { Auth, AuthResult } from "../net/auth";
import type { HistoryEntry, HistoryResult } from "../net/history";
import type { Profile, ProfileResult } from "../net/profile";
import type { AccountSummary, ClientMessage, Color } from "../net/protocol";
import { rejoinFailedText, sideName } from "../ui/text";
import { validateName } from "./name";
import { storedTimeControl, timeControlLabel } from "./timeControl";

export type Stage = "menu" | "queued" | "splash" | "inMatch" | "rejoining" | "gameOver";
export type Screen = "menu" | "profile" | "history" | "howto" | "settings" | "matchmaking" | "splash" | "rejoining" | null;
export type Half<T> = { state: "loading" } | { state: "ok"; value: T } | { state: "error"; text: string };
export type Page = "menu" | "profile" | "history";
export type HalfName = "stats" | "recent" | "profile" | "graph" | "list";
type Tally = { won: number; lost: number };

/** What the browser had stored, raw (D4); `auth` already parsed by the adapter (D23). */
export interface Stored {
  name: string | null;
  timeControl: string | null;
  auth: Auth | null;
  rejoinToken: string | null;
}

/** One hub fetch (D6): `half` decides where the answer goes, `what` which endpoint the adapter calls. */
export interface FetchRequest {
  page: Page;
  half: HalfName;
  what: "profile" | "history";
  limit?: number;
  token: string;
  seq: number;
}

export interface FlowView {
  stage: Stage;
  screen: Screen;
  account: AccountSummary | null;
  prefill: string;
  note: string;
  timeControl: string;
  login: { busy: boolean; error: string };
  home: { stats: Half<Profile>; recent: Half<HistoryEntry[]> };
  profile: { profile: Half<Profile>; graph: Half<HistoryEntry[]> };
  history: Half<HistoryEntry[]>;
  queuedAt: number | null;
  searching: string;
  splash: string;
  gameOver: { text: string; record: Tally } | null;
  /** Bumped on every menu entry that resets the name field (D20). */
  menuEntry: number;
}

export type FlowEvent =
  | { type: "boot" }
  | { type: "play"; name: string }
  | { type: "cancel" }
  | { type: "timeControl"; id: string }
  | { type: "auth"; kind: "login" | "signup"; username: string; password: string }
  | { type: "authAnswered"; result: AuthResult }
  | { type: "logout" }
  | { type: "openPage"; page: "menu" | "profile" | "history" | "howto" | "settings" }
  | { type: "answered"; request: FetchRequest; result: HistoryResult | ProfileResult }
  | { type: "playAgain" }
  | { type: "mainMenu" }
  | { type: "socketOpen" }
  | { type: "socketClosed"; inDuel: boolean; record: Tally }
  | { type: "authFailed" }
  | { type: "rejoinRejected" }
  | { type: "matchStarted"; side: Color; opponentName: string; rejoinToken: string; timeControl: string }
  | { type: "duelEntered" }
  | { type: "gameOver"; text: string; record: Tally }
  | { type: "timer"; id: TimerId };

export type TimerId = "splash" | "rejoin";
export type PersistKey = "name" | "timeControl" | "auth" | "rejoinToken";

export type Command =
  | { type: "send"; msg: ClientMessage }
  | { type: "reconnect" }
  | { type: "persist"; key: PersistKey; value: string | null }
  | { type: "startTimer"; id: TimerId; at: number }
  | { type: "cancelTimer"; id: TimerId }
  | { type: "fetch"; request: FetchRequest }
  | { type: "authenticate"; kind: "login" | "signup"; username: string; password: string }
  | { type: "logoutRequest"; token: string }
  | { type: "matchInfo"; name: string; control: string }
  | { type: "startBoardView"; side: Color }
  | { type: "resetGame" }
  | { type: "endMatch" };

const LOADING = { state: "loading" } as const;

export class ClientFlow {
  private stage: Stage = "menu";
  private screen: Screen = "menu";
  private auth: Auth | null;
  private name: string;
  private timeControl: string;
  private note = "";
  private menuEntry = 0;
  private rejoinToken: string | null;
  private socketOpen = false;
  private droppedAt = 0;
  /** A join waiting for the socket to open, and whether one was sent (D12). */
  private joinPending = false;
  private joinSent = false;
  private queuedAt: number | null = null;
  private login = { busy: false, error: "" };
  private side: Color = "white";
  private splash = "";
  private gameOver: FlowView["gameOver"] = null;
  /** Set by a match start while rejoining: the duel state has not arrived yet (D17c). */
  private rejoined = false;
  private home: FlowView["home"] = { stats: LOADING, recent: LOADING };
  private profile: FlowView["profile"] = { profile: LOADING, graph: LOADING };
  private history: FlowView["history"] = LOADING;
  private seq: { [p in Page]: number } = { menu: 0, profile: 0, history: 0 };
  private out: Command[] = [];

  constructor(stored: Stored, suggestName: () => string = () => `player-${Math.floor(Math.random() * 1000)}`) {
    const checked = stored.name === null ? null : validateName(stored.name);
    this.name = checked?.ok ? checked.name : suggestName();
    this.timeControl = storedTimeControl(stored.timeControl);
    this.auth = stored.auth;
    this.rejoinToken = stored.rejoinToken;
  }

  dispatch(event: FlowEvent, now: number): Command[] {
    this.out = [];
    switch (event.type) {
      case "boot":
        if (this.rejoinToken) this.enterRejoining(now);
        else this.enterMenu(true);
        break;
      case "socketOpen":
        this.socketOpen = true;
        if (this.stage === "rejoining" && this.rejoinToken) this.send({ type: "rejoin", token: this.rejoinToken });
        else if (this.joinPending) this.sendJoin();
        break;
      case "socketClosed":
        this.socketOpen = false;
        if (this.stage === "queued") {
          this.dropQueue();
          this.enterMenu(true, "Connection lost");
        } else if (this.stage === "splash" || this.stage === "inMatch") {
          if (event.inDuel || (this.stage === "splash" && this.rejoined)) {
            this.out.push({ type: "cancelTimer", id: "splash" });
            this.enterRejoining(now);
          } else {
            // The server drops a chess-phase seat whose socket died (D17).
            this.endMatch(CONNECTION_LOST, event.record);
            this.out.push({ type: "resetGame" });
          }
        }
        break;
      case "rejoinRejected":
        if (this.stage === "rejoining") this.rejoinFailed();
        break;
      case "play":
        if (this.stage !== "menu") break;
        if (!this.auth && !validateName(event.name).ok) break;
        if (!this.auth && event.name !== this.name) {
          this.name = event.name;
          this.persist("name", event.name);
        }
        this.queueUp(now);
        break;
      case "cancel":
        if (this.stage !== "queued") break;
        if (this.joinSent) this.send({ type: "leave_queue" });
        this.dropQueue();
        this.enterMenu(true);
        break;
      case "auth":
        if (this.stage !== "menu" || this.login.busy) break;
        this.login = { busy: true, error: "" };
        this.out.push({ type: "authenticate", kind: event.kind, username: event.username, password: event.password });
        break;
      case "authAnswered":
        // The exception to "menu events only in the menu" (D9, D19b).
        if (!event.result.ok) {
          this.login = { busy: false, error: event.result.error };
          break;
        }
        this.login = { busy: false, error: "" };
        this.setAuth(event.result.auth);
        if (this.stage === "menu") this.enterMenu(true);
        break;
      case "logout":
        if (this.stage !== "menu" || !this.auth) break;
        this.out.push({ type: "logoutRequest", token: this.auth.token });
        this.setAuth(null);
        this.enterMenu(true);
        break;
      case "authFailed":
        this.expired(false);
        break;
      case "openPage":
        if (this.stage === "menu") this.openPage(event.page);
        break;
      case "answered":
        this.answered(event.request, event.result);
        break;
      case "matchStarted":
        // From the menu too: a Cancel racing the pairing loses, the join was accepted (code review).
        if (this.stage === "queued" || this.stage === "rejoining" || this.stage === "menu") this.matchStarted(event, now);
        break;
      case "timer":
        if (event.id === "splash" && this.stage === "splash") this.boardView();
        if (event.id === "rejoin" && this.stage === "rejoining") this.retryRejoin(now);
        break;
      case "duelEntered":
        if (this.stage !== "splash") break;
        this.out.push({ type: "cancelTimer", id: "splash" });
        this.boardView();
        break;
      case "gameOver":
        if (this.stage !== "splash" && this.stage !== "inMatch" && this.stage !== "rejoining") break;
        if (this.stage === "splash") this.out.push({ type: "startBoardView", side: this.side });
        this.endMatch(event.text, event.record);
        this.out.push({ type: "endMatch" });
        break;
      case "playAgain":
        if (this.stage !== "gameOver") break;
        this.leaveGameOver();
        this.queueUp(now);
        break;
      case "mainMenu":
        if (this.stage !== "gameOver") break;
        this.leaveGameOver();
        this.enterMenu(true);
        break;
      case "timeControl":
        if (this.stage !== "menu" || event.id === this.timeControl) break;
        this.timeControl = event.id;
        this.persist("timeControl", event.id);
        break;
    }
    return this.out;
  }

  view(): FlowView {
    return {
      stage: this.stage,
      screen: this.screen,
      account: this.auth?.account ?? null,
      prefill: this.name,
      note: this.note,
      timeControl: this.timeControl,
      login: this.login,
      home: this.home,
      profile: this.profile,
      history: this.history,
      queuedAt: this.stage === "queued" ? this.queuedAt : null,
      searching: timeControlLabel(this.timeControl),
      splash: this.splash,
      gameOver: this.gameOver,
      menuEntry: this.menuEntry,
    };
  }

  // ---- steps ----

  private persist(key: PersistKey, value: string | null): void {
    this.out.push({ type: "persist", key, value });
  }

  /** Paired (D13): the splash stands for SPLASH_MS, then the board view. */
  private matchStarted(event: Extract<FlowEvent, { type: "matchStarted" }>, now: number): void {
    this.rejoined = this.stage === "rejoining";
    if (this.rejoined) this.out.push({ type: "cancelTimer", id: "rejoin" });
    this.dropQueue();
    this.rejoinToken = event.rejoinToken;
    this.persist("rejoinToken", event.rejoinToken);
    this.stage = "splash";
    this.screen = "splash";
    this.side = event.side;
    const control = timeControlLabel(event.timeControl);
    this.splash = `You are ${sideName(event.side)} vs ${event.opponentName} · ${control}`;
    this.out.push({ type: "startTimer", id: "splash", at: now + SPLASH_MS });
    this.out.push({ type: "matchInfo", name: this.auth ? this.auth.account.username : this.name, control });
  }

  /**
   * The rejoin clock (D16): past the window the rejoin failed; otherwise
   * reconnect a closed socket (an open one is waiting for its answer) and
   * tick again in a second.
   */
  private retryRejoin(now: number): void {
    if (now - this.droppedAt >= REJOIN_WINDOW_MS) return this.rejoinFailed();
    if (!this.socketOpen) this.out.push({ type: "reconnect" });
    this.out.push({ type: "startTimer", id: "rejoin", at: now + RETRY_EVERY_MS });
  }

  private rejoinFailed(): void {
    this.endMatch(rejoinFailedText(), { won: 0, lost: 0 });
    this.out.push({ type: "resetGame" });
  }

  private boardView(): void {
    this.stage = "inMatch";
    this.screen = null;
    this.out.push({ type: "startBoardView", side: this.side });
  }

  /** The match is over for us (D14, D16, D17): stop the timers, forget the rejoin token, show the result. */
  private endMatch(text: string, record: Tally): void {
    this.out.push({ type: "cancelTimer", id: "splash" }, { type: "cancelTimer", id: "rejoin" });
    this.rejoinToken = null;
    this.rejoined = false;
    this.persist("rejoinToken", null);
    this.stage = "gameOver";
    this.screen = null;
    this.gameOver = { text, record };
  }

  /** Off the game over screen: the one reset path (D15). */
  private leaveGameOver(): void {
    this.out.push({ type: "resetGame" });
    this.gameOver = null;
  }

  private setAuth(next: Auth | null): void {
    this.auth = next;
    this.persist("auth", next ? JSON.stringify(next) : null);
  }

  /**
   * The login expired (D7, D8): log out; when queued or on a page only an
   * account has (Home, Profile, History), leave the queue and show the guest
   * menu with the note; elsewhere the logout is all. `leave` = tell the
   * server to drop a join it accepted (not for its own `auth_failed`).
   */
  private expired(leave: boolean): void {
    this.setAuth(null);
    const accountPage = this.stage === "menu" && (this.screen === "menu" || this.screen === "profile" || this.screen === "history");
    if (this.stage === "queued") {
      if (leave && this.joinSent) this.send({ type: "leave_queue" });
      this.dropQueue();
    } else if (!accountPage) return;
    this.enterMenu(true, EXPIRED_NOTE);
  }

  private openPage(page: "menu" | "profile" | "history" | "howto" | "settings"): void {
    if (page === "menu") return this.enterMenu(false);
    if (page === "howto" || page === "settings") {
      this.screen = page;
      return;
    }
    if (!this.auth) return;
    this.screen = page;
    const token = this.auth.token;
    const seq = ++this.seq[page];
    if (page === "history") {
      this.history = LOADING;
      this.fetch({ page, half: "list", what: "history", token, seq });
    } else {
      this.profile = { profile: LOADING, graph: LOADING };
      this.fetch({ page, half: "profile", what: "profile", token, seq });
      this.fetch({ page, half: "graph", what: "history", limit: 50, token, seq });
    }
  }

  /**
   * A hub answer (D7): only the login that asked may act on it; it renders
   * only as its page's latest open while that page shows; a 401 logs out.
   */
  private answered(request: FetchRequest, result: HistoryResult | ProfileResult): void {
    if (!this.auth || request.token !== this.auth.token) return;
    const current = request.seq === this.seq[request.page] && this.stage === "menu" && this.screen === request.page;
    if (!result.ok && result.expired) {
      if (current) {
        this.setAuth(null);
        this.enterMenu(true, EXPIRED_NOTE);
      } else this.expired(true);
      return;
    }
    if (!current) return;
    const half = <T>(value: () => T): Half<T> => (result.ok ? { state: "ok", value: value() } : { state: "error", text: (result as { error: string }).error });
    const matches = () => (result as { matches: HistoryEntry[] }).matches;
    const profile = () => (result as { profile: Profile }).profile;
    switch (request.half) {
      case "stats":
        this.home = { ...this.home, stats: half(profile) };
        break;
      case "recent":
        this.home = { ...this.home, recent: half(matches) };
        break;
      case "profile":
        this.profile = { ...this.profile, profile: half(profile) };
        break;
      case "graph":
        this.profile = { ...this.profile, graph: half(matches) };
        break;
      case "list":
        this.history = half(matches);
        break;
    }
    if (result.ok && (request.half === "stats" || request.half === "profile")) this.cacheProfile(profile());
  }

  /** A fresh profile refreshes the cached summary when any of its four fields changed (D11). */
  private cacheProfile(p: Profile): void {
    const cached = this.auth!.account;
    const { username, matches_played, matches_won, rating } = p;
    const same =
      cached.username === username &&
      cached.matches_played === matches_played &&
      cached.matches_won === matches_won &&
      cached.rating === rating;
    if (!same) this.setAuth({ token: this.auth!.token, account: { username, matches_played, matches_won, rating } });
  }

  /** Queued: matchmaking shows; join now, or reconnect and join on open (D12). */
  private queueUp(now: number): void {
    this.stage = "queued";
    this.screen = "matchmaking";
    this.queuedAt = now;
    this.joinSent = false;
    this.joinPending = true;
    if (this.socketOpen) this.sendJoin();
    else this.out.push({ type: "reconnect" });
  }

  /** The login decides who we are at send time (D9, D12). */
  private sendJoin(): void {
    const time_control = this.timeControl;
    this.send(
      this.auth
        ? { type: "join", name: "", token: this.auth.token, time_control }
        : { type: "join", name: this.name, time_control },
    );
    this.joinPending = false;
    this.joinSent = true;
  }

  private dropQueue(): void {
    this.joinPending = false;
    this.joinSent = false;
  }

  private send(msg: ClientMessage): void {
    this.out.push({ type: "send", msg });
  }

  /** To the menu screen; `reset` = an entry that resets the name field (D20). Home fetches with an account (D10). */
  private enterMenu(reset: boolean, note = ""): void {
    this.stage = "menu";
    this.screen = "menu";
    this.note = note;
    if (reset) this.menuEntry++;
    if (this.auth) this.openHome();
  }

  private openHome(): void {
    const token = this.auth!.token;
    const seq = ++this.seq.menu;
    this.home = { stats: LOADING, recent: LOADING };
    this.fetch({ page: "menu", half: "stats", what: "profile", token, seq });
    this.fetch({ page: "menu", half: "recent", what: "history", limit: 5, token, seq });
  }

  private fetch(request: FetchRequest): void {
    this.out.push({ type: "fetch", request });
  }

  private enterRejoining(now: number): void {
    this.stage = "rejoining";
    this.screen = "rejoining";
    this.droppedAt = now;
    this.out.push({ type: "startTimer", id: "rejoin", at: now + RETRY_EVERY_MS });
  }
}

export const CONNECTION_LOST = "Connection lost — match lost";
export const EXPIRED_NOTE = "Login expired — play as guest";

/** How long a rejoin is worth trying: the server's grace period (D16). */
export const REJOIN_WINDOW_MS = 15_000;
const RETRY_EVERY_MS = 1_000;
/** How long the match-found splash stands (interface D4). */
const SPLASH_MS = 2_000;
