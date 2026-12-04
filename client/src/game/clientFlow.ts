// The **Client stage** machine (plan client-flow): menu, queued, splash, in
// match, rejoining, game over — with the login, the hub page fetches and
// their late answers, the rejoin retries and the stored choices. Pure: time
// comes in as `now`, everything it wants done goes out as commands; the
// adapter (`main.ts`) owns the socket, fetch, timers, storage and DOM.
import type { AccountActionResult } from "../net/account";
import type { Auth, AuthResult } from "../net/auth";
import type { HistoryEntry, HistoryResult, MatchDetail, MatchDetailResult } from "../net/history";
import type { Leaderboard, LeaderboardResult } from "../net/leaderboard";
import type { Profile, ProfileResult } from "../net/profile";
import type { InvitePreviewResult } from "../net/invites";
import type { AccountSummary, ClientMessage, Color, Difficulty, InviteRejectReason, PieceKind, PracticeMode } from "../net/protocol";

/** The bot levels, in the Ready card's order (plan bot D3). */
export const DIFFICULTIES: readonly Difficulty[] = ["easy", "normal", "hard"];
import type { PracticeStatsView } from "../ui/text";
import { PRACTICE_PIECES } from "./practice";
import { rejoinFailedText, sideName } from "../ui/text";
import { inviteLink } from "./inviteLink";
import { validateName } from "./name";
import { storedTimeControl, timeControlLabel } from "./timeControl";
import { tr } from "../i18n/i18n";

/** `practiceStarting` waits for `practice_started`; `practice` is in it (plan practice-range D5a). */
export type Stage = "menu" | "queued" | "splash" | "inMatch" | "rejoining" | "gameOver" | "practiceStarting" | "practice";
export type Screen = "menu" | "profile" | "history" | "leaderboard" | "howto" | "settings" | "practice" | "matchmaking" | "splash" | "rejoining" | null;
export type Half<T> = { state: "loading" } | { state: "ok"; value: T } | { state: "error"; text: string };
export type Page = "menu" | "profile" | "history" | "leaderboard";
export type HalfName = "stats" | "recent" | "profile" | "graph" | "list";
type Tally = { won: number; lost: number };

/** What the browser had stored, raw (D4); `auth` already parsed by the adapter (D23). */
export interface Stored {
  name: string | null;
  timeControl: string | null;
  auth: Auth | null;
  rejoinToken: string | null;
  /** The last practice choice (plan practice-range D13); absent = never chosen. */
  practicePiece?: string | null;
  practiceArena?: string | null;
  /** The last **Difficulty** chosen for a bot match (plan bot D9); absent = never chosen. */
  botDifficulty?: string | null;
}

/** One hub fetch (D6): `half` decides where the answer goes, `what` which endpoint the adapter calls. */
export type FetchRequest =
  | { page: Page; half: HalfName; what: "profile" | "history"; limit?: number; token: string; seq: number }
  /** One History match's duels (plan history-duels D4). */
  | { page: "history"; half: "detail"; what: "detail"; id: string; token: string; seq: number }
  /** The public **Leaderboard**: a guest's token is `null` (plan leaderboard D10). */
  | { page: "leaderboard"; half: "board"; what: "leaderboard"; token: string | null; seq: number };

/** An account settings action from the Profile page (plan account-settings D12). */
export type AccountAction =
  | { kind: "password"; current: string; next: string; repeat: string }
  | { kind: "logoutAll" }
  | { kind: "delete"; password: string };

/** The Profile page's account settings form: in flight, its error, or what it did (D12). */
export interface AccountForm {
  busy: boolean;
  error: string;
  done: string;
}

/** Why `action` is not sent, or null (D12): an empty password, then the new one's checks (D3). */
export function accountActionError(action: AccountAction): string | null {
  if (action.kind === "logoutAll") return null;
  if ((action.kind === "password" ? action.current : action.password) === "") return tr().account.enterPassword;
  if (action.kind === "delete") return null;
  if (action.next !== action.repeat) return tr().account.mismatch;
  const length = [...action.next].length;
  return length < 8 || length > 128 ? tr().net.passwordLength : null;
}

/**
 * The game over screen's **Rematch** controls (plan rematch D14): none, an
 * offer to make, or the open offer and who made it.
 */
export type RematchView = "unavailable" | "available" | { offeredBy: Color };

/** Which rematch buttons the game over screen shows for `side` (plan rematch D16). */
export type RematchControls = "none" | "offer" | "offered" | "answer";

export function rematchControls(rematch: RematchView, side: Color | undefined): RematchControls {
  if (rematch === "unavailable") return "none";
  if (rematch === "available") return "offer";
  return rematch.offeredBy === side ? "offered" : "answer";
}

/** The History match shown open and its detail (plan history-duels D8). */
export type OpenMatch = { id: string; detail: Half<MatchDetail> } | null;

export interface FlowView {
  stage: Stage;
  screen: Screen;
  account: AccountSummary | null;
  prefill: string;
  note: string;
  timeControl: string;
  botDifficulty: Difficulty;
  login: { busy: boolean; error: string };
  home: { stats: Half<Profile>; recent: Half<HistoryEntry[]> };
  profile: { profile: Half<Profile>; graph: Half<HistoryEntry[]> };
  history: Half<HistoryEntry[]>;
  historyOpen: OpenMatch;
  leaderboard: Half<Leaderboard>;
  accountForm: AccountForm;
  queuedAt: number | null;
  searching: string;
  splash: string;
  gameOver: { text: string; record: Tally; rematch: RematchView } | null;
  /** Bumped on every menu entry that resets the name field (D20). */
  menuEntry: number;
  /** The **Practice range** page and session (plan practice-range D5a, D13): `arena` null = Random. */
  practice: { piece: PieceKind; arena: string | null; stats: PracticeStatsView | null; mode: PracticeMode };
  /** A **Private match** being hosted (`code` null until the server sends it) or joined from a link (plan private-match D12). */
  invite: InviteView;
  /** When the server's **Restart grace** ends, while it restarts (plan server-restart D11); null otherwise. */
  restartEndsAt: number | null;
}

export type InviteView = { mode: "host"; code: string | null } | { mode: "join"; code: string; preview: InvitePreview } | null;

/** The **Invite preview** of a join-mode invite (plan invite-preview D5). */
export type InvitePreview = { state: "loading" } | { state: "ok"; host: string; timeControl: string } | { state: "none" };

export type FlowEvent =
  | { type: "boot" }
  | { type: "play"; name: string }
  | { type: "cancel" }
  | { type: "timeControl"; id: string }
  | { type: "auth"; kind: "login" | "signup"; username: string; password: string }
  | { type: "authAnswered"; result: AuthResult }
  | { type: "logout" }
  | { type: "openPage"; page: "menu" | "profile" | "history" | "leaderboard" | "howto" | "settings" | "practice" }
  /** Plan practice-range D5a, D11. */
  | { type: "startPractice"; name: string; piece: PieceKind; arena: string | null }
  | { type: "practiceStarted" }
  | ({ type: "practiceStats" } & PracticeStatsView)
  | { type: "practiceEnded" }
  | { type: "leavePractice" }
  | { type: "togglePracticeMode" }
  /** A server `error` (plan practice-range D5a: a refused start). */
  | { type: "serverError"; message: string }
  | { type: "answered"; request: FetchRequest; result: HubResult }
  | { type: "toggleMatch"; id: string }
  | { type: "accountAction"; action: AccountAction }
  | { type: "accountAnswered"; token: string; kind: AccountAction["kind"]; result: AccountActionResult }
  | { type: "playAgain" }
  /** Play vs bot on the Ready card (plan bot D9). */
  | { type: "playBot"; name: string }
  | { type: "botDifficulty"; level: Difficulty }
  | { type: "mainMenu" }
  | { type: "offerRematch" }
  | { type: "acceptRematch" }
  | { type: "declineRematch" }
  /** The server's rematch notices (plan rematch D12). */
  | { type: "rematchAvailable" }
  | { type: "rematchOffered"; by: Color }
  | { type: "rematchClosed" }
  | { type: "socketOpen" }
  | { type: "socketClosed" }
  /** A **Server restart** began (plan server-restart D11). */
  | { type: "serverRestarting"; endsInMs: number }
  | { type: "authFailed" }
  | { type: "rejoinRejected" }
  | { type: "matchStarted"; side: Color; opponentName: string; rejoinToken: string; timeControl: string }
  | { type: "duelEntered" }
  | { type: "gameOver"; text: string; record: Tally }
  | { type: "timer"; id: TimerId }
  /** Plan private-match D12: hosting. */
  | { type: "createInvite"; name: string }
  | { type: "inviteCreated"; code: string }
  | { type: "inviteExpired" }
  | { type: "copyLink"; origin: string }
  /** Plan private-match D5, D12: joining from a link. */
  | { type: "inviteLink"; code: string }
  | { type: "joinInvite"; name: string }
  | { type: "dismissInvite" }
  | { type: "inviteRejected"; reason: InviteRejectReason }
  /** The lookup's answer (plan invite-preview D4). */
  | { type: "invitePreviewed"; code: string; result: InvitePreviewResult };

export type TimerId = "splash" | "rejoin";
export type PersistKey = "name" | "timeControl" | "auth" | "rejoinToken" | "practicePiece" | "practiceArena" | "botDifficulty";

export type Command =
  | { type: "send"; msg: ClientMessage }
  | { type: "reconnect" }
  | { type: "persist"; key: PersistKey; value: string | null }
  | { type: "startTimer"; id: TimerId; at: number }
  | { type: "cancelTimer"; id: TimerId }
  | { type: "fetch"; request: FetchRequest }
  | { type: "account"; token: string; action: AccountAction }
  | { type: "authenticate"; kind: "login" | "signup"; username: string; password: string }
  | { type: "logoutRequest"; token: string }
  | { type: "matchInfo"; name: string; control: string }
  | { type: "startBoardView"; side: Color }
  | { type: "resetGame" }
  /** A rematch starts (plan rematch D15): resetGame's HUD, scene and board-input cleanup, but the match's state stays. */
  | { type: "resetView" }
  | { type: "endMatch" }
  /** Look up an invite's preview (plan invite-preview D4). */
  | { type: "previewInvite"; code: string }
  /** Put `text` on the clipboard (plan private-match D12). */
  | { type: "copy"; text: string };

const LOADING = { state: "loading" } as const;
type HubResult = HistoryResult | ProfileResult | MatchDetailResult | LeaderboardResult;
const IDLE_FORM: AccountForm = { busy: false, error: "", done: "" };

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
  /** The **Restart grace**'s end while the server restarts; cleared by the next socket open (plan server-restart D11). */
  private restartEndsAt: number | null = null;
  private droppedAt = 0;
  /** A join waiting for the socket to open, and whether one was sent (D12). */
  private joinPending = false;
  private joinSent = false;
  private queuedAt: number | null = null;
  /** What the pending first message is: the queue, or hosting an invite (plan private-match D12). */
  private start: "join" | "create" | "joinInvite" | "practice" | "bot" = "join";
  private botDifficulty: Difficulty;
  private practice: FlowView["practice"] = { piece: "pawn", arena: null, stats: null, mode: "static" };
  private invite: InviteView = null;
  private login = { busy: false, error: "" };
  private side: Color = "white";
  private splash = "";
  private gameOver: FlowView["gameOver"] = null;
  /** A rematch offer, accept or decline was sent and the server has not answered yet (D14). */
  private rematchBusy = false;
  private home: FlowView["home"] = { stats: LOADING, recent: LOADING };
  private profile: FlowView["profile"] = { profile: LOADING, graph: LOADING };
  private history: FlowView["history"] = LOADING;
  private seq: { [p in Page]: number } = { menu: 0, profile: 0, history: 0, leaderboard: 0 };
  /** History's match details this page visit: only in-flight (`loading`) and `ok` ones (plan history-duels D4a). */
  private details = new Map<string, Half<MatchDetail>>();
  private openId: string | null = null;
  private openError: Half<MatchDetail> | null = null;
  private historyOpen: OpenMatch = null;
  private leaderboard: FlowView["leaderboard"] = LOADING;
  private accountForm: AccountForm = IDLE_FORM;
  private out: Command[] = [];

  constructor(stored: Stored, suggestName: () => string = () => `player-${Math.floor(Math.random() * 1000)}`) {
    const checked = stored.name === null ? null : validateName(stored.name);
    this.name = checked?.ok ? checked.name : suggestName();
    this.timeControl = storedTimeControl(stored.timeControl);
    this.auth = stored.auth;
    this.rejoinToken = stored.rejoinToken;
    const piece = PRACTICE_PIECES.find((p) => p === stored.practicePiece);
    this.practice = { ...this.practice, piece: piece ?? "pawn", arena: stored.practiceArena || null };
    this.botDifficulty = DIFFICULTIES.find((d) => d === stored.botDifficulty) ?? "normal";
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
        this.restartEndsAt = null;
        if (this.stage === "rejoining" && this.rejoinToken) this.send({ type: "rejoin", token: this.rejoinToken });
        else if (this.joinPending) this.sendJoin();
        break;
      case "socketClosed":
        this.socketOpen = false;
        if (this.stage === "practiceStarting" || this.stage === "practice") {
          // No rejoin into a practice (plan practice-range D6).
          this.dropQueue();
          this.endPractice(tr().flow.connectionLost);
          this.out.push({ type: "resetGame" });
        } else if (this.stage === "queued") {
          this.dropQueue();
          this.invite = null;
          this.enterMenu(true, tr().flow.connectionLost);
        } else if (this.stage === "splash" || this.stage === "inMatch") {
          // The server keeps the seat in either phase (plan reconnect D6, D15).
          this.out.push({ type: "cancelTimer", id: "splash" });
          this.enterRejoining(now);
        } else if (this.stage === "gameOver") {
          // No rejoin into a finished match (plan rematch D4).
          this.setRematch("unavailable");
        }
        break;
      case "rejoinRejected":
        if (this.stage === "rejoining") this.rejoinFailed();
        break;
      case "serverRestarting":
        this.restartEndsAt = now + event.endsInMs;
        if (this.stage === "queued") {
          // The server took us out of the queue or closed our invite (D6).
          this.dropQueue();
          this.invite = null;
          this.enterMenu(true, tr().flow.restarting);
        } else if (this.stage === "menu") {
          this.note = tr().flow.restarting;
        }
        break;
      case "play":
        if (this.refusedForRestart()) break;
        // Join mode hides Play (plan private-match D5).
        if (this.invite?.mode === "join" || !this.takeName(event.name)) break;
        this.start = "join";
        this.queueUp(now);
        break;
      case "playBot":
        if (this.refusedForRestart()) break;
        if (this.invite?.mode === "join" || !this.takeName(event.name)) break;
        this.start = "bot";
        this.queueUp(now);
        break;
      case "botDifficulty":
        if (this.stage !== "menu" || event.level === this.botDifficulty) break;
        this.botDifficulty = event.level;
        this.persist("botDifficulty", event.level);
        break;
      case "createInvite":
        if (this.refusedForRestart()) break;
        if (this.invite?.mode === "join" || !this.takeName(event.name)) break;
        this.start = "create";
        this.invite = { mode: "host", code: null };
        this.queueUp(now);
        break;
      case "inviteCreated":
        if (this.stage === "queued" && this.invite?.mode === "host") this.invite = { mode: "host", code: event.code };
        break;
      case "inviteExpired":
        if (this.stage !== "queued" || this.invite?.mode !== "host") break;
        this.dropQueue();
        this.invite = null;
        this.enterMenu(true, tr().flow.inviteExpired);
        break;
      case "copyLink":
        if (this.invite?.mode === "host" && this.invite.code) this.out.push({ type: "copy", text: inviteLink(event.origin, this.invite.code) });
        break;
      case "inviteLink":
        // After boot: from the menu, or kept through a rejoin (D13).
        if (this.stage !== "menu" && this.stage !== "rejoining") break;
        this.invite = { mode: "join", code: event.code, preview: { state: "loading" } };
        this.out.push({ type: "previewInvite", code: event.code });
        break;
      case "invitePreviewed":
        this.invitePreviewed(event.code, event.result);
        break;
      case "joinInvite":
        if (this.refusedForRestart()) break;
        if (this.invite?.mode !== "join" || !this.takeName(event.name)) break;
        this.start = "joinInvite";
        this.queueUp(now);
        break;
      case "dismissInvite":
        if (this.stage === "menu" && this.invite?.mode === "join") this.invite = null;
        break;
      case "inviteRejected":
        if (this.stage !== "queued" || this.invite?.mode !== "join") break;
        this.dropQueue();
        this.invite = null;
        this.enterMenu(true, event.reason === "own_invite" ? tr().flow.ownInvite : tr().flow.inviteGone);
        break;
      case "cancel":
        // A join from a link has no Cancel: the server answers at once (D12).
        if (this.stage !== "queued" || this.invite?.mode === "join") break;
        if (this.joinSent) this.send({ type: "leave_queue" });
        this.dropQueue();
        this.invite = null;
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
        if (this.stage === "practiceStarting") {
          this.dropQueue();
          this.setAuth(null);
          this.endPractice(tr().account.expired);
          break;
        }
        this.expired(false);
        break;
      case "startPractice":
        if (this.refusedForRestart()) break;
        if (this.screen !== "practice" || !this.takeName(event.name)) break;
        this.practice = { ...this.practice, piece: event.piece, arena: event.arena, stats: null, mode: "static" };
        this.persist("practicePiece", event.piece);
        this.persist("practiceArena", event.arena);
        this.start = "practice";
        this.joinSent = false;
        this.joinPending = true;
        this.stage = "practiceStarting";
        if (this.socketOpen) this.sendJoin();
        else this.out.push({ type: "reconnect" });
        break;
      case "practiceStarted":
        if (this.stage !== "practiceStarting") break;
        this.stage = "practice";
        this.screen = null;
        break;
      case "practiceStats":
        if (this.stage !== "practice") break;
        this.practice = { ...this.practice, stats: { shots: event.shots, hits: event.hits, lastTtkMs: event.lastTtkMs, bestTtkMs: event.bestTtkMs } };
        break;
      case "leavePractice":
        if (this.stage === "practice") this.send({ type: "leave_practice" });
        break;
      case "practiceEnded":
        if (this.stage === "practice" || this.stage === "practiceStarting") this.endPractice("");
        break;
      case "togglePracticeMode": {
        if (this.stage !== "practice") break;
        const mode = this.practice.mode === "static" ? "strafe" : "static";
        this.practice = { ...this.practice, mode };
        this.send({ type: "set_practice_mode", mode });
        break;
      }
      case "serverError":
        if (this.stage !== "practiceStarting") break;
        this.dropQueue();
        this.endPractice(tr().flow.practiceFailed);
        break;
      case "openPage":
        if (this.stage === "menu") this.openPage(event.page);
        break;
      case "answered":
        this.answered(event.request, event.result);
        break;
      case "toggleMatch":
        this.toggleMatch(event.id);
        break;
      case "accountAction":
        this.accountAction(event.action);
        break;
      case "accountAnswered":
        this.accountAnswered(event.token, event.kind, event.result);
        break;
      case "matchStarted":
        // From the menu too: a Cancel racing the pairing loses, the join was accepted (code review).
        if (this.stage === "queued" || this.stage === "rejoining" || this.stage === "menu") {
          this.invite = null;
          this.matchStarted(event, now);
        } else if (this.stage === "gameOver") {
          // An accepted rematch (plan rematch D15): the view resets, the match's state does not.
          this.out.push({ type: "resetView" });
          this.gameOver = null;
          this.rematchBusy = false;
          this.matchStarted(event, now);
        }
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
        // Withdraws an offer and closes the pairing for both (plan rematch D8).
        if (this.gameOver!.rematch !== "unavailable") this.send({ type: "leave_rematch" });
        this.leaveGameOver();
        this.enterMenu(true);
        break;
      case "offerRematch":
        if (this.gameOver?.rematch === "available") this.rematchSend({ type: "offer_rematch" });
        break;
      case "acceptRematch":
      case "declineRematch":
        if (this.stage !== "gameOver" || !this.theirOffer()) break;
        this.rematchSend({ type: event.type === "acceptRematch" ? "accept_rematch" : "decline_rematch" });
        break;
      case "rematchAvailable":
        this.setRematch("available");
        break;
      case "rematchOffered":
        if (this.gameOver?.rematch !== "unavailable") this.setRematch({ offeredBy: event.by });
        break;
      case "rematchClosed":
        this.setRematch("unavailable");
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
      invite: this.invite,
      practice: this.practice,
      screen: this.screen,
      account: this.auth?.account ?? null,
      prefill: this.name,
      note: this.note,
      restartEndsAt: this.restartEndsAt,
      timeControl: this.timeControl,
      botDifficulty: this.botDifficulty,
      login: this.login,
      home: this.home,
      profile: this.profile,
      history: this.history,
      historyOpen: this.historyOpen,
      leaderboard: this.leaderboard,
      accountForm: this.accountForm,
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
    if (this.stage === "rejoining") this.out.push({ type: "cancelTimer", id: "rejoin" });
    this.dropQueue();
    this.rejoinToken = event.rejoinToken;
    this.persist("rejoinToken", event.rejoinToken);
    this.stage = "splash";
    this.screen = "splash";
    this.side = event.side;
    const control = timeControlLabel(event.timeControl);
    this.splash = tr().flow.splash(sideName(event.side), event.opponentName, control);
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
    this.persist("rejoinToken", null);
    this.stage = "gameOver";
    this.screen = null;
    this.gameOver = { text, record, rematch: "unavailable" };
    this.rematchBusy = false;
  }

  /** Off the game over screen: the one reset path (D15). */
  private leaveGameOver(): void {
    this.out.push({ type: "resetGame" });
    this.gameOver = null;
    this.rematchBusy = false;
  }

  /** The game over screen's rematch state, as a new object so the adapter redraws it (plan rematch D14); a server notice answers any send in flight. */
  private setRematch(rematch: RematchView): void {
    if (this.stage !== "gameOver" || !this.gameOver) return;
    this.rematchBusy = false;
    this.gameOver = { ...this.gameOver, rematch };
  }

  /** The opponent's rematch offer is open. */
  private theirOffer(): boolean {
    const r = this.gameOver?.rematch;
    return typeof r === "object" && r.offeredBy !== this.side;
  }

  /** One rematch message until the server's next notice (D14): double clicks send once. */
  private rematchSend(msg: ClientMessage): void {
    if (this.stage !== "gameOver" || this.rematchBusy) return;
    this.rematchBusy = true;
    this.send(msg);
  }

  private setAuth(next: Auth | null): void {
    if (next?.token !== this.auth?.token) this.closeMatches();
    this.auth = next;
    this.persist("auth", next ? JSON.stringify(next) : null);
  }

  /**
   * The login expired (D7, D8): log out; when queued or on a page only an
   * account has (Home, Profile, History), leave the queue and show the guest
   * menu with the note; elsewhere the logout is all. `leave` = tell the
   * server to drop a join it accepted (not for its own `auth_failed`).
   */
  private expired(leave: boolean, note = tr().account.expired): void {
    this.setAuth(null);
    // The Leaderboard shows the login's own row, so it counts too (plan leaderboard D6).
    const accountPage =
      this.stage === "menu" && (this.screen === "menu" || this.screen === "profile" || this.screen === "history" || this.screen === "leaderboard");
    if (this.stage === "queued") {
      if (leave && this.joinSent) this.send({ type: "leave_queue" });
      this.dropQueue();
      // A hosted invite goes with the queue (plan private-match D12).
      if (this.invite?.mode === "host") this.invite = null;
    } else if (!accountPage) return;
    this.enterMenu(true, note);
  }

  private openPage(page: "menu" | "profile" | "history" | "leaderboard" | "howto" | "settings" | "practice"): void {
    if (page === "menu") return this.enterMenu(false);
    if (page === "howto" || page === "settings" || page === "practice") {
      this.screen = page;
      return;
    }
    // Public: guests too, as the login or a guest (plan leaderboard D6, D10).
    if (page === "leaderboard") {
      this.screen = page;
      this.leaderboard = LOADING;
      const request: FetchRequest = { page, half: "board", what: "leaderboard", token: this.auth?.token ?? null, seq: ++this.seq.leaderboard };
      this.out.push({ type: "fetch", request });
      return;
    }
    if (!this.auth) return;
    this.screen = page;
    const token = this.auth.token;
    const seq = ++this.seq[page];
    if (page === "history") {
      this.history = LOADING;
      this.closeMatches();
      this.fetch({ page, half: "list", what: "history", token, seq });
    } else {
      this.profile = { profile: LOADING, graph: LOADING };
      this.accountForm = IDLE_FORM;
      this.fetch({ page, half: "profile", what: "profile", token, seq });
      this.fetch({ page, half: "graph", what: "history", limit: 50, token, seq });
    }
  }

  /**
   * A hub answer (D7): only the login that asked may act on it; it renders
   * only as its page's latest open while that page shows; a 401 logs out.
   */
  private answered(request: FetchRequest, result: HubResult): void {
    // Only the login (or the guest, `null`) that asked may act on it.
    if (request.token !== (this.auth?.token ?? null)) return;
    const current = request.seq === this.seq[request.page] && this.stage === "menu" && this.screen === request.page;
    if (request.half === "board") {
      if (!current) return;
      if ("board" in result) this.leaderboard = { state: "ok", value: result.board };
      else if ("error" in result) this.leaderboard = { state: "error", text: result.error };
      return;
    }
    if (!result.ok && "expired" in result && result.expired) {
      if (current) {
        this.setAuth(null);
        this.enterMenu(true, tr().account.expired);
      } else this.expired(true);
      return;
    }
    if (!current) return;
    if (request.half === "detail") return this.detailAnswered(request.id, result as MatchDetailResult);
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

  /** An account settings action (D12): checked here, else sent. */
  private accountAction(action: AccountAction): void {
    if (!this.auth || this.stage !== "menu" || this.screen !== "profile" || this.accountForm.busy) return;
    const error = accountActionError(action);
    if (error !== null) {
      this.accountForm = { busy: false, error, done: "" };
      return;
    }
    this.accountForm = { busy: true, error: "", done: "" };
    this.out.push({ type: "account", token: this.auth.token, action });
  }

  /** Only the login that asked may act on an answer (D12). */
  private accountAnswered(token: string, kind: AccountAction["kind"], result: AccountActionResult): void {
    if (!this.auth || token !== this.auth.token) return;
    if (!result.ok) {
      if (result.expired) return this.expired(true);
      this.accountForm = { busy: false, error: result.error, done: "" };
      return;
    }
    if (kind === "password") this.accountForm = { busy: false, error: "", done: tr().account.changed };
    // Every token is gone: logged out like an expired login, with its own note (D5, D6).
    else this.expired(true, kind === "delete" ? tr().account.deleted : tr().account.loggedOutAll);
  }

  /**
   * Open or close one History match (plan history-duels D4a): only a match of
   * the loaded list, on History; a match with no detail cached or in flight
   * is fetched.
   */
  private toggleMatch(id: string): void {
    if (!this.auth || this.stage !== "menu" || this.screen !== "history") return;
    if (this.history.state !== "ok" || !this.history.value.some((m) => m.id === id)) return;
    this.openError = null;
    if (this.openId === id) {
      this.openId = null;
      return this.refreshOpen();
    }
    this.openId = id;
    if (!this.details.has(id)) {
      this.details.set(id, LOADING);
      const request: FetchRequest = { page: "history", half: "detail", what: "detail", id, token: this.auth.token, seq: this.seq.history };
      this.out.push({ type: "fetch", request });
    }
    this.refreshOpen();
  }

  /** A current detail answer: cached when ok; an error shows only on its open match and is not kept (D4a, D5). */
  private detailAnswered(id: string, result: MatchDetailResult): void {
    if (result.ok) this.details.set(id, { state: "ok", value: result.detail });
    else {
      this.details.delete(id);
      if (this.openId === id) this.openError = { state: "error", text: (result as { error: string }).error };
    }
    this.refreshOpen();
  }

  /** A new History visit or login forgets every match detail (plan history-duels D4a). */
  private closeMatches(): void {
    this.details.clear();
    this.openId = null;
    this.openError = null;
    this.historyOpen = null;
  }

  /** The view's open match, a new object only when what it shows changed (D8). */
  private refreshOpen(): void {
    const detail = this.openId === null ? null : (this.openError ?? this.details.get(this.openId) ?? LOADING);
    const open = this.historyOpen;
    if (detail === null) this.historyOpen = null;
    else if (!open || open.id !== this.openId || open.detail !== detail) this.historyOpen = { id: this.openId!, detail };
  }

  /** A fresh profile refreshes the cached summary when any of its fields changed (D11, plan glicko-ratings D6). */
  private cacheProfile(p: Profile): void {
    const cached = this.auth!.account;
    const { username, matches_played, matches_won, rating, provisional } = p;
    const same =
      cached.username === username &&
      cached.matches_played === matches_played &&
      cached.matches_won === matches_won &&
      cached.rating === rating &&
      cached.provisional === provisional;
    if (!same) this.setAuth({ token: this.auth!.token, account: { username, matches_played, matches_won, rating, provisional } });
  }

  /** A preview answer for the join-mode invite `code` (plan invite-preview D6, D7). */
  private invitePreviewed(code: string, result: InvitePreviewResult): void {
    if (this.invite?.mode !== "join" || this.invite.code !== code) return;
    if (result.ok) {
      this.invite = { ...this.invite, preview: { state: "ok", host: result.preview.host, timeControl: result.preview.timeControl } };
    } else if (!result.gone) {
      this.invite = { ...this.invite, preview: { state: "none" } };
    } else if (this.stage === "menu") {
      this.invite = null;
      this.note = tr().flow.inviteGone;
    } else if (this.stage !== "queued") {
      // Rejoining or on its game over text (plan private-match D13): no join mode to come back to.
      this.invite = null;
    }
  }

  /** A menu start (Play, Create private match) with this name: `false` if it must not run (D12, plan private-match). */
  private takeName(name: string): boolean {
    if (this.stage !== "menu") return false;
    if (!this.auth && !validateName(name).ok) return false;
    if (!this.auth && name !== this.name) {
      this.name = name;
      this.persist("name", name);
    }
    return true;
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

  /** Back on the Practice page, the session's stats gone (plan practice-range D5a). */
  private endPractice(note: string): void {
    this.stage = "menu";
    this.screen = "practice";
    this.note = note;
    this.practice = { ...this.practice, stats: null, mode: "static" };
  }

  /** The login decides who we are at send time (D9, D12). */
  private sendJoin(): void {
    if (this.start === "practice") {
      const { piece, arena } = this.practice;
      this.send(this.auth ? { type: "start_practice", name: "", token: this.auth.token, piece, arena } : { type: "start_practice", name: this.name, piece, arena });
      this.joinPending = false;
      this.joinSent = true;
      return;
    }
    if (this.start === "joinInvite" && this.invite?.mode === "join") {
      const code = this.invite.code;
      this.send(this.auth ? { type: "join_invite", name: "", token: this.auth.token, code } : { type: "join_invite", name: this.name, code });
      this.joinPending = false;
      this.joinSent = true;
      return;
    }
    const time_control = this.timeControl;
    if (this.start === "bot") {
      const difficulty = this.botDifficulty;
      this.send(
        this.auth
          ? { type: "play_bot", name: "", token: this.auth.token, time_control, difficulty }
          : { type: "play_bot", name: this.name, time_control, difficulty },
      );
      this.joinPending = false;
      this.joinSent = true;
      return;
    }
    const type = this.start === "create" ? "create_invite" : "join";
    this.send(
      this.auth
        ? { type, name: "", token: this.auth.token, time_control }
        : { type, name: this.name, time_control },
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
  /** Nothing new starts while the server restarts: say so instead (D11). */
  private refusedForRestart(): boolean {
    if (this.restartEndsAt === null) return false;
    this.note = tr().flow.restarting;
    return true;
  }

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


/**
 * How long a rejoin is worth trying: the server's away budget (D16; plan
 * reconnect D9). Per drop, while the server's budget is per match: after a
 * second drop the server may refuse sooner, and its `rejoin_rejected` ends it.
 */
export const REJOIN_WINDOW_MS = 60_000;
const RETRY_EVERY_MS = 1_000;
/** How long the match-found splash stands (interface D4). */
const SPLASH_MS = 2_000;
