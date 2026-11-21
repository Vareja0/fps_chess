// Entry point: the adapter between the browser and `ClientMatch`. It wires
// network, input, prediction, interpolation, scene and HUD, applies the
// match's effects and draws its view each frame.
import { Connection } from "./net/connection";
import { type Aabb, type Color, type Ramp, type ChessMove, type Square, type Vec3 } from "./net/protocol";
import { Controls } from "./input/controls";
import { Predictor } from "./game/prediction";
import { Interpolator } from "./game/interpolation";
import { ClientMatch, type Effect } from "./game/clientMatch";
import { ownTracerLength } from "./game/arena";
import { aimDir, cameraSpaceToWorld, EYE_HEIGHT } from "./game/aim";
import { advance } from "./game/fixedStep";
import { abilityFromWire, frameFor, traitFor, type Trait } from "./game/movement";
import { BodyFeel } from "./game/bodyFeel";
import { CameraFeel } from "./game/cameraFeel";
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
import { Hud } from "./ui/hud";
import { Menu } from "./ui/menu";
import { ratingPoints } from "./ui/graph";
import { historyRow, rejoinFailedText, sideName, traitHud, type DrawButtons } from "./ui/text";
import { nextRejoinAttempt } from "./net/rejoin";
import { loadSettings, serializeSettings, SETTINGS_KEY, type Settings } from "./game/settings";
import { validateName } from "./game/name";
import { keyStorage } from "./game/keyStorage";
import { storedTimeControl, timeControlLabel } from "./game/timeControl";
import { authenticate, logout, parseAuth, type Auth } from "./net/auth";
import { answerAction, lateLogoutSteps, type Answer } from "./net/answer";
import { fetchHistory } from "./net/history";
import { fetchProfile, type Profile } from "./net/profile";

const container = document.getElementById("app")!;
const scene = new GameScene(container);
const controls = new Controls(scene.renderer.domElement);
const hud = new Hud();
const predictor = new Predictor();
const interp = new Interpolator();
const conn = new Connection();

/** First-person bob, landing dip, strafe roll and FOV kick (cosmetic). */
const cameraFeel = new CameraFeel();
/** The own body's motion, only for its landing dust (plan walk-dust D6). */
const ownFeet = new BodyFeel();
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

hud.onOverlayClick(() => controls.lock());
/** The click-to-play overlay is only for first person (duels). */
const updateOverlay = () => hud.setLocked(controls.locked || match.myId === undefined);
document.addEventListener("pointerlockchange", updateOverlay);
updateOverlay();
hud.setCrosshair(false);

// ---- menu (plan interface D3, D8) ----
const NAME_KEY = "fps-chess-name";
const nameStorage = keyStorage(() => localStorage, NAME_KEY);
const suggestedName = () => `player-${Math.floor(Math.random() * 1000)}`;
// A stored name is used only if it still validates; anything else gets a
// fresh suggestion (plan interface edge case).
const storedRaw = nameStorage.get();
const storedCheck = storedRaw === null ? null : validateName(storedRaw);
let storedName = storedCheck?.ok ? storedCheck.name : suggestedName();

// ---- time control (plan time-controls D10, D11): remembered per browser ----
const TIME_CONTROL_KEY = "fps-chess-time-control";
const timeControlStorage = keyStorage(() => localStorage, TIME_CONTROL_KEY);
let timeControl = storedTimeControl(timeControlStorage.get());

// ---- settings (plan interface D5): stored locally, applied live ----
const settingsStorage = keyStorage(() => localStorage, SETTINGS_KEY);
let settings: Settings = loadSettings(settingsStorage.get());

/** Settings take effect immediately (a control change mid-duel applies next mouse move / frame). */
function applySettings(next: Settings): void {
  settings = next;
  controls.configure(next);
  scene.setBaseFov(next.fov);
}
applySettings(settings);

/** Non-null while the matchmaking screen is up (queueUp until paired/cancelled/closed). */
let inQueue = false;
/** A join waiting for the socket to open (queued intent, D8). */
let wantJoin: string | null = null;
/** The match-found splash defers the board view (D4). */
const SPLASH_MS = 2000;
let splashTimer: number | undefined;

const menu = new Menu({
  onPlay: (name) => {
    // A logged-in Play sends "" (the token names the player): keep the
    // saved guest name for after a logout (plan player-hub D2).
    if (name !== "") {
      storedName = name;
      nameStorage.set(name);
    }
    queueUp(name);
  },
  onCancelQueue: cancelQueue,
  onTimeControl: (id) => {
    timeControl = id;
    timeControlStorage.set(id);
    menu.selectTimeControl(id);
  },
  onAuth: async (kind, username, password) => {
    const result = await authenticate(kind, username, password);
    if (!result.ok) return result.error;
    setAuth(result.auth);
    menu.showMenu(storedName);
    return null;
  },
  onLogout: () => {
    if (auth) void logout(auth.token);
    setAuth(null);
    menu.showMenu(storedName);
  },
  onHistoryOpen: () => void openHistory(),
  onHistoryBack: () => menu.showMenu(storedName),
  onHomeShown: () => void openHome(),
  onProfileOpen: () => void openProfile(),
  onSettingsOpen: () => settings,
  onSettings: (next) => {
    applySettings(next);
    settingsStorage.set(serializeSettings(next));
  },
});
menu.selectTimeControl(timeControl);

// ---- account (plan accounts D6, D15): cached session token + summary ----
const AUTH_KEY = "fps-chess-auth";
const authStorage = keyStorage(() => localStorage, AUTH_KEY);
let auth: Auth | null = loadAuth();
menu.setAccount(auth?.account ?? null);

function loadAuth(): Auth | null {
  const raw = authStorage.get();
  if (raw === null) return null;
  try {
    return parseAuth(JSON.parse(raw));
  } catch {
    return null;
  }
}

// ---- hub pages: History, Home (plan history-screen D5, D6, D10; player-hub D6, D11) ----
const EXPIRED_NOTE = "Login expired — play as guest";
/** Numbers each open of a page, so a late answer can tell it was superseded. */
let historySeq = 0;
let homeSeq = 0;
let profileSeq = 0;

/** Judge one answer for `page` (D11) and run its outcome; `render` draws only that half. */
function settle(
  result: Answer,
  request: { seq: number; token: string },
  page: string,
  latestSeq: () => number,
  render: () => void,
): void {
  const now = { latestSeq: latestSeq(), token: auth?.token ?? null, visible: menu.visible(page) };
  switch (answerAction(result, request, now)) {
    case "render":
      render();
      break;
    case "logout-and-menu":
      expiredToGuestMenu();
      break;
    case "logout":
      lateLogout();
      break;
    case "ignore":
      break;
  }
}

/** A 401 for a page no longer showing: log out, then leave the queue or the account's page (D11). */
function lateLogout(): void {
  const steps = lateLogoutSteps({ inQueue, joinSent: wantJoin === null, screen: menu.showing() });
  if (steps.leaveQueue) conn.send({ type: "leave_queue" });
  if (steps.clearJoin) wantJoin = null;
  if (steps.leaveQueue || steps.clearJoin) inQueue = false;
  if (steps.toGuestMenu) expiredToGuestMenu();
  else setAuth(null);
}

/** The login expired: log out and show the guest menu with the note. */
function expiredToGuestMenu(): void {
  setAuth(null);
  menu.showMenu(storedName, EXPIRED_NOTE);
}

async function openHistory(): Promise<void> {
  if (!auth) return;
  const request = { seq: ++historySeq, token: auth.token };
  menu.showHistoryLoading();
  const result = await fetchHistory(request.token);
  settle(result, request, "history", () => historySeq, () => {
    if (result.ok) menu.showHistory(result.matches.map((m) => historyRow(m)));
    else if (!result.expired) menu.showHistoryError(result.error);
  });
}

/** Home's fresh stats and last 5 matches, each half on its own (D6, D11). */
async function openHome(): Promise<void> {
  if (!auth) return;
  const request = { seq: ++homeSeq, token: auth.token };
  const profile = fetchProfile(request.token).then((result) =>
    settle(result, request, "menu", () => homeSeq, () => {
      if (result.ok) {
        menu.showHomeStats(result.profile);
        cacheProfile(request.token, result.profile);
      } else if (!result.expired) menu.showHomeStatsError(result.error);
    }),
  );
  const recent = fetchHistory(request.token, fetch, 5).then((result) =>
    settle(result, request, "menu", () => homeSeq, () => {
      if (result.ok) menu.showHomeRecent(result.matches.map((m) => historyRow(m)));
      else if (!result.expired) menu.showHomeRecentError(result.error);
    }),
  );
  await Promise.all([profile, recent]);
}

/** A rendered fresh profile refreshes the cached summary (D11; no fetch, `setAccount` writes no stats). */
function cacheProfile(token: string, profile: Profile): void {
  const { username, matches_played, matches_won, rating } = profile;
  const cached = auth?.account;
  const same =
    cached?.username === username &&
    cached.matches_played === matches_played &&
    cached.matches_won === matches_won &&
    cached.rating === rating;
  if (!same) setAuth({ token, account: { username, matches_played, matches_won, rating } });
}

/** The Profile page: the fresh profile and the rating graph, each answer on its own (D7, D11). */
async function openProfile(): Promise<void> {
  if (!auth) return;
  const request = { seq: ++profileSeq, token: auth.token };
  menu.showProfileLoading(auth.account);
  const profile = fetchProfile(request.token).then((result) =>
    settle(result, request, "profile", () => profileSeq, () => {
      if (result.ok) {
        menu.showProfile(result.profile);
        cacheProfile(request.token, result.profile);
      } else if (!result.expired) menu.showProfileError(result.error);
    }),
  );
  // The graph's matches: the endpoint's maximum page (match-history D5, player-hub D12).
  const graph = fetchHistory(request.token, fetch, 50).then((result) =>
    settle(result, request, "profile", () => profileSeq, () => {
      if (result.ok) menu.showProfileGraph(ratingPoints(result.matches));
      else if (!result.expired) menu.showProfileGraphError(result.error);
    }),
  );
  await Promise.all([profile, graph]);
}

/** Log in (cache the session), refresh its summary, or log out (`null`). */
function setAuth(next: Auth | null): void {
  auth = next;
  authStorage.set(next ? JSON.stringify(next) : null);
  menu.setAccount(next?.account ?? null);
}

/** Queue for a match: show matchmaking and send `join`, reconnecting first if the socket is down (D8). */
function queueUp(name: string): void {
  inQueue = true;
  menu.showMatchmaking(timeControlLabel(timeControl));
  wantJoin = name;
  if (!conn.open) conn.reconnect();
  else sendJoin();
}

function sendJoin(): void {
  if (wantJoin === null) return;
  // Logged in: the token decides who we are and the name is ignored (D12).
  const time_control = timeControl;
  conn.send(
    auth
      ? { type: "join", name: "", token: auth.token, time_control }
      : { type: "join", name: wantJoin, time_control },
  );
  wantJoin = null;
}

/** Cancel (matchmaking screen): leave the queue, back to the menu (D1). */
function cancelQueue(): void {
  inQueue = false;
  wantJoin = null;
  conn.send({ type: "leave_queue" });
  menu.showMenu(storedName);
}

/** The splash defers the board view; a duel or game over during it ends it immediately (D4). */
function endSplash(): void {
  if (splashTimer === undefined) return;
  clearTimeout(splashTimer);
  splashTimer = undefined;
  menu.hideScreens();
  if (match.mySide) scene.startBoardView(match.mySide);
}

hud.onButtons({
  resign: () => conn.send({ type: "resign" }),
  offerDraw: () => conn.send({ type: "offer_draw" }),
  acceptDraw: () => conn.send({ type: "accept_draw" }),
  declineDraw: () => conn.send({ type: "decline_draw" }),
});

/** Forget the selection, any open promotion choice and a pending move. */
function resetBoardInput(): void {
  pending = false;
  sel = null;
  closePromotion();
}

/** Play again (plan D13): clean client, back into the queue. */
function playAgain(): void {
  match.reset();
  hud.hideOutcome();
  resetBoardInput();
  hud.reset();
  scene.clearBoard();
  current = null;
  refreshHighlights();
  queueUp(storedName);
}

/** Main menu (from the game over screen): clean client, back to the menu. */
function goMenu(): void {
  match.reset();
  hud.hideOutcome();
  resetBoardInput();
  hud.reset();
  scene.clearBoard();
  current = null;
  refreshHighlights();
  menu.showMenu(storedName);
}

// ---- rejoin (plan D23) ----
const TOKEN_KEY = "fps-chess-rejoin-token";
const storage = keyStorage(() => sessionStorage, TOKEN_KEY);
let rejoinToken = storage.get();
/** Set while trying to rejoin after the socket dropped in a duel. */
let droppedAt: number | null = null;
let retryTimer: number | undefined;

// Boot: a stored rejoin token goes straight back into the match (D7);
// anything else lands on the main menu.
if (rejoinToken) menu.showRejoining();
else menu.showMenu(storedName);

function setToken(token: string | null): void {
  rejoinToken = token;
  storage.set(token);
}

/** Rejoin failed: the match is lost to us. */
function rejoinFailed(): void {
  menu.hideScreens();
  match.reset();
  hud.hideOutcome();
  droppedAt = null;
  clearTimeout(retryTimer);
  setToken(null);
  leaveFirstPerson();
  resetBoardInput();
  current = null;
  hud.showGameOver(rejoinFailedText(), { won: 0, lost: 0 }, playAgain, goMenu);
}

function scheduleRejoin(): void {
  if (droppedAt === null) return;
  const at = nextRejoinAttempt(droppedAt, Date.now());
  if (at === null) return rejoinFailed();
  retryTimer = window.setTimeout(() => {
    if (droppedAt === null) return;
    conn.reconnect();
    scheduleRejoin();
  }, at - Date.now());
}

conn.onClose(() => {
  if (inQueue) {
    // The socket dropped while matchmaking: back to the menu (D8). The
    // server drops a queued seat whose socket died on its own.
    inQueue = false;
    wantJoin = null;
    menu.showMenu(storedName, "Connection lost");
    return;
  }
  if (!rejoinToken || droppedAt !== null) return;
  // Only a duel is worth rejoining; inputs stop until the rejoin's state restarts the duel view.
  if (!match.socketClosed()) return;
  droppedAt = Date.now();
  scheduleRejoin();
});

conn.onOpen(() => {
  if (rejoinToken) {
    conn.send({ type: "rejoin", token: rejoinToken });
    return;
  }
  sendJoin();
});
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
      // Expired or unknown token: back to the menu as a guest (D2).
      inQueue = false;
      wantJoin = null;
      setAuth(null);
      menu.showMenu(storedName, "Login expired — play as guest");
      return;
    case "rejoin_rejected":
      // Unknown token, or the duel is over: nothing left to rejoin.
      rejoinFailed();
      return;
    case "snapshot": {
      serverTick = msg.tick;
      interp.push(msg.entities, msg.tick);
      const me = msg.entities.find((e) => e.id === match.myId);
      if (me) {
        const server = { pos: me.pos, vel: me.vel, onGround: me.on_ground, ability: abilityFromWire(me.ability) };
        predictor.reconcile(server, msg.ack_input_seq);
      }
      break;
    }
    case "pong":
      rttMs = performance.now() - msg.t;
      return;
    case "error":
      console.warn("server:", msg.message);
      return;
  }
  for (const effect of match.receive(msg, performance.now())) apply(effect);
  // After the board effect, so highlights land on the new board.
  if (msg.type === "match_state") refreshHighlights();
});

/** Do what the match asks for. */
function apply(effect: Effect): void {
  switch (effect.type) {
    case "matchStarted": {
      droppedAt = null;
      clearTimeout(retryTimer);
      setToken(effect.rejoinToken);
      inQueue = false;
      match.setName(auth ? auth.account.username : storedName);
      // The splash stands for SPLASH_MS, then the board view starts (D4).
      const control = timeControlLabel(effect.timeControl);
      hud.setTimeControl(control);
      menu.showSplash(`You are ${sideName(effect.side)} vs ${effect.opponentName} · ${control}`);
      splashTimer = window.setTimeout(() => {
        splashTimer = undefined;
        menu.hideScreens();
        scene.startBoardView(effect.side);
      }, SPLASH_MS);
      break;
    }
    case "board":
      scene.setBoard(effect.board, diffMoves(effect.previous, effect.board));
      break;
    case "enterDuel":
      endSplash();
      // First person at our spawn, as the opponent's piece faces us.
      hud.setOverlayText(effect.prompt);
      scene.setDuelOpponent(effect.opponent);
      scene.setWeapon(effect.weapon);
      scene.setArena(effect.arena);
      predictor.setArena(effect.arena.boxes, effect.arena.ramps);
      myTrait = traitFor(effect.myPiece);
      predictor.setTrait(myTrait);
      duelBoxes = effect.arena.boxes;
      duelRamps = effect.arena.ramps;
      scene.enterFirstPerson();
      hud.setCrosshair(true);
      predictor.reset(effect.spawnPos);
      cameraFeel.reset();
      ownFeet.reset();
      interp.clear();
      controls.yaw = effect.spawnYaw;
      controls.pitch = 0;
      updateOverlay();
      break;
    case "resumed":
      // Inputs sent before the pause were dropped by the server.
      predictor.dropPending();
      break;
    case "leaveDuel":
      myTrait = null;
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
      scene.tracer(effect.origin, effect.dir, effect.length);
      break;
    case "enemyFlash":
      scene.enemyFlash(effect.origin, effect.dir, effect.weapon);
      break;
    case "impact":
      scene.impact(
        effect.at,
        effect.dir,
        effect.on.type === "body" ? { type: "body", color: pieceColor(effect.on.side) } : effect.on,
        effect.weapon,
      );
      break;
    case "toast":
      hud.showToast(effect.text);
      break;
    case "gameOver":
      endSplash();
      droppedAt = null;
      clearTimeout(retryTimer);
      setToken(null);
      // Keep the final last-move / check highlights on the game-over screen.
      resetBoardInput();
      refreshHighlights();
      current = null;
      hud.clearToast();
      hud.showGameOver(effect.text, effect.record, playAgain, goMenu);
      break;
  }
}

/** Back to the board view: stop inputs, drop duel bodies, free the mouse. */
function leaveFirstPerson(): void {
  predictor.dropPending();
  cameraFeel.reset();
  ownFeet.reset();
  lastFeel = { offsetY: 0, roll: 0, fovDelta: 0 };
  interp.clear();
  duelBoxes = [];
  duelRamps = [];
  scene.sync([]);
  scene.leaveFirstPerson();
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
/** The duel arena's walls and cover: own tracers end at the first of them (arena D5). */
let duelBoxes: readonly Aabb[] = [];
/** The duel arena's ramps: own tracers stop at them too (plan ramps D7). */
let duelRamps: readonly Ramp[] = [];
/** Own shots fired in this frame's ticks, drawn after the tick loop. */
const fired: { yaw: number; pitch: number }[] = [];
/** The previous frame's camera feel: the fire-effects block runs before it is recomputed (plan muzzle D4). */
let lastFeel = { offsetY: 0, roll: 0, fovDelta: 0 };
/** Our piece's trait in the current duel (plan traits D12); null outside one. */
let myTrait: Trait | null = null;

function frame(now: number): void {
  const frameStart = last;
  const frameStep = advance(acc, now - last);
  acc = frameStep.acc;
  last = now;
  // What the player sees this frame; inputs sampled this frame report its
  // tick for lag compensation (plan lag-compensation D4). A stall can emit
  // several inputs per frame; they share the frame's view tick.
  const seen = interp.sample(now);
  for (let t = 0; t < frameStep.ticks; t++) {
    // Every running-duel tick sends a frame, so physics never stalls (movement-feel D11).
    const kind = frameFor({
      inDuel: match.myId !== undefined,
      open: conn.open,
      paused: match.paused,
      locked: controls.locked,
    });
    if (kind === "none") {
      controls.dropPresses(); // R / Space pressed while frozen are forgotten
      predictor.hold();
    } else {
      const input = kind === "real" ? controls.sample() : controls.neutral();
      predictor.apply(input);
      if (match.pull(input.fire, input.reload)) fired.push({ yaw: input.yaw, pitch: input.pitch });
      conn.send({ type: "input", ...input, view_tick: seen.tick });
    }
  }

  if (fired.length > 0) {
    // Effects start at the muzzle (plan muzzle D3): kick first, so this
    // shot's kick is in the muzzle and matches where the gun is drawn. The
    // frame's rAF timestamp drives both, exactly as render() decays the kick.
    scene.kick(now);
    const p = predictor.drawn(frameStep.alpha);
    const eye: Vec3 = [p[0], p[1] + EYE_HEIGHT + lastFeel.offsetY, p[2]];
    const off = cameraSpaceToWorld(controls.yaw, controls.pitch, lastFeel.roll, scene.muzzleCameraSpace(now));
    const muzzle: Vec3 = [eye[0] + off[0], eye[1] + off[1], eye[2] + off[2]];
    scene.muzzleFlash(now);
    for (const { yaw, pitch } of fired) {
      // The direction is the aim from the eye, so the tracer converges on the
      // crosshair; its length ends at the first wall, cover or the floor (arena D5).
      const dir = aimDir(yaw, pitch);
      scene.tracer(muzzle, dir, ownTracerLength(muzzle, dir, duelBoxes, duelRamps));
    }
    fired.length = 0;
  }

  // Frozen while paused; capped after a stall so the bob and the bodies'
  // animation don't jump (plan body-animation D9).
  const feelDt = match.paused ? 0 : Math.min(100, now - frameStart);
  scene.sync(seen.entities, match.myId, feelDt, now);
  if (match.myId !== undefined) {
    const feel = cameraFeel.update(predictor.state, controls.yaw, feelDt);
    lastFeel = feel;
    const drawn = predictor.drawn(frameStep.alpha);
    scene.setView(drawn, controls.yaw, controls.pitch, feel);
    // Own landings ring the feet with dust; own footsteps are off-screen (plan walk-dust D6).
    ownFeet.update(drawn, controls.yaw, predictor.state.onGround, feelDt);
    if (ownFeet.lastLanding !== null) scene.landing(drawn, ownFeet.lastLanding, now);
  }
  // Behind a full page (the hub, matchmaking, the splash) nothing of the game shows: skip the draw (player-hub D20).
  if (!menu.coversGame()) scene.render(now);
  const view = match.view(now);
  // Null clears the line: the player cards replaced it, so it is not rewritten every frame (plan hud, D12).
  hud.setStatus(view.status ?? "");
  hud.setCards(view.cards);
  hud.setDuelHud(view.duelHud);
  hud.setTrait(view.duelHud && myTrait ? traitHud(myTrait, predictor.state.ability) : null);
  if (view.buttons !== shownButtons) hud.setButtons((shownButtons = view.buttons));
  hud.setStats({ tick: serverTick, rtt: `${rttMs.toFixed(0)}ms`, connected: conn.open ? "yes" : "no" });
  menu.tick(now);
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
