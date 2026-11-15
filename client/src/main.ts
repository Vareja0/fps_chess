// Entry point: wires network, input, prediction, interpolation and render.
import { Connection } from "./net/connection";
import {
  type Clocks,
  type Color,
  type Board,
  type ChessMove,
  type EntityState,
  type Square,
  type NetId,
  type PhaseView,
  type DuelRole,
  DUEL_HEALTH,
} from "./net/protocol";
import { Controls } from "./input/controls";
import { Predictor } from "./game/prediction";
import { Interpolator } from "./game/interpolation";
import { WeaponModel } from "./game/weapon";
import { OutcomeQueue } from "./ui/outcome";
import { damageFlash } from "./game/damage";
import { aimDir, gunSpot } from "./game/aim";
import { advance } from "./game/fixedStep";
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
import {
  clockText,
  drawButtons,
  duelHud,
  fightPrompt,
  rejectText,
  rejoinFailedText,
  resultText,
} from "./ui/text";
import { nextRejoinAttempt } from "./net/rejoin";

const container = document.getElementById("app")!;
const scene = new GameScene(container);
const controls = new Controls(scene.renderer.domElement);
const hud = new Hud();
const predictor = new Predictor();
const interp = new Interpolator();
const conn = new Connection();

/** The duel waits for a disconnected duelist: no inputs, no movement. */
let paused = false;
/** Own player entity; set only during a duel (first person). */
let myId: NetId | undefined;
let mySide: Color | undefined;
let opponent = "";
/** Latest match state for the status line; clocks count down locally. */
let shown: { phase: PhaseView; toMove: Color; clocks: Clocks; at: number } | undefined;
/** Board of the previous `MatchState`, for animating the next one. */
let lastBoard: Board | null = null;
/** My health in the previous snapshot of this duel, for the damage flash. */
let lastOwnHealth: number | null = null;
/** A finished duel waiting for the state that shows it (plan D6). */
const outcomes = new OutcomeQueue();
/** Own weapon in the current duel (local timing for effects, plan D10). */
let weapon: WeaponModel | null = null;
/** Duelists' health from the latest snapshot (own, enemy). */
let healths = { me: DUEL_HEALTH, enemy: DUEL_HEALTH };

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
  if (!current || !mySide || myId !== undefined || promo) return;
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
  if (e.key !== "Escape" || myId !== undefined) return;
  if (promo) closePromotion(); // cancel the panel, keep the selection
  else sel = escape(sel);
  refreshHighlights();
});
let serverTick = 0;
let rttMs = 0;

hud.onOverlayClick(() => controls.lock());
/** The click-to-play overlay is only for first person (duels). */
const updateOverlay = () => hud.setLocked(controls.locked || myId === undefined);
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
  outcomes.clear();
  hud.hideOutcome();
  resetBoardInput();
  hud.reset();
  scene.clearBoard();
  lastBoard = null;
  current = null;
  refreshHighlights();
  shown = undefined;
  mySide = undefined;
  opponent = "";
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
  outcomes.clear();
  hud.hideOutcome();
  droppedAt = null;
  clearTimeout(retryTimer);
  setToken(null);
  leaveFirstPerson();
  resetBoardInput();
  current = null;
  shown = undefined;
  hud.setButtons("hidden");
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
  if (shown?.phase.type !== "duel" || !rejoinToken || droppedAt !== null) return;
  // Stop sending inputs; the rejoin state restarts the duel view.
  myId = undefined;
  droppedAt = Date.now();
  hud.setStatus("Connection lost, rejoining…");
  scheduleRejoin();
});

conn.onOpen(() => {
  if (rejoinToken) conn.send({ type: "rejoin", token: rejoinToken });
  else conn.send({ type: "join", name: myName });
});
setInterval(() => conn.send({ type: "ping", t: performance.now() }), 1000);

conn.onMessage((msg) => {
  switch (msg.type) {
    case "welcome":
      hud.setStatus("Waiting for opponent…");
      break;
    case "match_started":
      droppedAt = null;
      clearTimeout(retryTimer);
      setToken(msg.rejoin_token);
      mySide = msg.side;
      opponent = msg.opponent_name;
      scene.startBoardView(msg.side);
      break;
    case "match_state":
      scene.setBoard(msg.board, diffMoves(lastBoard, msg.board));
      lastBoard = msg.board;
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
      refreshHighlights();
      hud.setButtons(
        drawButtons({ inMatch: true, phase: msg.phase.type, drawOffer: msg.draw_offer, mySide: mySide ?? "white" }),
      );
      shown = { phase: msg.phase, toMove: msg.side_to_move, clocks: msg.clocks, at: performance.now() };
      // Before the duel-start reset below: the post-duel state consumes the stored outcome (plan D6).
      const outcome = outcomes.state(msg.phase.type, msg.clocks.running, msg.last_move);
      if (outcome) hud.showOutcome(outcome);
      if (msg.phase.type === "duel" && myId === undefined) {
        // Duel starts: first person at our spawn.
        myId = msg.phase.entity_id;
        healths = { me: DUEL_HEALTH, enemy: DUEL_HEALTH };
        weapon = new WeaponModel(msg.phase.weapon);
        lastOwnHealth = null;
        outcomes.clear();
        hud.hideOutcome();
        const me = myRole(msg.phase) === "attacker" ? msg.phase.attacker : msg.phase.defender;
        const them = me === msg.phase.attacker ? msg.phase.defender : msg.phase.attacker;
        hud.setOverlayText(fightPrompt(me.kind, them.kind));
        scene.setDuelOpponent(them);
        scene.setWeapon(msg.phase.weapon.kind);
        scene.enterFirstPerson();
        hud.setCrosshair(true);
        predictor.reset(msg.phase.spawn_pos);
        interp.clear();
        controls.yaw = msg.phase.spawn_yaw;
        controls.pitch = 0;
        updateOverlay();
      } else if (msg.phase.type === "chess" && myId !== undefined) {
        leaveFirstPerson();
      } else if (msg.phase.type === "duel" && msg.phase.waiting_for === null && paused) {
        // Resumed: inputs sent before the pause were dropped by the server.
        predictor.reset(predictor.pos);
      }
      paused = msg.phase.type === "duel" && msg.phase.waiting_for !== null;
      break;
    case "duel_ended":
      if (shown?.phase.type === "duel") {
        const p = shown.phase;
        outcomes.duelEnded({
          winner: msg.winner,
          reason: msg.reason,
          attacker: p.attacker.kind,
          defender: p.defender.kind,
          myRole: myRole(p),
        });
      }
      break;
    case "move_rejected":
      hud.showToast(rejectText(msg.reason));
      // Only clear for a rejection of our own pending move, not a stale one.
      if (pending) {
        pending = false;
        clearSelection();
      }
      break;
    case "rejoin_rejected":
      // Unknown token, or the duel is over: nothing left to rejoin.
      rejoinFailed();
      break;
    case "match_ended":
      outcomes.clear();
      hud.hideOutcome();
      droppedAt = null;
      clearTimeout(retryTimer);
      setToken(null);
      leaveFirstPerson();
      // Keep the final last-move / check highlights on the game-over screen.
      resetBoardInput();
      refreshHighlights();
      current = null;
      shown = undefined;
      hud.setButtons("hidden");
      hud.clearToast();
      hud.setStatus(resultText(msg.result, mySide));
      hud.showGameOver(resultText(msg.result, mySide), playAgain);
      break;
    case "snapshot": {
      serverTick = msg.tick;
      interp.push(msg.entities);
      const me = msg.entities.find((e: EntityState) => e.id === myId);
      if (me) predictor.reconcile(me.pos, msg.ack_input_seq);
      let iHit = false;
      for (const s of msg.shots) {
        if (s.shooter === myId) {
          iHit ||= s.hit !== null; // own tracers were drawn when fired
          continue;
        }
        const target =
          s.hit === null
            ? undefined
            : s.hit === myId
              ? predictor.drawn(lastAlpha)
              : msg.entities.find((e) => e.id === s.hit)?.pos;
        const length = target ? Math.hypot(target[0] - s.origin[0], target[1] + CHEST_HEIGHT - s.origin[1], target[2] - s.origin[2]) : MISS_TRACER;
        scene.tracer(s.origin, s.dir, length);
      }
      if (iHit) hud.showHit();
      for (const e of msg.entities) {
        if (e.id === myId) {
          const flash = damageFlash(lastOwnHealth, e.kind.health);
          if (flash > 0) hud.flashDamage(flash);
          lastOwnHealth = e.kind.health;
          healths.me = e.kind.health;
          weapon?.sync(e.kind.ammo, e.kind.reloading);
        } else healths.enemy = e.kind.health;
      }
      break;
    }
    case "pong":
      rttMs = performance.now() - msg.t;
      break;
    case "error":
      console.warn("server:", msg.message);
      break;
  }
});

const sideName = (c: Color) => (c === "white" ? "White" : "Black");

/** How far a missed shot's tracer reaches (plan D10). */
const MISS_TRACER = 60;
/** Tracers of hits end at the target's chest, this high above its feet. */
const CHEST_HEIGHT = 1;

/** My role in a duel. */
function myRole(phase: Extract<PhaseView, { type: "duel" }>): DuelRole {
  return phase.attacker.color === mySide ? "attacker" : "defender";
}

/** "You are White vs bob · White to move · W 9:58 | B 10:00", live clocks. */
function statusLine(now: number): string | undefined {
  if (!shown || !mySide) return undefined;
  const elapsed = now - shown.at;
  const left = (c: Color) => {
    const base = c === "white" ? shown!.clocks.white_ms : shown!.clocks.black_ms;
    return shown!.clocks.running === c ? base - elapsed : base;
  };
  if (shown.phase.type === "duel") return ""; // the duel HUD takes over (plan D2)
  const turn = `${sideName(shown.toMove)} to move`;
  return `You are ${sideName(mySide)} vs ${opponent} · ${turn} · W ${clockText(left("white"))} | B ${clockText(left("black"))}`;
}

/** The duel HUD's values now, or null outside a duel. */
function duelHudNow(now: number) {
  if (!shown || shown.phase.type !== "duel" || !weapon) return null;
  const p = shown.phase;
  const elapsed = now - shown.at;
  return duelHud({
    attacker: p.attacker,
    defender: p.defender,
    myHealth: healths.me,
    enemyHealth: healths.enemy,
    timeLeftMs: p.waiting_for === null ? p.time_left_ms - elapsed : p.time_left_ms,
    waitingGraceMs: p.grace_ms === null ? null : p.grace_ms - elapsed,
    weapon: { kind: p.weapon.kind, ammo: weapon.ammo, magazine: p.weapon.magazine, reloading: weapon.reloading },
  });
}

/** Back to the board view: stop inputs, drop duel bodies, free the mouse. */
function leaveFirstPerson(): void {
  myId = undefined;
  weapon = null;
  predictor.reset(predictor.pos);
  interp.clear();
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
/** Blend factor of the last drawn frame, for events between frames. */
let lastAlpha = 0;
/** Own shots fired in this frame's ticks, drawn after the tick loop. */
const fired: { yaw: number; pitch: number }[] = [];

function frame(now: number): void {
  const frameStep = advance(acc, now - last);
  acc = frameStep.acc;
  last = now;
  for (let t = 0; t < frameStep.ticks; t++) {
    const canPlay = myId !== undefined && conn.open && !paused && controls.locked;
    if (!canPlay) controls.dropReload(); // R pressed while frozen or unlocked is forgotten
    if (!canPlay) {
      predictor.hold();
    } else {
      const input = controls.sample();
      predictor.apply(input);
      if (weapon?.step(input.fire, input.reload)) fired.push({ yaw: input.yaw, pitch: input.pitch });
      conn.send({ type: "input", ...input });
    }
  }

  lastAlpha = frameStep.alpha;
  if (fired.length > 0) {
    // Effects start where the player is drawn this frame (plan D5).
    const p = predictor.drawn(frameStep.alpha);
    scene.muzzleFlash();
    scene.kick();
    for (const { yaw, pitch } of fired) scene.tracer(gunSpot(p, yaw), aimDir(yaw, pitch), MISS_TRACER);
    fired.length = 0;
  }

  scene.sync(interp.sample(now), myId);
  if (myId !== undefined) scene.setView(predictor.drawn(frameStep.alpha), controls.yaw, controls.pitch);
  scene.render(now);
  const status = statusLine(now);
  if (status !== undefined) hud.setStatus(status);
  hud.setDuelHud(duelHudNow(now));
  hud.setStats({ tick: serverTick, rtt: `${rttMs.toFixed(0)}ms`, connected: conn.open ? "yes" : "no" });
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
