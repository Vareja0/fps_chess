// Entry point: the adapter between the browser and `ClientMatch`. It wires
// network, input, the duel's `FirstPerson` state, scene and HUD, applies the
// match's effects and draws its view each frame.
import { Connection } from "./net/connection";
import { installErrorReporting } from "./net/errorReport";
import { type Color, type EntityState, type ChessMove, type Square } from "./net/protocol";
import { Controls } from "./input/controls";
import { restartBannerText } from "./game/restartBanner";
import { ClientMatch, type Effect } from "./game/clientMatch";
import { advance } from "./game/fixedStep";
import { abilityFromWire, frameFor } from "./game/movement";
import { FirstPerson, impactTiming } from "./game/firstPerson";
import { ARENA_POOL, loadArena, prefetchArenas } from "./assets/arenas";
import { diffMoves } from "./game/boardDiff";
import { kingSquare } from "./game/board";
import {
  choosePromotion,
  click,
  escape,
  stateChanged,
  targets,
  type PromotionChoice,
  type Selection,
  type StateKey,
} from "./game/selection";
import { GameScene } from "./render/scene";
import { pieceColor } from "./render/meshes";
import { applyUiVars, themeById } from "./render/theme";
import { Hud } from "./ui/hud";
import { Menu } from "./ui/menu";
import { howToPlayControls, overlayText, practiceStatsText, traitHud, type DrawButtons, type KeyLabels } from "./ui/text";
import { loadSettings, serializeSettings, SETTINGS_KEY, type Settings } from "./game/settings";
import { keyStorage } from "./game/keyStorage";
import { AudioEngine } from "./audio/engine";
import { SoundDirector } from "./audio/director";
import {
  ClientFlow,
  type Command,
  type FetchRequest,
  type FlowEvent,
  type FlowView,
  type PersistKey,
  type TimerId,
  rematchControls,
} from "./game/clientFlow";
import { readInvite } from "./game/inviteLink";
import { previewInvite } from "./net/invites";
import { authenticate, logout, parseAuth, type Auth } from "./net/auth";
import { fetchHistory, fetchMatchDetail } from "./net/history";
import { ConnectionMeter } from "./game/connectionMeter";
import { changePassword, deleteAccount, logoutAll } from "./net/account";
import { fetchLeaderboard } from "./net/leaderboard";
import { ACTIONS, keyLabel, traitChipLabel } from "./game/keyBindings";
import { fetchProfile } from "./net/profile";
import { detectLanguage, language, setLanguage, tr } from "./i18n/i18n";
import { applyStatic } from "./i18n/static";
import { e2eEnabled, type FpsE2EHook } from "./game/e2e";

// Uncaught errors reach the server as client error reports (plan observability D5).
installErrorReporting(window);

const container = document.getElementById("app")!;
// The end-to-end test's read-only hook (plan e2e-smoke D1), installed before the renderer so a page without WebGL
// still reports it; `scene` and `match` are read only when called, after they exist.
if (e2eEnabled(location.search)) {
  const hook: FpsE2EHook = {
    webgl: () => document.createElement("canvas").getContext("webgl2") !== null,
    squarePoint: (square) => scene.screenPoint(square),
    side: () => match.mySide ?? null,
    inDuel: () => match.myId !== undefined,
  };
  (window as unknown as { fpsE2E: FpsE2EHook }).fpsE2E = hook;
}
const scene = new GameScene(container);
const controls = new Controls(scene.renderer.domElement);
const hud = new Hud();
const conn = new Connection();
/**
 * The current duel's own-player state (plan first-person): set by `enterDuel`, dropped when the duel ends or the game
 * resets. "In a duel" is still `match.myId !== undefined` (a dropped socket clears it; this object waits for the rejoin).
 */
let duel: FirstPerson | null = null;
/** The match as this client sees it (pure; tested in clientMatch.test.ts). */
const match = new ClientMatch();

// ---- board-view input (plan D3, D14, D15) ----
/** Latest chess-relevant state; null outside a match. */
let current: (StateKey & { legalMoves: ChessMove[]; check: Color | null }) | null = null;
let sel: Selection = null;
/** A proposed move awaits the server's answer (D14). */
let pending = false;
/** Open promotion choice, shown in the promotion panel. */
let promo: PromotionChoice | null = null;

function refreshHighlights(): void {
  if (!current) {
    scene.setHighlights({ check: null, selected: null, lastMove: null, targets: [] });
    return;
  }
  const last = current.last_move;
  scene.setHighlights({
    check: current.check ? kingSquare(current.board, current.check) : null,
    selected: sel?.from ?? null,
    lastMove: last ? [last.from, last.to] : null,
    targets: targets(sel, current.legalMoves),
  });
}

function clearSelection(): void {
  sel = null;
  closePromotion();
  refreshHighlights();
}

function closePromotion(): void {
  promo = null;
  hud.hidePromotion();
}

function propose(move: ChessMove): void {
  conn.send({ type: "propose_move", move });
  pending = true;
  sel = null;
  refreshHighlights();
}

function onBoardClick(square: Square | null): void {
  const mySide = match.mySide;
  if (!current || !mySide || match.myId !== undefined || promo) return;
  const result = click(sel, square, {
    mySide,
    myTurn: current.phase.type === "chess" && current.side_to_move === mySide,
    pending,
    board: current.board,
    legalMoves: current.legalMoves,
  });
  sel = result.sel;
  if (result.propose) propose(result.propose);
  if (result.promotion) {
    const choice = result.promotion;
    promo = choice;
    hud.showPromotion(
      choice.options,
      (kind) => {
        promo = null;
        propose(choosePromotion(choice, kind));
      },
      () => (promo = null), // keep the pawn selected
    );
  }
  refreshHighlights();
}

// A click is a press and release of the primary button that moved < 4 px;
// anything more is an orbit drag (D16).
let downAt: { x: number; y: number } | null = null;
scene.renderer.domElement.addEventListener("pointerdown", (e) => {
  downAt = e.button === 0 ? { x: e.clientX, y: e.clientY } : null;
});
scene.renderer.domElement.addEventListener("pointerup", (e) => {
  if (e.button !== 0 || !downAt) return;
  const moved = Math.hypot(e.clientX - downAt.x, e.clientY - downAt.y);
  downAt = null;
  if (moved < 4) onBoardClick(scene.pick(e.clientX, e.clientY));
});
addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || match.myId !== undefined) return;
  if (promo) closePromotion(); // cancel the panel, keep the selection
  else sel = escape(sel);
  refreshHighlights();
});
// The practice dummy's mode: M, only in a practice with the pointer locked (plan practice-range D2, D5).
addEventListener("keydown", (e) => {
  if (e.code !== "KeyM" || e.repeat || !controls.locked || flow.view().stage !== "practice") return;
  // A duel key rebound to M keeps its duel meaning (plan key-bindings #66).
  if (Object.values(settings.bindings).includes("KeyM")) return;
  dispatch({ type: "togglePracticeMode" });
});
// Debug stats are hidden by default; F3 toggles them (plan hud, D10).
addEventListener("keydown", (e) => {
  if (e.key !== "F3") return;
  const target = e.target as HTMLElement | null;
  if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) return;
  e.preventDefault();
  hud.toggleStats();
});
let serverTick = 0;
let rttMs = 0;
/** The **Connection indicator**'s reading (plan connection-indicator D10); reset on entering a match. */
const meter = new ConnectionMeter();
let wasShown = false;

hud.onOverlayClick(() => controls.lock());
/** The click-to-play overlay is only for first person (duels). */
const updateOverlay = () => hud.setLocked(controls.locked || match.myId === undefined);
document.addEventListener("pointerlockchange", updateOverlay);
updateOverlay();
hud.setCrosshair(false);

// ---- sound (plan game-audio): the director decides which cues, the engine plays them ----
const audio = new AudioEngine(() => new AudioContext());
const director = new SoundDirector();
// Any gesture unlocks audio (browser autoplay rules, D5), then a press on a button clicks (D12); the very first
// gesture's click may be lost while the context starts (accepted, R5).
for (const type of ["pointerdown", "keydown", "touchend"] as const) {
  document.addEventListener(
    type,
    (e) => {
      audio.unlock();
      if (type === "pointerdown" && (e.target as Element | null)?.closest?.("button")) audio.play("click");
    },
    { capture: true },
  );
}

// ---- settings (plan interface D5): stored locally, applied live ----
const settingsStorage = keyStorage(() => localStorage, SETTINGS_KEY);
let settings: Settings = loadSettings(settingsStorage.get());

/** The **Language** (plan translations D2, D9, D10): the saved choice or the browser's; the page's static text, `lang` and title follow it. */
function applyLanguage(choice: Settings["language"]): void {
  setLanguage(detectLanguage(choice, navigator.languages ?? []));
  applyStatic(document);
  document.documentElement.lang = language();
  document.title = tr().title;
}

/** Settings take effect immediately (a control change mid-duel applies next mouse move / frame). */
function applySettings(next: Settings): void {
  const relabel = next.language !== settings.language;
  settings = next;
  if (relabel) applyLanguage(next.language);
  controls.configure(next);
  audio.setVolume(next.volume);
  scene.setBaseFov(next.fov);
  const theme = themeById(next.theme);
  scene.setTheme(theme);
  // The page's surface and brand colours follow the theme (plan board-themes D13).
  applyUiVars(document.documentElement.style, theme);
  showKeyLabels();
  if (relabel && menuBuilt) menu.relabel();
}

// ---- key labels (plan key-bindings D3): the player's layout where the browser reports it ----
let keyLayout: ReadonlyMap<string, string> | undefined;
/** Set once the menu exists: the first settings are applied before it is built. */
let menuBuilt = false;
(navigator as Navigator & { keyboard?: { getLayoutMap?: () => Promise<ReadonlyMap<string, string>> } }).keyboard
  ?.getLayoutMap?.()
  .then((layout) => {
    keyLayout = layout;
    showKeyLabels();
  })
  .catch(() => {});

/** Every place that names a key: the Controls list, How to play, the trait chip and, outside a duel, the overlay. */
function showKeyLabels(): void {
  const keys = settings.bindings;
  const labels = Object.fromEntries(ACTIONS.map((a) => [a, keyLabel(keys[a], keyLayout)])) as KeyLabels;
  hud.setTraitKey(traitChipLabel(keys.trait, keyLayout));
  if (!duel) hud.setOverlayText(overlayText(labels));
  if (menuBuilt) menu.setKeyLabels(keyLayout, howToPlayControls(labels));
}
applyLanguage(settings.language);
applySettings(settings);

// ---- the client stage (plan client-flow): ClientFlow decides, this adapter does ----
const stores: Record<PersistKey, ReturnType<typeof keyStorage>> = {
  name: keyStorage(() => localStorage, "fps-chess-name"),
  timeControl: keyStorage(() => localStorage, "fps-chess-time-control"),
  auth: keyStorage(() => localStorage, "fps-chess-auth"),
  rejoinToken: keyStorage(() => sessionStorage, "fps-chess-rejoin-token"),
  // The last practice choice (plan practice-range D13).
  practicePiece: keyStorage(() => localStorage, "fps-chess-practice-piece"),
  practiceArena: keyStorage(() => localStorage, "fps-chess-practice-arena"),
  // The last bot level (plan bot D9).
  botDifficulty: keyStorage(() => localStorage, "fps-chess-bot-difficulty"),
};

/** The stored login, parsed (D23); anything unreadable is no login. */
function storedAuth(): Auth | null {
  const raw = stores.auth.get();
  if (raw === null) return null;
  try {
    return parseAuth(JSON.parse(raw));
  } catch {
    return null;
  }
}

const flow = new ClientFlow({
  name: stores.name.get(),
  timeControl: stores.timeControl.get(),
  auth: storedAuth(),
  rejoinToken: stores.rejoinToken.get(),
  practicePiece: stores.practicePiece.get(),
  practiceArena: stores.practiceArena.get(),
  botDifficulty: stores.botDifficulty.get(),
});
const timers: Partial<Record<TimerId, number>> = {};
/** The game over screen last shown, so it is drawn once per result. */
let shownGameOver: FlowView["gameOver"] = null;

/** Feed the flow one event, run what it asks for in order, then draw its view (D15). */
function dispatch(event: FlowEvent): void {
  for (const command of flow.dispatch(event, Date.now())) run(command);
  render();
}

function run(command: Command): void {
  switch (command.type) {
    case "send":
      conn.send(command.msg);
      break;
    case "reconnect":
      conn.reconnect();
      break;
    case "persist":
      stores[command.key].set(command.value);
      break;
    case "startTimer":
      clearTimeout(timers[command.id]);
      timers[command.id] = window.setTimeout(() => {
        timers[command.id] = undefined;
        dispatch({ type: "timer", id: command.id });
      }, Math.max(0, command.at - Date.now()));
      break;
    case "cancelTimer":
      clearTimeout(timers[command.id]);
      timers[command.id] = undefined;
      break;
    case "fetch":
      void answer(command.request);
      break;
    case "authenticate":
      void authenticate(command.kind, command.username, command.password).then((result) =>
        dispatch({ type: "authAnswered", result }),
      );
      break;
    case "logoutRequest":
      void logout(command.token);
      break;
    case "account": {
      // Plan account-settings D12: the call, then its answer back to the flow.
      const { token, action } = command;
      const call =
        action.kind === "password"
          ? changePassword(token, action.current, action.next)
          : action.kind === "logoutAll"
            ? logoutAll(token)
            : deleteAccount(token, action.password);
      void call.then((result) => dispatch({ type: "accountAnswered", token, kind: action.kind, result }));
      break;
    }
    case "matchInfo":
      match.setName(command.name);
      hud.setTimeControl(command.control);
      break;
    case "startBoardView":
      scene.startBoardView(command.side);
      break;
    case "resetGame":
      // The one reset path (D15): Play again, Main menu and a failed rejoin.
      match.reset();
      resetView();
      break;
    case "previewInvite": {
      // Plan invite-preview D4: once, when join mode opens.
      const { code } = command;
      void previewInvite(code).then((result) => dispatch({ type: "invitePreviewed", code, result }));
      break;
    }
    case "copy":
      // The invite link (plan private-match D12); a refused clipboard is ignored.
      void navigator.clipboard?.writeText(command.text).catch(() => undefined);
      break;
    case "resetView":
      // A rematch started (plan rematch D15): `match` already reset itself on the new match id.
      resetView();
      break;
    case "endMatch":
      // Keep the final last-move / check highlights on the game-over screen.
      resetBoardInput();
      refreshHighlights();
      current = null;
      hud.clearToast();
      break;
  }
}

/** The connection indicator in a match with the socket open, its warning as a toast (plan connection-indicator D1, D6, D10). */
function showConnection(now: number, inDuel: boolean): void {
  // Entering a match, or the socket reopening in one, starts the meter over (D4, D10).
  const shown = flow.view().stage === "inMatch" && conn.open;
  if (shown && !wasShown) meter.reset(now);
  wasShown = shown;
  if (!shown) return hud.setConnection(null, false);
  const reading = meter.read(now);
  hud.setConnection(reading, inDuel);
  if (reading.warning) hud.showToast(reading.warning);
}

/** Ask the endpoint a hub fetch names and hand the answer back (D6). */
async function answer(request: FetchRequest): Promise<void> {
  const result =
    request.what === "leaderboard"
      ? await fetchLeaderboard(request.token)
      : request.what === "detail"
      ? await fetchMatchDetail(request.token, request.id)
      : request.what === "profile"
        ? await fetchProfile(request.token)
        : await fetchHistory(request.token, fetch, request.limit);
  dispatch({ type: "answered", request, result });
}

/** The **restart banner** (plan server-restart D11): shown in a match while the server restarts. */
const restartBanner = document.getElementById("restart-banner")!;
const inMatchStages = new Set(["splash", "inMatch", "rejoining"]);
let restartEndsAt: number | null = null;

function drawRestartBanner(): void {
  restartBanner.hidden = restartEndsAt === null;
  if (restartEndsAt !== null) restartBanner.textContent = restartBannerText(restartEndsAt, Date.now());
}
setInterval(drawRestartBanner, 250);

function render(): void {
  const view = flow.view();
  menu.render(view);
  restartEndsAt = inMatchStages.has(view.stage) ? view.restartEndsAt : null;
  drawRestartBanner();
  hud.setPractice(
    view.stage === "practice"
      ? { ...practiceStatsText(view.practice.stats), mode: tr().practiceMode[view.practice.mode === "strafe" ? "strafe" : "still"] }
      : null,
  );
  if (view.gameOver !== shownGameOver) {
    shownGameOver = view.gameOver;
    if (view.gameOver) {
      hud.showGameOver(view.gameOver.text, view.gameOver.record, rematchControls(view.gameOver.rematch, match.mySide), {
        playAgain: () => dispatch({ type: "playAgain" }),
        menu: () => dispatch({ type: "mainMenu" }),
        offerRematch: () => dispatch({ type: "offerRematch" }),
        acceptRematch: () => dispatch({ type: "acceptRematch" }),
        declineRematch: () => dispatch({ type: "declineRematch" }),
      });
    }
  }
}

const menu = new Menu({
  dispatch,
  onSettingsOpen: () => settings,
  onSettings: (next) => {
    applySettings(next);
    settingsStorage.set(serializeSettings(next));
  },
});
menuBuilt = true;
showKeyLabels();

hud.onLeavePractice(() => dispatch({ type: "leavePractice" }));
hud.onButtons({
  resign: () => conn.send({ type: "resign" }),
  offerDraw: () => conn.send({ type: "offer_draw" }),
  acceptDraw: () => conn.send({ type: "accept_draw" }),
  declineDraw: () => conn.send({ type: "decline_draw" }),
});

/** The HUD, scene and board input back to clean, keeping the match's own state. */
function resetView(): void {
  hud.hideOutcome();
  resetBoardInput();
  hud.reset();
  scene.clearBoard();
  leaveFirstPerson();
  current = null;
  refreshHighlights();
}

/** Forget the selection, any open promotion choice and a pending move. */
function resetBoardInput(): void {
  pending = false;
  sel = null;
  closePromotion();
}

// Boot before the socket handlers, so a boot rejoin's open arrives while rejoining (D23).
dispatch({ type: "boot" });
// An invite link (plan private-match D5): read `?join=`, then take it out of the address bar.
{
  const invite = readInvite(location.search);
  if (invite.rest !== location.search) history.replaceState(history.state, "", `${location.pathname}${invite.rest}${location.hash}`);
  if (invite.code) dispatch({ type: "inviteLink", code: invite.code });
}
if (conn.open) dispatch({ type: "socketOpen" });

conn.onClose(() => {
  // `socketClosed()` forgets the duel id: tell it only in a match (D17b).
  const stage = flow.view().stage;
  if (stage === "splash" || stage === "inMatch") match.socketClosed();
  dispatch({ type: "socketClosed" });
});
conn.onOpen(() => dispatch({ type: "socketOpen" }));
setInterval(() => conn.send({ type: "ping", t: performance.now() }), 1000);


conn.onMessage((msg) => {
  // Board input (selection, promotion) follows the raw state; everything
  // else comes from the match's effects.
  switch (msg.type) {
    case "match_state":
      if (stateChanged(current, msg)) {
        sel = null;
        closePromotion();
        pending = false;
      }
      current = {
        board: msg.board,
        side_to_move: msg.side_to_move,
        phase: msg.phase,
        last_move: msg.last_move,
        legalMoves: msg.legal_moves,
        check: msg.check,
      };
      break;
    case "move_rejected":
      // Only clear for a rejection of our own pending move, not a stale one.
      if (pending) {
        pending = false;
        clearSelection();
      }
      break;
    case "welcome":
      // Its `account` is the session's summary from login time, older than
      // `GET /api/me`: it never overwrites the cache (plan player-hub D16).
      break;
    case "auth_failed":
      // Expired or unknown token: back to the menu as a guest (D2, client-flow D8).
      dispatch({ type: "authFailed" });
      return;
    case "rejoin_rejected":
      // Unknown token, or the duel is over: nothing left to rejoin.
      dispatch({ type: "rejoinRejected" });
      return;
    case "rematch_available":
      dispatch({ type: "rematchAvailable" });
      return;
    case "rematch_offered":
      dispatch({ type: "rematchOffered", by: msg.by });
      return;
    case "rematch_closed":
      dispatch({ type: "rematchClosed" });
      return;
    case "invite_created":
      dispatch({ type: "inviteCreated", code: msg.code });
      return;
    case "invite_expired":
      dispatch({ type: "inviteExpired" });
      return;
    case "server_restarting":
      dispatch({ type: "serverRestarting", endsInMs: msg.ends_in_ms });
      return;
    case "invite_rejected":
      dispatch({ type: "inviteRejected", reason: msg.reason });
      return;
    case "snapshot": {
      serverTick = msg.tick;
      const me = msg.entities.find((e) => e.id === match.myId);
      const server = me ? { pos: me.pos, vel: me.vel, onGround: me.on_ground, ability: abilityFromWire(me.ability) } : null;
      // With no duel (a stray snapshot after it ended) nothing is drawn (plan first-person D6).
      duel?.snapshot(msg.entities, msg.tick, server, msg.ack_input_seq);
      break;
    }
    case "pong":
      rttMs = performance.now() - msg.t;
      meter.pong(rttMs, performance.now());
      return;
    case "error":
      console.warn("server:", msg.message);
      dispatch({ type: "serverError", message: msg.message });
      return;
  }
  for (const effect of match.receive(msg, performance.now())) apply(effect);
  // After the board effect, so highlights land on the new board.
  if (msg.type === "match_state") refreshHighlights();
});

/** Do what the match asks for. */
function apply(effect: Effect): void {
  audio.playAll(director.effects([effect]));
  switch (effect.type) {
    case "matchStarted":
      // The pool's arena models download (and merge) in the background, so a duel finds
      // its arena ready; repeats are cache hits (plan render-performance D6).
      void prefetchArenas(ARENA_POOL, loadArena);
      // The splash, the rejoin token and the board view are the flow's (client-flow D13).
      dispatch({
        type: "matchStarted",
        side: effect.side,
        opponentName: effect.opponentName,
        rejoinToken: effect.rejoinToken,
        timeControl: effect.timeControl,
      });
      break;
    case "board":
      scene.setBoard(effect.board, diffMoves(effect.previous, effect.board));
      break;
    case "enterDuel":
      dispatch({ type: "duelEntered" }); // ends a splash still showing (interface D4)
      // First person at our spawn, as the opponent's piece faces us.
      hud.setOverlayText(effect.prompt);
      scene.setDuelOpponent(effect.opponent);
      scene.setWeapon(effect.weapon);
      scene.drawWeapon(); // the gun rises into view during the countdown (plan duel-board-animations D9)
      scene.setArena(effect.arena);
      // A fresh duel state: nothing carries over from the last duel (plan first-person D3).
      duel = new FirstPerson({ arena: effect.arena, weapon: effect.weapon, myPiece: effect.myPiece, spawnPos: effect.spawnPos });
      // A fresh duel opens with the **Duel intro** (plan duel-board-animations D7), inside the countdown.
      if (effect.intro) scene.beginIntro(effect.intro);
      scene.enterFirstPerson();
      hud.setCrosshair(true);
      controls.yaw = effect.spawnYaw;
      controls.pitch = 0;
      updateOverlay();
      break;
    case "resumed":
      // Inputs sent before the pause were dropped by the server.
      duel?.resumed();
      break;
    case "duelEnded":
      duelEnd = { won: effect.won, at: performance.now() };
      break;
    case "leaveDuel":
      leaveFirstPerson();
      break;
    case "outcome":
      hud.showOutcome(effect.lines);
      break;
    case "hideOutcome":
      hud.hideOutcome();
      break;
    case "damage":
      hud.flashDamage(effect.strength);
      break;
    case "hitMarker":
      hud.showHit();
      break;
    case "enemyShot":
      // The server measured the shot: tracers end where it ended (arena D5).
      scene.tracer(effect.origin, effect.dir, effect.length, effect.weapon);
      break;
    case "enemyFlash":
      scene.enemyFlash(effect.origin, effect.dir, effect.weapon);
      break;
    case "impact": {
      // It lands when its tracer gets there (plan bullet-effects D3): an enemy's tracer starts now; mine started at
      // fire time, about a round trip ago (N1). Its surface comes from the arena (D5).
      // After the duel ended, an empty arena, as before (plan first-person R2).
      const { origin, dir, length, mine } = effect;
      const shot = { origin, dir, length, mine, onWorld: effect.on.type === "world" };
      const { delayMs, surface } = duel ? duel.impact(shot, rttMs) : impactTiming(shot, rttMs, [], []);
      scene.impact(
        effect.at,
        effect.dir,
        effect.on.type === "body" ? { type: "body", color: pieceColor(effect.on.side, themeById(settings.theme)) } : effect.on,
        effect.weapon,
        { delayMs, surface },
      );
      break;
    }
    case "toast":
      hud.showToast(effect.text);
      break;
    // The practice range (plan practice-range D14): the flow decides the stage.
    case "practiceStarted":
      match.setName(flow.view().account?.username ?? flow.view().prefill);
      dispatch({ type: "practiceStarted" });
      break;
    case "practiceStats":
      dispatch({ type: "practiceStats", shots: effect.shots, hits: effect.hits, lastTtkMs: effect.lastTtkMs, bestTtkMs: effect.bestTtkMs });
      break;
    case "practiceEnded":
      dispatch({ type: "practiceEnded" });
      break;
    case "gameOver":
      if (effect.mated) scene.toppleKing(effect.mated);
      dispatch({ type: "gameOver", text: effect.text, record: effect.record });
      break;
  }
}

/** This frame's sound cues (plan game-audio R2): own shots, then the per-frame edges; the listener follows the eye. */
function playFrameSounds(now: number, alpha: number, view: ReturnType<ClientMatch["view"]>, entities: readonly EntityState[], shots: number): void {
  const hud = view.duelHud;
  if (hud && shots > 0) audio.playAll(director.ownShots(shots, hud.weapon.kind));
  const inDuel = match.myId !== undefined;
  const mine = view.cards && match.mySide ? view.cards[match.mySide] : null;
  const enemy = inDuel ? entities.find((e) => e.id !== match.myId && e.kind.type === "player") : undefined;
  const own = inDuel ? duel : null;
  const st = own?.motion;
  if (own) audio.setListener(own.eye(alpha), controls.yaw, controls.pitch);
  const requests = director.frame({
    nowMs: now,
    checked: view.cards ? (view.cards.white.checked ? "white" : view.cards.black.checked ? "black" : null) : undefined,
    lowTime: mine ? mine.lowTime : undefined,
    countdownMs: match.countdownLeft(now),
    reloadProgress: hud ? hud.weapon.reloadProgress : null,
    trait: duel?.trait ?? null,
    own: own && st ? { feet: own.drawn(alpha), onGround: st.onGround, vy: st.vel[1], cooldown: st.ability.cooldown } : null,
    enemy: enemy ? { feet: enemy.pos, onGround: enemy.on_ground } : null,
  });
  audio.playAll(requests);
}

/** The last duel's end (`duel_ended`), for its **Elimination** in the outro (plan duel-board-animations D5). */
let duelEnd: { won: boolean; at: number } | null = null;

/**
 * Back to the board view: stop inputs, free the mouse. After a duel's end the **Duel outro** plays first (the
 * elimination, then the board fades in), with board input live from its first frame (D6); otherwise at once.
 */
function leaveFirstPerson(): void {
  duel = null; // its prediction, feel, interpolation, arena, weapon and trait go with it (plan first-person D3)
  const now = performance.now();
  const ending = duelEnd && now - duelEnd.at < 3000 ? duelEnd : null;
  duelEnd = null;
  if (!ending || !scene.beginOutro(ending.won, now)) {
    scene.sync([]);
    scene.leaveFirstPerson();
  }
  hud.setCrosshair(false);
  if (document.pointerLockElement) document.exitPointerLock();
  updateOverlay();
}

// Fixed-rate input/prediction step, matching the server tick; the own
// player is drawn between ticks (smoothing, plan: smooth-own-movement.md).
let acc = 0;
let last = performance.now();
/** Draw buttons last shown (re-applied only on change). */
let shownButtons: DrawButtons | null = null;

function frame(now: number): void {
  const frameStart = last;
  const frameStep = advance(acc, now - last);
  acc = frameStep.acc;
  last = now;
  // What the player sees this frame; inputs sampled this frame report its
  // tick for lag compensation (plan lag-compensation D4). A stall can emit
  // several inputs per frame; they share the frame's view tick.
  const seen = duel?.seen(now) ?? { entities: [], tick: 0 };
  for (let t = 0; t < frameStep.ticks; t++) {
    // Every running-duel tick sends a frame, so physics never stalls (movement-feel D11).
    const kind = frameFor({
      inDuel: match.myId !== undefined,
      open: conn.open,
      paused: match.paused,
      locked: controls.locked,
      countingDown: match.countingDown(now),
    });
    if (kind === "none") {
      controls.dropPresses(); // R / Space pressed while frozen are forgotten
      duel?.hold();
    } else {
      const input = kind === "real" ? controls.sample() : controls.neutral();
      // In a duel (myId set) `duel` exists: enterDuel comes with the id (plan first-person D6).
      duel?.apply(input, match.pull(input.fire, input.reload));
      conn.send({ type: "input", ...input, view_tick: seen.tick });
    }
  }

  const shotsThisFrame = duel?.pending ?? 0;
  if (duel && shotsThisFrame > 0) {
    // Effects start at the muzzle (plan muzzle D3): kick first, so this
    // shot's kick is in the muzzle and matches where the gun is drawn. The
    // frame's rAF timestamp drives both, exactly as render() decays the kick.
    scene.kick(now);
    const shots = duel.shots(frameStep.alpha, controls.yaw, controls.pitch, scene.muzzleCameraSpace(now));
    if (shots) {
      scene.muzzleFlash(now);
      // One casing per shot fired this frame, a shotgun's pellets sharing theirs (bullet-effects D9).
      for (let k = 0; k < shots.count; k++) scene.casing(now);
      for (const t of shots.tracers) scene.tracer(shots.muzzle, t.dir, t.length, duel.weapon);
    }
  }

  // Frozen while paused; capped after a stall so the bob and the bodies'
  // animation don't jump (plan body-animation D9).
  const feelDt = match.paused ? 0 : Math.min(100, now - frameStart);
  scene.sync(seen.entities, match.myId, feelDt, now);
  if (match.myId !== undefined && duel) {
    const { feet, feel, landing } = duel.frame(frameStep.alpha, controls.yaw, feelDt);
    scene.setView(feet, controls.yaw, controls.pitch, feel);
    // Own landings ring the feet with dust; own footsteps are off-screen (plan walk-dust D6).
    if (landing !== null) scene.landing(feet, landing, now);
  }
  // Behind a full page (the hub, matchmaking, the splash) nothing of the game shows: skip the draw (player-hub D20).
  const view = match.view(now);
  playFrameSounds(now, frameStep.alpha, view, seen.entities, shotsThisFrame);
  // The own reload drives the gun's reload animation (plan reload-animation).
  if (!menu.coversGame()) scene.render(now, view.duelHud?.weapon.reloadProgress ?? null);
  hud.setFade(menu.coversGame() ? 0 : scene.fadeLevel(now));
  // Null clears the line: the player cards replaced it, so it is not rewritten every frame (plan hud, D12).
  hud.setStatus(view.status ?? "");
  hud.setCards(view.cards);
  hud.setMoveList(view.moveList);
  // The checked king rocks on the board (plan duel-board-animations D10).
  scene.setCheck(view.cards ? (view.cards.white.checked ? "white" : view.cards.black.checked ? "black" : null) : null, now);
  hud.setDuelHud(view.duelHud);
  hud.setTrait(view.duelHud && duel ? traitHud(duel.trait, duel.motion.ability) : null);
  if (view.buttons !== shownButtons) hud.setButtons((shownButtons = view.buttons));
  showConnection(now, view.duelHud !== null);
  hud.setStats({ tick: serverTick, rtt: `${rttMs.toFixed(0)}ms`, connected: conn.open ? "yes" : "no" });
  menu.tick(Date.now()); // the flow's clock (client-flow D3)
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
