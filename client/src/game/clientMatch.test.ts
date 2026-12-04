import { describe, expect, test } from "vitest";
import type { Board, ChessMove, Clocks, Color, EntityState, PhaseView, PieceKind, ServerMessage, ShotEvent } from "../net/protocol";
import { ClientMatch, type Effect } from "./clientMatch";

const empty: Board = Array.from({ length: 8 }, () => Array(8).fill(null));
const pistol = { kind: "pistol", interval_ticks: 12, magazine: 8, reload_ticks: 45 } as const;
const clocks = (running: Clocks["running"]): Clocks => ({ white_ms: 600_000, black_ms: 600_000, running });
const d5capture: ChessMove = { from: { file: 4, rank: 3 }, to: { file: 3, rank: 4 }, promotion: null };

const BACK: PieceKind[] = ["rook", "knight", "bishop", "queen", "king", "bishop", "knight", "rook"];

/** The standard starting position (player-card fixtures). */
function initial(): Board {
  const b: Board = empty.map((row) => [...row]);
  for (let f = 0; f < 8; f++) {
    b[0][f] = { color: "white", kind: BACK[f] };
    b[1][f] = { color: "white", kind: "pawn" };
    b[6][f] = { color: "black", kind: "pawn" };
    b[7][f] = { color: "black", kind: BACK[f] };
  }
  return b;
}

function duelPhase(over: Partial<Extract<PhaseView, { type: "duel" }>> = {}): PhaseView {
  return {
    type: "duel",
    attacker: { color: "white", kind: "bishop" },
    defender: { color: "black", kind: "pawn" },
    arena: { name: "placeholder", spawns: [[0, 0, -20], [0, 0, 20]], boxes: [], ramps: [] },
    entity_id: 1,
    spawn_pos: [0, 0, -20],
    spawn_yaw: Math.PI,
    time_left_ms: 60_000,
    countdown_ms: 0,
    waiting_for: null,
    grace_ms: null,
    weapon: pistol,
    enemy_weapon: pistol,
    ...over,
  };
}

function state(
  phase: PhaseView,
  running: Clocks["running"] = null,
  lastMove: ChessMove | null = null,
  board: Board = empty,
  over: Partial<Extract<ServerMessage, { type: "match_state" }>> = {},
): ServerMessage {
  return {
    type: "match_state",
    phase,
    board,
    side_to_move: "black",
    clocks: clocks(running),
    legal_moves: [],
    draw_offer: null,
    check: null,
    last_move: lastMove,
    opponent_away_ms: null,
    moves: [],
    ...over,
  };
}

function player(id: number, health: number, ammo = 8): EntityState {
  return { id, kind: { type: "player", name: `p${id}`, health, ammo, reloading: false }, pos: [0, 0, id], vel: [0, 0, 0], on_ground: true, ability: { cooldown: 0, active: 0, dir: [0, 0], air_jump_used: false, held: false }, yaw: 0, pose: { hop: 0, forward: 0, right: 0, squash: 0 } };
}

function snapshot(entities: EntityState[], shots: ShotEvent[] = []): ServerMessage {
  return { type: "snapshot", tick: 1, ack_input_seq: 0, entities, shots };
}

const types = (effects: Effect[]) => effects.map((e) => e.type);

/** White, paired with bob, now in a bishop-takes-pawn duel. */
function inDuel(): ClientMatch {
  const m = new ClientMatch();
  m.receive({ type: "match_started", match_id: "m", side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }, 0);
  m.receive(state({ type: "chess" }, "white"), 0);
  m.receive(state(duelPhase()), 0);
  return m;
}

describe("ClientMatch", () => {
  test("match start sets the side and the board view", () => {
    const m = new ClientMatch();
    const fx = m.receive({ type: "match_started", match_id: "m", side: "black", opponent_name: "al", rejoin_token: "tok", time_control: "3+2" }, 0);
    expect(fx).toContainEqual({ type: "matchStarted", side: "black", rejoinToken: "tok", opponentName: "al", timeControl: "3+2", rejoined: false });
    expect(m.view(0).status).toBeNull();
    m.setName("me");
    m.receive(state({ type: "chess" }, "white"), 0);
    // The player cards carry the old status line's information (plan hud, D12).
    expect(m.view(2_000).status).toBeNull();
    expect(m.view(2_000).cards?.black).toMatchObject({ name: "me", toMove: true });
    expect(m.view(2_000).cards?.white).toMatchObject({ name: "al", toMove: false, clockMs: 598_000 });
  });

  test("a bot opponent is named by its difficulty on the splash and its card (plan bot D9)", () => {
    const m = new ClientMatch();
    const fx = m.receive(
      { type: "match_started", match_id: "m", side: "white", opponent_name: "Bot", rejoin_token: "t", time_control: "3+2", opponent_bot: "hard" },
      0,
    );
    expect(fx).toContainEqual(expect.objectContaining({ type: "matchStarted", opponentName: "Bot (Hard)" }));
    m.receive(state({ type: "chess" }, "white"), 0);
    expect(m.view(0).cards?.black).toMatchObject({ name: "Bot (Hard)" });
  });

  test("I1: a fresh duel opens with an intro on its capture square; a rejoin into a running one does not", () => {
    const fresh = new ClientMatch();
    fresh.receive({ type: "match_started", match_id: "m", side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }, 0);
    const d5 = { file: 3, rank: 4 };
    const fx = fresh.receive(state(duelPhase({ countdown_ms: 3000, capture_square: d5 })), 0);
    expect(fx).toContainEqual(expect.objectContaining({ type: "enterDuel", intro: d5 }));
    const late = new ClientMatch();
    late.receive({ type: "match_started", match_id: "m", side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }, 0);
    const fx2 = late.receive(state(duelPhase({ countdown_ms: 1200, capture_square: d5 })), 0);
    expect(fx2).toContainEqual(expect.objectContaining({ type: "enterDuel", intro: null }));
  });

  test("a duel start enters first person with everything it needs", () => {
    const m = new ClientMatch();
    m.receive({ type: "match_started", match_id: "m", side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }, 0);
    const fx = m.receive(state(duelPhase()), 0);
    expect(fx).toContainEqual({
      type: "enterDuel",
      entityId: 1,
      spawnPos: [0, 0, -20],
      spawnYaw: Math.PI,
      weapon: "pistol",
      opponent: { color: "black", kind: "pawn" },
      myPiece: "bishop",
      prompt: "Click to fight — your bishop vs their pawn",
      arena: { name: "placeholder", spawns: [[0, 0, -20], [0, 0, 20]], boxes: [], ramps: [] },
      intro: null,
    });
    expect(m.myId).toBe(1);
    expect(m.view(0).status).toBe("");
    expect(m.view(0).duelHud?.banner).toEqual({
      attacker: { color: "white", kind: "bishop" },
      defender: { color: "black", kind: "pawn" },
    });
  });

  test("health and ammo show a dash until the duel's first snapshot", () => {
    const m = inDuel();
    expect(m.view(0).duelHud).toMatchObject({
      myHealth: null,
      enemyHealth: null,
      weapon: { kind: "pistol", name: "Pistol", ammo: null, magazine: 8, reloadProgress: null },
    });
    m.receive(snapshot([player(1, 92, 7), player(2, 60)]), 0);
    expect(m.view(0).duelHud).toMatchObject({
      myHealth: 92,
      enemyHealth: 60,
      weapon: { kind: "pistol", name: "Pistol", ammo: 7, magazine: 8 },
    });
  });

  test("a rejoin restarts the duel view without flashing full health", () => {
    const m = inDuel();
    m.receive(snapshot([player(1, 40, 3), player(2, 60)]), 0);
    m.socketClosed();
    expect(m.myId).toBeUndefined();
    m.receive({ type: "match_started", match_id: "m", side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }, 0);
    const fx = m.receive(state(duelPhase()), 0);
    expect(types(fx)).toContain("enterDuel");
    expect(m.view(0).duelHud).toMatchObject({
      myHealth: null,
      weapon: { kind: "pistol", name: "Pistol", ammo: null, magazine: 8, reloadProgress: null },
    });
  });

  test("while rejoining, the status line says so until the match is back", () => {
    const m = inDuel();
    m.socketClosed();
    expect(m.view(0).status).toBe("Connection lost, rejoining…");
    expect(m.view(0).cards).toBeNull();
    m.receive({ type: "match_started", match_id: "m", side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }, 0);
    m.receive(state(duelPhase()), 0);
    expect(m.view(0).status).toBe("");
  });

  test("C3 an away opponent shows on the status line, counting down; back, the line clears", () => {
    const m = new ClientMatch();
    m.receive({ type: "match_started", match_id: "m", side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }, 0);
    m.receive(state({ type: "chess" }, "white", null, empty, { opponent_away_ms: 45_000 }), 1_000);
    expect(m.view(3_200).status).toBe("Opponent disconnected — forfeits in 43 s");
    expect(m.view(3_200).cards).not.toBeNull();
    m.receive(state({ type: "chess" }, "white"), 4_000);
    expect(m.view(4_000).status).toBeNull();
  });

  test("C5 the duel's waiting countdown is the sooner of the grace and the away budget", () => {
    const m = inDuel();
    m.receive(state(duelPhase({ waiting_for: "black", grace_ms: 15_000 }), null, null, empty, { opponent_away_ms: 5_000 }), 0);
    expect(m.view(0).duelHud?.timer).toBe("Waiting for opponent 0:05");
    m.receive(state(duelPhase({ waiting_for: "black", grace_ms: 15_000 }), null, null, empty, { opponent_away_ms: 50_000 }), 0);
    expect(m.view(0).duelHud?.timer).toBe("Waiting for opponent 0:15");
  });

  test("a socket closed in the chess phase is rejoined too (plan reconnect D15)", () => {
    const m = new ClientMatch();
    m.receive({ type: "match_started", match_id: "m", side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }, 0);
    m.receive(state({ type: "chess" }, "white"), 0);
    m.socketClosed();
    expect(m.view(0).status).toBe("Connection lost, rejoining…");
  });

  test("losing health flashes, but not on the duel's first snapshot", () => {
    const m = inDuel();
    expect(types(m.receive(snapshot([player(1, 100), player(2, 100)]), 0))).not.toContain("damage");
    expect(m.receive(snapshot([player(1, 82), player(2, 100)]), 0)).toContainEqual({ type: "damage", strength: 0.45 });
  });

  test("my hits flash the hit marker once; enemy shots draw tracers", () => {
    const m = inDuel();
    const mine: ShotEvent = { shooter: 1, origin: [0, 1.7, -20], dir: [0, 0, 1], hit: 2, damage: 8, length: 39.6 };
    const theirs: ShotEvent = { shooter: 2, origin: [0, 1.7, 20], dir: [0, 0, -1], hit: null, damage: 0, length: 100 };
    const fx = m.receive(snapshot([player(1, 100), player(2, 92)], [mine, mine, theirs]), 0);
    expect(fx.filter((e) => e.type === "hitMarker")).toHaveLength(1);
    expect(fx).toContainEqual({ type: "enemyShot", origin: [0, 1.7, 20], dir: [0, 0, -1], length: 100, weapon: "pistol" });
  });

  test("an enemy shot's tracer uses the server's length, hits included", () => {
    const m = inDuel();
    const atMe: ShotEvent = { shooter: 2, origin: [0, 1.7, 20], dir: [0, 0, -1], hit: 1, damage: 8, length: 39.6 };
    expect(m.receive(snapshot([player(1, 92), player(2, 100)], [atMe]), 0)).toContainEqual({
      type: "enemyShot",
      origin: [0, 1.7, 20],
      dir: [0, 0, -1],
      length: 39.6,
      weapon: "pistol",
    });
  });

  describe("gunfire effects (plan gunfire-effects M1)", () => {
    const shotgun = { kind: "shotgun", interval_ticks: 50, magazine: 6, reload_ticks: 90 } as const;
    /** White (entity 1, a pistol) against a black shotgun (entity 2). */
    const duel = () => {
      const m = new ClientMatch();
      m.receive({ type: "match_started", match_id: "m", side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }, 0);
      m.receive(state(duelPhase({ enemy_weapon: shotgun })), 0);
      return m;
    };
    const pellet = (over: Partial<ShotEvent> = {}): ShotEvent => ({
      shooter: 2,
      origin: [0, 1.7, 20],
      dir: [0, 0, -1],
      hit: null,
      damage: 0,
      length: 12,
      ...over,
    });
    const ofType = <T extends Effect["type"]>(fx: Effect[], t: T) => fx.filter((e): e is Extract<Effect, { type: T }> => e.type === t);

    test("a shotgun volley: a tracer and an impact per pellet, one flash", () => {
      const fx = duel().receive(snapshot([player(1, 100), player(2, 100)], Array.from({ length: 8 }, () => pellet())), 0);
      expect(ofType(fx, "enemyShot")).toHaveLength(8);
      expect(ofType(fx, "enemyFlash")).toEqual([{ type: "enemyFlash", origin: [0, 1.7, 20], dir: [0, 0, -1], weapon: "shotgun" }]);
      const impacts = ofType(fx, "impact");
      expect(impacts).toHaveLength(8);
      expect(impacts[0]).toEqual({
        type: "impact",
        at: [0, 1.7, 8],
        dir: [0, 0, -1],
        weapon: "shotgun",
        on: { type: "world" },
        origin: [0, 1.7, 20],
        length: 12,
        mine: false,
      });
      expect(ofType(fx, "enemyShot")[0].weapon).toBe("shotgun");
    });

    test("my hit on the opponent: a body impact in their colour, no enemy tracer or flash, the hit marker", () => {
      const mine = pellet({ shooter: 1, origin: [0, 1.7, -20], dir: [0, 0, 1], hit: 2, damage: 15, length: 39.6 });
      const fx = duel().receive(snapshot([player(1, 100), player(2, 85)], [mine]), 0);
      expect(ofType(fx, "impact")).toEqual([
        { type: "impact", at: [0, 1.7, 19.6], dir: [0, 0, 1], weapon: "pistol", on: { type: "body", side: "black" }, origin: [0, 1.7, -20], length: 39.6, mine: true },
      ]);
      expect(ofType(fx, "enemyShot")).toHaveLength(0);
      expect(ofType(fx, "enemyFlash")).toHaveLength(0);
      expect(ofType(fx, "hitMarker")).toHaveLength(1);
    });

    test("an enemy shot that hit me, or that hit nothing at full range, leaves no impact", () => {
      const fx = duel().receive(
        snapshot([player(1, 92), player(2, 100)], [pellet({ hit: 1, damage: 8 }), pellet({ length: 100 })]),
        0,
      );
      expect(ofType(fx, "impact")).toHaveLength(0);
      expect(ofType(fx, "enemyShot")).toHaveLength(2);
    });

    test("my shotgun-style volley on the opponent: a body impact per pellet, my own weapon, one hit marker", () => {
      const m = new ClientMatch();
      m.receive({ type: "match_started", match_id: "m", side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }, 0);
      m.receive(state(duelPhase({ weapon: shotgun })), 0);
      const mine = pellet({ shooter: 1, origin: [0, 1.7, -20], dir: [0, 0, 1], hit: 2, damage: 8, length: 39.6 });
      const fx = m.receive(snapshot([player(1, 100), player(2, 36)], Array.from({ length: 8 }, () => mine)), 0);
      const impacts = ofType(fx, "impact");
      expect(impacts).toHaveLength(8);
      for (const i of impacts) expect(i).toMatchObject({ weapon: "shotgun", on: { type: "body", side: "black" } });
      expect(ofType(fx, "enemyFlash")).toHaveLength(0);
      expect(ofType(fx, "hitMarker")).toHaveLength(1);
    });

    test("my miss: a world impact with my weapon where it struck, none at full range", () => {
      const fx = duel().receive(
        snapshot([player(1, 100), player(2, 100)], [
          pellet({ shooter: 1, origin: [0, 1.7, -20], dir: [0, 0, 1], length: 12 }),
          pellet({ shooter: 1, origin: [0, 1.7, -20], dir: [0, 0, 1], length: 100 }),
        ]),
        0,
      );
      expect(ofType(fx, "impact")).toEqual([
        { type: "impact", at: [0, 1.7, -8], dir: [0, 0, 1], weapon: "pistol", on: { type: "world" }, origin: [0, 1.7, -20], length: 12, mine: true },
      ]);
    });

    test("after the duel ends, shots leave no flash or impact", () => {
      const m = duel();
      m.receive(state({ type: "chess" }, "black"), 0);
      const fx = m.receive(snapshot([], [pellet()]), 0);
      expect(ofType(fx, "enemyFlash")).toHaveLength(0);
      expect(ofType(fx, "impact")).toHaveLength(0);
    });

    test("outside a duel: no flash or impact", () => {
      const m = new ClientMatch();
      m.receive({ type: "match_started", match_id: "m", side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }, 0);
      const fx = m.receive(snapshot([], [pellet()]), 0);
      expect(ofType(fx, "enemyFlash")).toHaveLength(0);
      expect(ofType(fx, "impact")).toHaveLength(0);
    });
  });

  test("a pause and a resume", () => {
    const m = inDuel();
    m.receive(state(duelPhase({ waiting_for: "black", grace_ms: 15_000 })), 0);
    expect(m.paused).toBe(true);
    expect(m.view(3_000).duelHud?.timer).toBe("Waiting for opponent 0:12");
    const fx = m.receive(state(duelPhase()), 5_000);
    expect(m.paused).toBe(false);
    expect(types(fx)).toContain("resumed");
  });

  test("the duel timer counts down locally", () => {
    const m = inDuel();
    expect(m.view(18_000).duelHud?.timer).toBe("0:42");
  });

  test("duel end: back to the board, then the outcome panel", () => {
    const m = inDuel();
    m.receive({ type: "duel_ended", winner: "attacker", reason: "eliminated", attacker_health: 100, defender_health: 0 }, 0);
    const fx = m.receive(state({ type: "chess" }, "black", d5capture), 0);
    expect(types(fx)).toContain("leaveDuel");
    expect(fx).toContainEqual({
      type: "outcome",
      lines: { headline: "Duel won — eliminated", board: "Your bishop took the pawn on d5." },
    });
    expect(m.myId).toBeUndefined();
  });

  test("a capture that ends the game shows game over, never the outcome panel", () => {
    const m = inDuel();
    m.receive({ type: "duel_ended", winner: "defender", reason: "eliminated", attacker_health: 0, defender_health: 100 }, 0);
    expect(types(m.receive(state({ type: "chess" }, null, d5capture), 0))).not.toContain("outcome");
    const fx = m.receive({ type: "match_ended", result: { winner: "black", reason: "king_lost_duel" } }, 0);
    expect(fx).toContainEqual({ type: "gameOver", mated: null, text: "You lose — king lost its duel", record: { won: 0, lost: 1 }, result: "lost" });
    expect(types(fx)).toContain("hideOutcome");
  });

  // F2 (plan server-restart D11)
  test("a match aborted by a restart shows game over with no result", () => {
    const m = inDuel();
    const fx = m.receive({ type: "match_aborted" }, 0);
    expect(fx).toContainEqual({ type: "gameOver", mated: null, text: "No result — the server restarted", record: { won: 0, lost: 0 }, result: "drawn" });
    expect(m.myId).toBeUndefined();
  });

  test("the game over effect carries the duel tally, reset zeroes it", () => {
    const m = inDuel();
    // Win one (I am the attacker), lose one.
    m.receive({ type: "duel_ended", winner: "attacker", reason: "eliminated", attacker_health: 100, defender_health: 0 }, 0);
    m.receive(state({ type: "chess" }, "black", d5capture), 0);
    m.receive(state(duelPhase()), 0);
    m.receive({ type: "duel_ended", winner: "defender", reason: "timeout", attacker_health: 10, defender_health: 80 }, 0);
    // The tally so far, for a connection lost mid-match (plan client-flow D17).
    expect(m.record).toEqual({ won: 1, lost: 1 });
    const fx = m.receive({ type: "match_ended", result: { winner: "white", reason: "checkmate" } }, 0);
    expect(fx).toContainEqual({ type: "gameOver", mated: "black", text: "You win — checkmate", record: { won: 1, lost: 1 }, result: "won" });
    // A fresh match counts from zero.
    m.reset();
    m.receive({ type: "match_started", match_id: "m", side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }, 0);
    m.receive(state({ type: "chess" }, "white"), 0);
    const fresh = m.receive({ type: "match_ended", result: { winner: "black", reason: "resignation" } }, 0);
    expect(fresh).toContainEqual({ type: "gameOver", mated: null, text: "You lose — resignation", record: { won: 0, lost: 0 }, result: "lost" });
  });

  test("a duel_ended outside a duel phase does not count", () => {
    const m = new ClientMatch();
    m.receive({ type: "match_started", match_id: "m", side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }, 0);
    m.receive(state({ type: "chess" }, "white"), 0);
    // Stray duel_ended with no duel in view: the tally stays zero.
    m.receive({ type: "duel_ended", winner: "attacker", reason: "eliminated", attacker_health: 100, defender_health: 0 }, 0);
    const fx = m.receive({ type: "match_ended", result: { winner: "black", reason: "resignation" } }, 0);
    expect(fx).toContainEqual({ type: "gameOver", mated: null, text: "You lose — resignation", record: { won: 0, lost: 0 }, result: "lost" });
  });

  test("match end during a duel leaves first person", () => {
    const m = inDuel();
    const fx = m.receive({ type: "match_ended", result: { winner: "white", reason: "opponent_left" } }, 0);
    expect(types(fx)).toEqual(expect.arrayContaining(["leaveDuel", "gameOver"]));
    expect(m.myId).toBeUndefined();
    expect(m.view(0).duelHud).toBeNull();
  });

  test("a new duel closes an open outcome panel", () => {
    const m = inDuel();
    m.receive({ type: "duel_ended", winner: "attacker", reason: "timeout", attacker_health: 90, defender_health: 80 }, 0);
    m.receive(state({ type: "chess" }, "black", d5capture), 0);
    expect(types(m.receive(state(duelPhase()), 0))).toContain("hideOutcome");
  });

  test("own trigger pulls follow the local weapon model", () => {
    const m = inDuel();
    expect(m.pull(true, false)).toBe(true);
    expect(m.pull(true, false)).toBe(false); // interval
    expect(new ClientMatch().pull(true, false)).toBe(false); // no duel
  });

  test("draw buttons follow the state; hidden in a duel", () => {
    const m = new ClientMatch();
    m.receive({ type: "match_started", match_id: "m", side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }, 0);
    m.receive(state({ type: "chess" }, "white"), 0);
    expect(m.view(0).buttons).toBe("offer");
    m.receive(state(duelPhase()), 0);
    expect(m.view(0).buttons).toBe("hidden");
  });

  test("a move rejection is a toast", () => {
    const m = new ClientMatch();
    expect(m.receive({ type: "move_rejected", reason: "not_your_turn" }, 0)).toContainEqual({ type: "toast", text: "Not your turn" });
  });

  describe("player cards (plan hud)", () => {
    /** White (named me) vs bob, in the chess phase on `board`. */
    function chessMatch(board: Board = initial(), side: Color = "white"): ClientMatch {
      const m = new ClientMatch();
      m.setName("me");
      m.receive({ type: "match_started", match_id: "m", side, opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }, 0);
      m.receive(state({ type: "chess" }, "white", null, board), 0);
      return m;
    }

    test("V1: both cards carry names, to-move, clocks and captured lists; status is null", () => {
      const board = initial();
      board[0][1] = null; // my knight was taken
      board[6][3] = null; // my bishop took a pawn
      const view = chessMatch(board).view(2_000);
      expect(view.status).toBeNull();
      expect(view.cards?.white).toEqual({
        name: "me",
        side: "white",
        toMove: false,
        checked: false,
        lowTime: false,
        clockMs: 598_000,
        captured: ["pawn"],
      });
      expect(view.cards?.black).toEqual({
        name: "bob",
        side: "black",
        toMove: true,
        checked: false,
        lowTime: false,
        clockMs: 600_000,
        captured: ["knight"],
      });
    });

    test("names sit by side, not by seat", () => {
      const view = chessMatch(initial(), "black").view(0);
      expect(view.cards?.white.name).toBe("bob");
      expect(view.cards?.black.name).toBe("me");
    });

    test("lowTime is false at exactly 30 s and true just below", () => {
      const m = chessMatch();
      m.receive(state({ type: "chess" }, "white", null, initial(), { clocks: { white_ms: 30_000, black_ms: 600_000, running: "white" } }), 0);
      expect(m.view(0).cards?.white.lowTime).toBe(false);
      expect(m.view(1).cards?.white.lowTime).toBe(true);
      expect(m.view(1).cards?.black.lowTime).toBe(false);
    });

    test("the checked card follows match_state.check", () => {
      const m = chessMatch();
      m.receive(state({ type: "chess" }, "white", null, initial(), { check: "black" }), 0);
      expect(m.view(0).cards?.black.checked).toBe(true);
      expect(m.view(0).cards?.white.checked).toBe(false);
    });

    test("V3: no cards in a duel; the duel HUD carries urgent and reload progress", () => {
      const m = chessMatch();
      expect(m.view(0).cards).not.toBeNull();
      m.receive(state(duelPhase()), 0);
      const view = m.view(0);
      expect(view.cards).toBeNull();
      expect(view.duelHud?.urgent).toBe(false);
      m.pull(false, true); // start a reload locally
      expect(m.view(0).duelHud?.weapon.reloadProgress).toBeCloseTo(0, 5);
    });

    test("urgent only in the last 10 s of a running duel", () => {
      const m = inDuel();
      expect(m.view(0).duelHud?.urgent).toBe(false);
      m.receive(state(duelPhase({ time_left_ms: 10_000 })), 0);
      expect(m.view(0).duelHud?.urgent).toBe(true);
      m.receive(state(duelPhase({ time_left_ms: 9_000, waiting_for: "black", grace_ms: 15_000 })), 0);
      expect(m.view(0).duelHud?.urgent).toBe(false);
    });
  });

  describe("duel countdown (plan duel-countdown)", () => {
    test("C2: counting down while the countdown received has time left, never paused or in chess", () => {
      const m = inDuel();
      m.receive(state(duelPhase({ countdown_ms: 3_000 })), 0);
      expect(m.countingDown(2_999)).toBe(true);
      expect(m.countingDown(3_000)).toBe(false);
      m.receive(state(duelPhase({ countdown_ms: 3_000, waiting_for: "black", grace_ms: 15_000 })), 0);
      expect(m.countingDown(0)).toBe(false);
      m.receive(state({ type: "chess" }), 0);
      expect(m.countingDown(0)).toBe(false);
    });

    test("C3: 3, 2, 1 (seconds left rounded up), then Fight! for 0.5 s", () => {
      const m = inDuel();
      m.receive(state(duelPhase({ countdown_ms: 3_000 })), 0);
      const at = (t: number) => m.view(t).duelHud?.countdown;
      expect([at(0), at(1), at(1_000), at(2_999)]).toEqual(["3", "3", "2", "1"]);
      expect([at(3_000), at(3_499), at(3_500)]).toEqual(["Fight!", "Fight!", null]);
    });

    test("C4: no countdown received, no Fight!", () => {
      const m = inDuel();
      m.receive(state(duelPhase({ countdown_ms: 0 })), 0);
      expect(m.view(0).duelHud?.countdown).toBeNull();
    });

    test("C5: the time left is frozen at 1:00 while counting down", () => {
      const m = inDuel();
      m.receive(state(duelPhase({ countdown_ms: 3_000, time_left_ms: 60_000 })), 0);
      expect(m.view(2_000).duelHud?.timer).toBe("1:00");
      expect(m.view(4_000).duelHud?.timer).toBe("0:59");
    });

    test("C6: never shown while paused (the waiting line shows)", () => {
      const m = inDuel();
      m.receive(state(duelPhase({ countdown_ms: 3_000, waiting_for: "black", grace_ms: 15_000 })), 0);
      expect(m.view(0).duelHud?.countdown).toBeNull();
      expect(m.view(0).duelHud?.timer).toBe("Waiting for opponent 0:15");
    });
  });

  test("reset forgets the match", () => {
    const m = inDuel();
    m.reset();
    expect(m.myId).toBeUndefined();
    expect(m.view(0)).toEqual({ status: null, cards: null, duelHud: null, buttons: "hidden", moveList: null });
  });
});

describe("sound hooks (plan game-audio D7, D8, R4, R6)", () => {
  const started = { type: "match_started", match_id: "m", side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" } as const;

  test("M-a: a duel's end tells whether I won it", () => {
    const won = inDuel(); // white attacks: I am the attacker
    expect(won.receive({ type: "duel_ended", winner: "attacker", reason: "eliminated", attacker_health: 100, defender_health: 0 }, 0)).toContainEqual({
      type: "duelEnded",
      won: true,
    });
    const lost = inDuel();
    expect(lost.receive({ type: "duel_ended", winner: "defender", reason: "timeout", attacker_health: 10, defender_health: 80 }, 0)).toContainEqual({
      type: "duelEnded",
      won: false,
    });
  });

  test("M-a: a duel_ended with no duel in view says nothing", () => {
    const m = new ClientMatch();
    m.receive(started, 0);
    m.receive(state({ type: "chess" }, "white"), 0);
    const fx = m.receive({ type: "duel_ended", winner: "attacker", reason: "eliminated", attacker_health: 100, defender_health: 0 }, 0);
    expect(types(fx)).not.toContain("duelEnded");
  });

  test("M-b: game over carries the result from my side", () => {
    const cases: [Color | null, string, "won" | "lost" | "drawn"][] = [
      ["white", "checkmate", "won"],
      ["black", "checkmate", "lost"],
      [null, "stalemate", "drawn"],
      ["white", "opponent_left", "won"],
    ];
    for (const [winner, reason, result] of cases) {
      const m = new ClientMatch();
      m.receive(started, 0);
      const fx = m.receive({ type: "match_ended", result: { winner, reason } } as ServerMessage, 0);
      const over = fx.find((e) => e.type === "gameOver");
      expect(over && "result" in over ? over.result : undefined, `${winner} ${reason}`).toBe(result);
    }
  });

  test("M-c: a rejoin's match start says it is a rejoin", () => {
    const m = new ClientMatch();
    const first = m.receive(started, 0).find((e) => e.type === "matchStarted");
    expect(first && "rejoined" in first ? first.rejoined : undefined).toBe(false);
    m.socketClosed();
    const again = m.receive(started, 0).find((e) => e.type === "matchStarted");
    expect(again && "rejoined" in again ? again.rejoined : undefined).toBe(true);
  });
});

describe("match boundary (plan rematch F7)", () => {
  const start = (id: string) =>
    ({ type: "match_started", match_id: id, side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }) as const;
  const win = { type: "duel_ended", winner: "attacker", reason: "eliminated", attacker_health: 100, defender_health: 0 } as const;

  test("a different match id starts clean; the same id (a rejoin) keeps the tally", () => {
    const m = inDuel();
    m.receive(win, 0);
    expect(m.record).toEqual({ won: 1, lost: 0 });
    m.socketClosed();
    m.receive(start("m"), 0);
    expect(m.record).toEqual({ won: 1, lost: 0 });
    m.receive({ type: "match_ended", result: { winner: "white", reason: "resignation" } }, 0);
    m.receive(start("m2"), 0);
    expect(m.record).toEqual({ won: 0, lost: 0 });
    const over = m.receive({ type: "match_ended", result: { winner: "black", reason: "resignation" } }, 0).find((e) => e.type === "gameOver");
    expect(over && "record" in over ? over.record : undefined).toEqual({ won: 0, lost: 0 });
  });
});

describe("practice range (plan practice-range C1–C6)", () => {
  const started: ServerMessage = { type: "practice_started", piece: "rook", arena: "crossroads" };
  const practicePhase = () =>
    duelPhase({ attacker: { color: "white", kind: "rook" }, time_left_ms: 0, countdown_ms: 0 });

  function practicing(): ClientMatch {
    const m = new ClientMatch();
    m.receive(started, 0);
    m.receive(state(practicePhase()), 0);
    return m;
  }

  test("C1 practice_started, then the duel state, enters first person against the dummy", () => {
    const m = new ClientMatch();
    expect(m.receive(started, 0)).toEqual([{ type: "practiceStarted", piece: "rook", arena: "crossroads" }]);
    const fx = m.receive(state(practicePhase()), 0);
    expect(fx).toContainEqual(expect.objectContaining({ type: "enterDuel", myPiece: "rook", opponent: { color: "black", kind: "pawn" } }));
    expect(m.practice).toBe(true);
    expect(m.myId).toBe(1);
  });

  test("C2 practice_stats become an effect", () => {
    const m = practicing();
    expect(m.receive({ type: "practice_stats", shots: 12, hits: 7, last_ttk_ms: 1240, best_ttk_ms: null }, 0)).toEqual([
      { type: "practiceStats", shots: 12, hits: 7, lastTtkMs: 1240, bestTtkMs: null },
    ]);
  });

  test("C3 practice_ended leaves first person", () => {
    const m = practicing();
    const fx = m.receive({ type: "practice_ended" }, 0);
    expect(fx).toContainEqual({ type: "leaveDuel" });
    expect(fx).toContainEqual({ type: "practiceEnded" });
    expect([m.myId, m.practice]).toEqual([undefined, false]);
  });

  test("C4 no timer, no draw buttons and no outcome panel in practice", () => {
    const m = new ClientMatch();
    m.receive(started, 0);
    const fx = m.receive(state(practicePhase()), 0);
    expect(fx.some((e) => e.type === "outcome")).toBe(false);
    const v = m.view(5_000);
    expect(v.duelHud).toMatchObject({ timer: "", urgent: false });
    expect(v.buttons).toBe("hidden");
  });

  test("C5 a snapshot without the dummy (it is down) shows no enemy health", () => {
    const m = practicing();
    m.receive(snapshot([player(1, 100, 8), player(2, 40)]), 0);
    expect(m.view(0).duelHud?.enemyHealth).toBe(40);
    expect(() => m.receive(snapshot([player(1, 100, 8)]), 0)).not.toThrow();
    expect(m.view(0).duelHud?.enemyHealth).toBeNull();
  });

  test("C6 a dropped socket in practice arms no rejoin; reset clears practice", () => {
    const m = practicing();
    m.socketClosed();
    expect(m.view(0).status).not.toBe("Connection lost, rejoining…");
    expect(m.myId).toBeUndefined();
    m.reset();
    expect(m.practice).toBe(false);
  });
});

describe("move list (plan move-list C1–C5)", () => {
  const start = (id: string) =>
    ({ type: "match_started", match_id: id, side: "white", opponent_name: "bob", rejoin_token: "t", time_control: "10+0" }) as const;
  const moves = [
    { san: "e4", duel: null },
    { san: "d5", duel: null },
    { san: "exd5", duel: "won" },
  ] as const;
  const chess = () => state({ type: "chess" }, "black", null, initial(), { moves: [...moves] });
  const started = () => {
    const m = new ClientMatch();
    m.receive(start("m"), 0);
    m.receive(chess(), 0);
    return m;
  };

  test("C1 a chess state shows its moves, paired, with no score", () => {
    const list = started().view(0).moveList;
    expect(list?.count).toBe(3);
    expect(list?.score).toBe(null);
    expect(list?.rows[1]).toEqual({ number: 2, white: { text: "exd5", mark: "won" }, black: null });
  });

  test("C2 hidden in a duel, back in the chess phase", () => {
    const m = started();
    m.receive(state(duelPhase(), null, null, initial(), { moves: [...moves] }), 0);
    expect(m.view(0).moveList).toBe(null);
    m.receive(chess(), 0);
    expect(m.view(0).moveList?.count).toBe(3);
  });

  test("C3 after the match ends it stays, with the score; reset clears it", () => {
    const m = started();
    m.receive({ type: "match_ended", result: { winner: "black", reason: "resignation" } }, 0);
    expect(m.view(0).moveList?.score).toBe("0-1");
    expect(m.view(0).moveList?.count).toBe(3);
    m.reset();
    expect(m.view(0).moveList).toBe(null);
  });

  test("C4 hidden while rejoining and in practice", () => {
    const m = started();
    m.socketClosed();
    expect(m.view(0).moveList).toBe(null);
    const p = new ClientMatch();
    p.receive({ type: "practice_started", piece: "rook", arena: "crossroads" }, 0);
    p.receive(state({ type: "chess" }), 0);
    expect(p.view(0).moveList).toBe(null);
  });

  test("C5 a rematch starts with an empty list and no score", () => {
    const m = started();
    m.receive({ type: "match_ended", result: { winner: null, reason: "draw_agreement" } }, 0);
    expect(m.view(0).moveList?.score).toBe("½-½");
    m.receive(start("m2"), 0);
    expect(m.view(0).moveList).toBe(null);
    m.receive(state({ type: "chess" }, "white", null, initial()), 0);
    expect(m.view(0).moveList).toEqual({ rows: [], count: 0, score: null });
  });
});
