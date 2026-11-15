// Entry point: wires network, input, prediction, interpolation and render.
import { Connection } from "./net/connection";
import {
  TICK_DT,
  type Clocks,
  type Color,
  type EntityState,
  type GameResult,
  type NetId,
  type PhaseView,
  type ResultReason,
} from "./net/protocol";
import { Controls } from "./input/controls";
import { Predictor } from "./game/prediction";
import { Interpolator } from "./game/interpolation";
import { GameScene } from "./render/scene";
import { Hud } from "./ui/hud";

const container = document.getElementById("app")!;
const scene = new GameScene(container);
const controls = new Controls(scene.renderer.domElement);
const hud = new Hud();
const predictor = new Predictor();
const interp = new Interpolator();
const conn = new Connection();

/** Own player entity; set only during a duel (first person). */
let myId: NetId | undefined;
let mySide: Color | undefined;
let opponent = "";
/** Latest match state for the status line; clocks count down locally. */
let shown: { phase: PhaseView; toMove: Color; clocks: Clocks; at: number } | undefined;
let serverTick = 0;
let rttMs = 0;

hud.onOverlayClick(() => controls.lock());
/** The click-to-play overlay is only for first person (duels). */
const updateOverlay = () => hud.setLocked(controls.locked || myId === undefined);
document.addEventListener("pointerlockchange", updateOverlay);
updateOverlay();

conn.onOpen(() => {
  conn.send({ type: "join", name: `player-${Math.floor(Math.random() * 1000)}` });
  setInterval(() => conn.send({ type: "ping", t: performance.now() }), 1000);
});

conn.onMessage((msg) => {
  switch (msg.type) {
    case "welcome":
      hud.setStatus("Waiting for opponent…");
      break;
    case "match_started":
      mySide = msg.side;
      opponent = msg.opponent_name;
      break;
    case "match_state":
      scene.setBoard(msg.board);
      shown = { phase: msg.phase, toMove: msg.side_to_move, clocks: msg.clocks, at: performance.now() };
      if (msg.phase.type === "duel" && myId === undefined) {
        // Duel starts: first person at our spawn.
        myId = msg.phase.entity_id;
        predictor.reset(msg.phase.spawn_pos);
        interp.clear();
        controls.yaw = msg.phase.spawn_yaw;
        controls.pitch = 0;
        updateOverlay();
      } else if (msg.phase.type === "chess" && myId !== undefined) {
        leaveFirstPerson();
      }
      break;
    case "move_rejected":
      console.warn("move rejected:", msg.reason);
      break;
    case "match_ended":
      leaveFirstPerson();
      shown = undefined;
      hud.setStatus(`${resultText(msg.result)} — reload to play again`);
      break;
    case "snapshot": {
      serverTick = msg.tick;
      interp.push(msg.entities);
      const me = msg.entities.find((e: EntityState) => e.id === myId);
      if (me) predictor.reconcile(me.pos, msg.ack_input_seq);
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

const REASON_TEXT: Record<ResultReason, string> = {
  checkmate: "checkmate",
  king_capture: "king captured",
  king_lost_duel: "king lost its duel",
  stalemate: "stalemate",
  threefold_repetition: "threefold repetition",
  fifty_move_rule: "fifty-move rule",
  bare_kings: "only kings left",
  opponent_left: "opponent left",
  resignation: "resignation",
  timeout: "time",
  draw_agreement: "agreement",
};

function resultText(r: GameResult): string {
  const why = REASON_TEXT[r.reason];
  if (r.winner === null) return `Draw — ${why}`;
  return r.winner === mySide ? `You win — ${why}` : `You lose — ${why}`;
}

const sideName = (c: Color) => (c === "white" ? "White" : "Black");

function clockText(ms: number): string {
  const s = Math.max(0, Math.ceil(ms / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

/** "You are White vs bob · White to move · W 9:58 | B 10:00", live clocks. */
function statusLine(now: number): string | undefined {
  if (!shown || !mySide) return undefined;
  const elapsed = now - shown.at;
  const left = (c: Color) => {
    const base = c === "white" ? shown!.clocks.white_ms : shown!.clocks.black_ms;
    return shown!.clocks.running === c ? base - elapsed : base;
  };
  const turn =
    shown.phase.type === "duel"
      ? `Duel: ${sideName(shown.phase.attacker.color)} ${shown.phase.attacker.kind} vs ${sideName(shown.phase.defender.color)} ${shown.phase.defender.kind}`
      : `${sideName(shown.toMove)} to move`;
  return `You are ${sideName(mySide)} vs ${opponent} · ${turn} · W ${clockText(left("white"))} | B ${clockText(left("black"))}`;
}

/** Back to the board view: stop inputs, drop duel bodies, free the mouse. */
function leaveFirstPerson(): void {
  myId = undefined;
  predictor.reset(predictor.pos);
  interp.clear();
  scene.sync([]);
  if (document.pointerLockElement) document.exitPointerLock();
  updateOverlay();
}

// Fixed-rate input/prediction step, matching the server tick.
let acc = 0;
let last = performance.now();

function frame(now: number): void {
  acc += Math.min(0.25, (now - last) / 1000);
  last = now;
  while (acc >= TICK_DT) {
    acc -= TICK_DT;
    if (myId !== undefined && conn.open) {
      const input = controls.sample();
      predictor.apply(input);
      conn.send({ type: "input", ...input });
    }
  }

  scene.sync(interp.sample(now), myId);
  if (myId !== undefined) scene.setView(predictor.pos, controls.yaw, controls.pitch);
  else if (mySide) scene.setOverview(mySide);
  scene.render();
  const status = statusLine(now);
  if (status) hud.setStatus(status);
  hud.setStats({ tick: serverTick, rtt: `${rttMs.toFixed(0)}ms`, connected: conn.open ? "yes" : "no" });
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
