// Entry point: the adapter between the browser and `ClientMatch`. It wires
// network, input, prediction, interpolation, scene and HUD, applies the
// match's effects and draws its view each frame.
import { Connection } from "./net/connection";
import { type Aabb, type Color, type ChessMove, type Square } from "./net/protocol";
import { Controls } from "./input/controls";
import { Predictor } from "./game/prediction";
import { Interpolator } from "./game/interpolation";
import { ClientMatch, type Effect } from "./game/clientMatch";
import { ownTracerLength } from "./game/arena";
import { aimDir, gunSpot } from "./game/aim";
import { advance } from "./game/fixedStep";
import { frameFor } from "./game/movement";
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
import { Hud } from "./ui/hud";
import { rejoinFailedText, type DrawButtons } from "./ui/text";
import { nextRejoinAttempt } from "./net/rejoin";

const container = document.getElementById("app")!;
const scene = new GameScene(container);
const controls = new Controls(scene.renderer.domElement);
const hud = new Hud();
const predictor = new Predictor();
const interp = new Interpolator();
const conn = new Connection();

/** First-person bob, landing dip, strafe roll and FOV kick (cosmetic). */
const cameraFeel = new CameraFeel();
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
let serverTick = 0;
let rttMs = 0;

hud.onOverlayClick(() => controls.lock());
/** The click-to-play overlay is only for first person (duels). */
const updateOverlay = () => hud.setLocked(controls.locked || match.myId === undefined);
document.addEventListener("pointerlockchange", updateOverlay);
updateOverlay();
hud.setCrosshair(false);

const myName = `player-${Math.floor(Math.random() * 1000)}`;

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
  hud.setStatus("Waiting for opponent…");
  conn.send({ type: "join", name: myName });
}

// ---- rejoin (plan D23) ----
const TOKEN_KEY = "fps-chess-rejoin-token";
const storage = {
  get: (): string | null => {
    try {
      return sessionStorage.getItem(TOKEN_KEY);
    } catch {
      return null;
    }
  },
  set: (token: string | null): void => {
    try {
      if (token === null) sessionStorage.removeItem(TOKEN_KEY);
      else sessionStorage.setItem(TOKEN_KEY, token);
    } catch {
      // Storage unavailable: rejoin only works within this page.
    }
  },
};
let rejoinToken = storage.get();
/** Set while trying to rejoin after the socket dropped in a duel. */
let droppedAt: number | null = null;
let retryTimer: number | undefined;

function setToken(token: string | null): void {
  rejoinToken = token;
  storage.set(token);
}

/** Rejoin failed: the match is lost to us. */
function rejoinFailed(): void {
  match.reset();
  hud.hideOutcome();
  droppedAt = null;
  clearTimeout(retryTimer);
  setToken(null);
  leaveFirstPerson();
  resetBoardInput();
  current = null;
  hud.setStatus(rejoinFailedText());
  hud.showGameOver(rejoinFailedText(), playAgain);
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
  if (!rejoinToken || droppedAt !== null) return;
  // Only a duel is worth rejoining; inputs stop until the rejoin's state restarts the duel view.
  if (!match.socketClosed()) return;
  droppedAt = Date.now();
  scheduleRejoin();
});

conn.onOpen(() => {
  if (rejoinToken) conn.send({ type: "rejoin", token: rejoinToken });
  else conn.send({ type: "join", name: myName });
});
setInterval(() => conn.send({ type: "ping", t: performance.now() }), 1000);

conn.onMessage((msg) => {
  // Board input (selection, promotion) follows the raw state; everything
  // else comes from the match's effects.
  switch (msg.type) {
    case "welcome":
      hud.setStatus("Waiting for opponent…");
      break;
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
    case "rejoin_rejected":
      // Unknown token, or the duel is over: nothing left to rejoin.
      rejoinFailed();
      return;
    case "snapshot": {
      serverTick = msg.tick;
      interp.push(msg.entities);
      const me = msg.entities.find((e) => e.id === match.myId);
      if (me) predictor.reconcile({ pos: me.pos, vel: me.vel, onGround: me.on_ground }, msg.ack_input_seq);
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
    case "matchStarted":
      droppedAt = null;
      clearTimeout(retryTimer);
      setToken(effect.rejoinToken);
      scene.startBoardView(effect.side);
      break;
    case "board":
      scene.setBoard(effect.board, diffMoves(effect.previous, effect.board));
      break;
    case "enterDuel":
      // First person at our spawn, as the opponent's piece faces us.
      hud.setOverlayText(effect.prompt);
      scene.setDuelOpponent(effect.opponent);
      scene.setWeapon(effect.weapon);
      scene.setArena(effect.arena);
      predictor.setArena(effect.arena.boxes);
      duelBoxes = effect.arena.boxes;
      scene.enterFirstPerson();
      hud.setCrosshair(true);
      predictor.reset(effect.spawnPos);
      cameraFeel.reset();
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
    case "toast":
      hud.showToast(effect.text);
      break;
    case "gameOver":
      droppedAt = null;
      clearTimeout(retryTimer);
      setToken(null);
      // Keep the final last-move / check highlights on the game-over screen.
      resetBoardInput();
      refreshHighlights();
      current = null;
      hud.clearToast();
      hud.setStatus(effect.text);
      hud.showGameOver(effect.text, playAgain);
      break;
  }
}

/** Back to the board view: stop inputs, drop duel bodies, free the mouse. */
function leaveFirstPerson(): void {
  predictor.dropPending();
  cameraFeel.reset();
  interp.clear();
  duelBoxes = [];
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
/** Own shots fired in this frame's ticks, drawn after the tick loop. */
const fired: { yaw: number; pitch: number }[] = [];

function frame(now: number): void {
  const frameStart = last;
  const frameStep = advance(acc, now - last);
  acc = frameStep.acc;
  last = now;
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
      conn.send({ type: "input", ...input });
    }
  }

  if (fired.length > 0) {
    // Effects start where the player is drawn this frame (plan D5); a tracer
    // ends at the first wall, cover or the floor it meets (plan arena D5).
    const p = predictor.drawn(frameStep.alpha);
    scene.muzzleFlash();
    scene.kick();
    for (const { yaw, pitch } of fired) {
      const spot = gunSpot(p, yaw);
      const dir = aimDir(yaw, pitch);
      scene.tracer(spot, dir, ownTracerLength(spot, dir, duelBoxes));
    }
    fired.length = 0;
  }

  scene.sync(interp.sample(now), match.myId);
  if (match.myId !== undefined) {
    // Frozen while paused; capped after a stall so the bob doesn't jump.
    const feelDt = match.paused ? 0 : Math.min(100, now - frameStart);
    const feel = cameraFeel.update(predictor.state, controls.yaw, feelDt);
    scene.setView(predictor.drawn(frameStep.alpha), controls.yaw, controls.pitch, feel);
  }
  scene.render(now);
  const view = match.view(now);
  if (view.status !== null) hud.setStatus(view.status);
  hud.setDuelHud(view.duelHud);
  if (view.buttons !== shownButtons) hud.setButtons((shownButtons = view.buttons));
  hud.setStats({ tick: serverTick, rtt: `${rttMs.toFixed(0)}ms`, connected: conn.open ? "yes" : "no" });
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
