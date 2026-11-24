// Entry point: the adapter between the browser and `ClientMatch`. It wires
// network, input, prediction, interpolation, scene and HUD, applies the
// match's effects and draws its view each frame.
import { Connection } from "./net/connection";
import { type Aabb, type Color, type EntityState, type Ramp, type ChessMove, type Square, type Vec3, type WeaponKind } from "./net/protocol";
import { Controls } from "./input/controls";
import { Predictor } from "./game/prediction";
import { Interpolator } from "./game/interpolation";
import { ClientMatch, type Effect } from "./game/clientMatch";
import { ownTracerLength, surfaceAt } from "./game/arena";
import { arrivalMs } from "./render/streak";
import { aimDir, cameraSpaceToWorld, EYE_HEIGHT, shotgunPattern } from "./game/aim";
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
import { applyUiVars, themeById } from "./render/theme";
import { Hud } from "./ui/hud";
import { Menu } from "./ui/menu";
import { traitHud, type DrawButtons } from "./ui/text";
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
} from "./game/clientFlow";
import { authenticate, logout, parseAuth, type Auth } from "./net/auth";
import { fetchHistory } from "./net/history";
import { fetchProfile } from "./net/profile";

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

/** Settings take effect immediately (a control change mid-duel applies next mouse move / frame). */
function applySettings(next: Settings): void {
  settings = next;
  controls.configure(next);
  audio.setVolume(next.volume);
  scene.setBaseFov(next.fov);
  const theme = themeById(next.theme);
  scene.setTheme(theme);
  // The page's surface and brand colours follow the theme (plan board-themes D13).
  applyUiVars(document.documentElement.style, theme);
}
applySettings(settings);

// ---- the client stage (plan client-flow): ClientFlow decides, this adapter does ----
const stores: Record<PersistKey, ReturnType<typeof keyStorage>> = {
  name: keyStorage(() => localStorage, "fps-chess-name"),
  timeControl: keyStorage(() => localStorage, "fps-chess-time-control"),
  auth: keyStorage(() => localStorage, "fps-chess-auth"),
  rejoinToken: keyStorage(() => sessionStorage, "fps-chess-rejoin-token"),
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
      hud.hideOutcome();
      resetBoardInput();
      hud.reset();
      scene.clearBoard();
      myTrait = null;
      leaveFirstPerson();
      current = null;
      refreshHighlights();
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

/** Ask the endpoint a hub fetch names and hand the answer back (D6). */
async function answer(request: FetchRequest): Promise<void> {
  const result =
    request.what === "profile" ? await fetchProfile(request.token) : await fetchHistory(request.token, fetch, request.limit);
  dispatch({ type: "answered", request, result });
}

function render(): void {
  const view = flow.view();
  menu.render(view);
  if (view.gameOver !== shownGameOver) {
    shownGameOver = view.gameOver;
    if (view.gameOver) {
      hud.showGameOver(
        view.gameOver.text,
        view.gameOver.record,
        () => dispatch({ type: "playAgain" }),
        () => dispatch({ type: "mainMenu" }),
      );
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

// Boot before the socket handlers, so a boot rejoin's open arrives while rejoining (D23).
dispatch({ type: "boot" });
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
  audio.playAll(director.effects([effect]));
  switch (effect.type) {
    case "matchStarted":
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
      myWeapon = effect.weapon;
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
      scene.tracer(effect.origin, effect.dir, effect.length, effect.weapon);
      break;
    case "enemyFlash":
      scene.enemyFlash(effect.origin, effect.dir, effect.weapon);
      break;
    case "impact": {
      // It lands when its tracer gets there (plan bullet-effects D3): an enemy's tracer starts now; mine started at
      // fire time, about a round trip ago (N1). Its surface comes from the arena (D5).
      const arrival = arrivalMs(effect.length);
      const delayMs = effect.mine ? Math.max(0, arrival - rttMs) : arrival;
      const surface = effect.on.type === "world" ? surfaceAt(effect.origin, effect.dir, effect.length, duelBoxes, duelRamps) : null;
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
    case "gameOver":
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
  const st = predictor.state;
  const feet = predictor.drawn(alpha);
  if (inDuel) audio.setListener([feet[0], feet[1] + EYE_HEIGHT + lastFeel.offsetY, feet[2]], controls.yaw, controls.pitch);
  const requests = director.frame({
    nowMs: now,
    checked: view.cards ? (view.cards.white.checked ? "white" : view.cards.black.checked ? "black" : null) : undefined,
    lowTime: mine ? mine.lowTime : undefined,
    countdownMs: match.countdownLeft(now),
    reloadProgress: hud ? hud.weapon.reloadProgress : null,
    trait: myTrait,
    own: inDuel ? { feet, onGround: st.onGround, vy: st.vel[1], cooldown: st.ability.cooldown } : null,
    enemy: enemy ? { feet: enemy.pos, onGround: enemy.on_ground } : null,
  });
  audio.playAll(requests);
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
/** Our gun in the current duel (its tracers' look, plan bullet-effects D2). */
let myWeapon: WeaponKind = "pistol";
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
      countingDown: match.countingDown(now),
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

  const shotsThisFrame = fired.length;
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
    // `fired` holds one entry per shot fired this frame (one per input frame the gun went off): one casing each, a
    // shotgun's pellets sharing theirs (bullet-effects D9).
    for (let k = 0; k < fired.length; k++) scene.casing(now);
    for (const { yaw, pitch } of fired) {
      // The direction is the aim from the eye, so the tracer converges on the
      // crosshair; its length ends at the first wall, cover or the floor (arena D5).
      // The shotgun shows its pellets along the server's fixed pattern (plan bullet-effects D4).
      const dirs = myWeapon === "shotgun" ? shotgunPattern(yaw, pitch) : [aimDir(yaw, pitch)];
      for (const dir of dirs) scene.tracer(muzzle, dir, ownTracerLength(muzzle, dir, duelBoxes, duelRamps), myWeapon);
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
  const view = match.view(now);
  playFrameSounds(now, frameStep.alpha, view, seen.entities, shotsThisFrame);
  // The own reload drives the gun's reload animation (plan reload-animation).
  if (!menu.coversGame()) scene.render(now, view.duelHud?.weapon.reloadProgress ?? null);
  // Null clears the line: the player cards replaced it, so it is not rewritten every frame (plan hud, D12).
  hud.setStatus(view.status ?? "");
  hud.setCards(view.cards);
  hud.setDuelHud(view.duelHud);
  hud.setTrait(view.duelHud && myTrait ? traitHud(myTrait, predictor.state.ability) : null);
  if (view.buttons !== shownButtons) hud.setButtons((shownButtons = view.buttons));
  hud.setStats({ tick: serverTick, rtt: `${rttMs.toFixed(0)}ms`, connected: conn.open ? "yes" : "no" });
  menu.tick(Date.now()); // the flow's clock (client-flow D3)
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
