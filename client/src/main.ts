// Entry point: wires network, input, prediction, interpolation and render.
import { Connection } from "./net/connection";
import { TICK_DT, type Color, type EntityState, type NetId } from "./net/protocol";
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
      hud.setStatus(`You are ${msg.side === "white" ? "White" : "Black"} vs ${msg.opponent_name}`);
      break;
    case "match_state":
      scene.setBoard(msg.board);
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
      hud.setStatus("Game over — reload to play again");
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
  hud.setStats({ tick: serverTick, rtt: `${rttMs.toFixed(0)}ms`, connected: conn.open ? "yes" : "no" });
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
