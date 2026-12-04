// The client's view of its match, without DOM or Three.js: server messages
// in, effects and a per-frame view out. It owns the duel's start, pause,
// resume, rejoin and end, the outcome panel's timing, healths, the local
// weapon model and the damage flash. `main.ts` is its adapter: it applies
// the effects to the scene and HUD and draws the view each frame.
import type {
  Arena,
  Board,
  Clocks,
  Color,
  ListedMove,
  NetId,
  Piece,
  PieceKind,
  PhaseView,
  ServerMessage,
  Square,
  Vec3,
  WeaponKind,
} from "../net/protocol";
import { OutcomeQueue, type OutcomeLines } from "../ui/outcome";
import {
  drawButtons,
  duelHud,
  fightPrompt,
  opponentAwayText,
  opponentLabel,
  rejectText,
  resultFor,
  resultText,
  type MatchResult,
  type DrawButtons,
  type DuelHudView,
} from "../ui/text";
import { MAX_SHOT_RANGE } from "./arena";
import { capturedBy } from "./captured";
import { damageFlash } from "./damage";
import { WeaponModel } from "./weapon";
import { tr } from "../i18n/i18n";
import { moveListView, scoreText, type MoveListView } from "./moveList";

type DuelPhase = Extract<PhaseView, { type: "duel" }>;

/** One-shot things the adapter must do. */
export type Effect =
  | {
      type: "matchStarted";
      side: Color;
      rejoinToken: string;
      /** For the match-found splash (plan interface D4). */
      opponentName: string;
      /** The match's **Time control** id (plan time-controls D9). */
      timeControl: string;
      /** Back into a match after a lost connection, not a new one (plan game-audio R4). */
      rejoined: boolean;
    }
  /** A new board to show (`previous` for animating the change). */
  | { type: "board"; board: Board; previous: Board | null }
  | {
      type: "enterDuel";
      entityId: NetId;
      spawnPos: Vec3;
      spawnYaw: number;
      weapon: WeaponKind;
      opponent: Piece;
      /** Our own piece: its trait drives prediction (plan traits D3). */
      myPiece: PieceKind;
      prompt: string;
      /** The duel's arena: the predictor collides with it, the scene draws it. */
      arena: Arena;
      /** The capture's square for the **Duel intro** on a fresh duel (plan duel-board-animations D7); null to cut
       * straight in (a rejoin into a running duel, a practice). */
      intro: Square | null;
    }
  /** A paused duel runs again: inputs sent before the pause were dropped. */
  | { type: "resumed" }
  | { type: "leaveDuel" }
  | { type: "outcome"; lines: OutcomeLines }
  | { type: "hideOutcome" }
  | { type: "damage"; strength: number }
  | { type: "hitMarker" }
  /** An enemy shot's tracer, as long as the server says it flew (plan arena D5). */
  | { type: "enemyShot"; origin: Vec3; dir: Vec3; length: number; weapon: WeaponKind }
  /** The enemy's muzzle flash: once per snapshot, at its first shot (plan gunfire-effects D15). */
  | { type: "enemyFlash"; origin: Vec3; dir: Vec3; weapon: WeaponKind }
  /** Where a shot ended on the arena or the opponent (D9); `weapon` is the shooter's. */
  | {
      type: "impact";
      at: Vec3;
      dir: Vec3;
      weapon: WeaponKind;
      on: { type: "world" } | { type: "body"; side: Color };
      /** The server shot's start and length, for the impact's arrival time and surface (plan bullet-effects D3, D5). */
      origin: Vec3;
      length: number;
      /** The shot was mine (its tracer started at fire time). */
      mine: boolean;
    }
  | { type: "toast"; text: string }
  | { type: "gameOver"; text: string; record: { won: number; lost: number }; result: MatchResult; mated: Color | null }
  /** A duel of mine ended (plan game-audio D7). */
  | { type: "duelEnded"; won: boolean }
  /** A **Practice range** session runs (plan practice-range D14). */
  | { type: "practiceStarted"; piece: PieceKind; arena: string }
  | { type: "practiceStats"; shots: number; hits: number; lastTtkMs: number | null; bestTtkMs: number | null }
  | { type: "practiceEnded" };

/** One player's board-view card (plan hud, D3). */
export interface PlayerCardView {
  name: string;
  side: Color;
  /** This side is to move. */
  toMove: boolean;
  /** This side's king is in check. */
  checked: boolean;
  /** The locally-counted chess clock is under 30 s. */
  lowTime: boolean;
  clockMs: number;
  /** Pieces this side has captured, piece value descending. */
  captured: PieceKind[];
}

export interface MatchView {
  /** The rejoin line while rejoining; "" in a duel; null = clear the line (plan hud, D12). */
  status: string | null;
  /** The board-view player cards; null outside the chess phase. */
  cards: { white: PlayerCardView; black: PlayerCardView } | null;
  /** The duel HUD, or null outside a duel. */
  duelHud: DuelHudView | null;
  buttons: DrawButtons;
  /** The **Move list** (plan move-list D12): in the chess phase and after the match ends; null in a duel, while rejoining, in practice. */
  moveList: MoveListView | null;
}


/** A duel state with at least this much countdown left is a fresh start: it gets the **Duel intro** (plan
 * duel-board-animations D7); less is a rejoin or a resend, cut straight in. */
const INTRO_FROM_COUNTDOWN_MS = 2500;

export class ClientMatch {
  private _myId: NetId | undefined;
  private _paused = false;
  /** Own duel body; set only while in first person. */
  get myId(): NetId | undefined {
    return this._myId;
  }
  /** The duel waits for a disconnected duelist. */
  get paused(): boolean {
    return this._paused;
  }
  /** The duel countdown runs at `now`: a running duel whose countdown has time left (plan duel-countdown D7). */
  countingDown(now: number): boolean {
    const left = this.countdownLeft(now);
    return left !== null && left > 0;
  }

  /**
   * Duel countdown left at `now` (ms, ≤ 0 once over), from the latest duel
   * state; null when that state had none, is paused or is not a duel (D8).
   * Also the sound director's countdown input (plan game-audio D11).
   */
  countdownLeft(now: number): number | null {
    const s = this.shown;
    if (!s || s.phase.type !== "duel" || s.phase.waiting_for !== null || s.phase.countdown_ms <= 0) return null;
    return s.phase.countdown_ms - (now - s.at);
  }
  /** Duels won and lost so far this match (a copy). */
  get record(): { won: number; lost: number } {
    return { ...this.tally };
  }
  /** My side, once the match has started. */

  get mySide(): Color | undefined {
    return this._mySide;
  }
  /** Our socket dropped in a duel and we are trying to rejoin. */
  private rejoining = false;
  private _practice = false;
  /** In a **Practice range** session (plan practice-range D14). */
  get practice(): boolean {
    return this._practice;
  }
  private _mySide: Color | undefined;
  private opponentName = "";
  /** Own display name for the player card; set by the adapter on match start (plan hud, D3). */
  private myName = "";
  private shown:
    | {
        phase: PhaseView;
        toMove: Color;
        clocks: Clocks;
        drawOffer: Color | null;
        check: Color | null;
        /** The opponent's away budget left when this state arrived (plan reconnect D8). */
        awayMs: number | null;
        at: number;
      }
    | undefined;
  private lastBoard: Board | null = null;
  private outcomes = new OutcomeQueue();
  private weapon: WeaponModel | null = null;
  /** This duel's guns and the opponent's side, for shot effects (plan gunfire-effects D15). */
  private gunfire: { mine: WeaponKind; theirs: WeaponKind; theirSide: Color } | null = null;
  /** From the latest snapshot; null until the duel's first one. */
  private healths: { me: number | null; enemy: number | null } = { me: null, enemy: null };
  private ammo: number | null = null;
  /** Duels won and lost this match, for the game over screen (plan interface D6). */
  private tally = { won: 0, lost: 0 };
  /** The match these are about, once one has started. */
  private matchId: string | null = null;
  /** The latest **Move list** from the server; null until this match's first state (plan move-list D13). */
  private moves: ListedMove[] | null = null;
  /** The score once the match has ended. */
  private score: string | null = null;

  receive(msg: ServerMessage, now: number): Effect[] {
    switch (msg.type) {
      case "match_started": {
        // A different match (a rematch) starts clean; the same id is a rejoin (plan rematch D15).
        if (this.matchId !== null && msg.match_id !== this.matchId) this.reset();
        this.matchId = msg.match_id;
        const rejoined = this.rejoining;
        this.rejoining = false;
        this._mySide = msg.side;
        this.opponentName = opponentLabel(msg.opponent_name, msg.opponent_bot);
        return [
          {
            type: "matchStarted",
            side: msg.side,
            rejoinToken: msg.rejoin_token,
            opponentName: this.opponentName,
            timeControl: msg.time_control,
            rejoined,
          },
        ];
      }
      case "match_state":
        return this.onState(msg, now);
      case "practice_started":
        // A practice is a duel with no match around it (plan practice-range D14).
        this.reset();
        this._practice = true;
        this._mySide = "white";
        this.opponentName = tr().flow.dummy;
        return [{ type: "practiceStarted", piece: msg.piece, arena: msg.arena }];
      case "practice_stats":
        return [{ type: "practiceStats", shots: msg.shots, hits: msg.hits, lastTtkMs: msg.last_ttk_ms, bestTtkMs: msg.best_ttk_ms }];
      case "practice_ended": {
        const fx = this.leaveDuel();
        this.shown = undefined;
        this._practice = false;
        fx.push({ type: "practiceEnded" });
        return fx;
      }
      case "duel_ended": {
        const p = this.duelPhase();
        if (p) {
          const won = this.myRole(p) === msg.winner;
          if (won) this.tally.won += 1;
          else this.tally.lost += 1;
          this.outcomes.duelEnded({
            winner: msg.winner,
            reason: msg.reason,
            attacker: p.attacker.kind,
            defender: p.defender.kind,
            myRole: this.myRole(p),
          });
          return [{ type: "duelEnded", won }];
        }
        return [];
      }
      case "snapshot":
        return this.onSnapshot(msg);
      case "move_rejected":
        return [{ type: "toast", text: rejectText(msg.reason) }];
      case "match_ended": {
        this.score = scoreText(msg.result);
        const fx: Effect[] = [{ type: "hideOutcome" }];
        this.outcomes.clear();
        fx.push(...this.leaveDuel()); // leaving first person is harmless when not in it
        this.shown = undefined;
        fx.push({
          type: "gameOver",
          text: resultText(msg.result, this._mySide),
          record: { ...this.tally },
          result: resultFor(msg.result, this._mySide),
          // The checkmated side, whose king falls over on the board (plan duel-board-animations D10).
          mated: msg.result.reason === "checkmate" && msg.result.winner ? (msg.result.winner === "white" ? "black" : "white") : null,
        });
        return fx;
      }
      case "match_aborted": {
        // **No result**: the server restarted (plan server-restart D11).
        const fx: Effect[] = [{ type: "hideOutcome" }];
        this.outcomes.clear();
        fx.push(...this.leaveDuel());
        this.shown = undefined;
        fx.push({ type: "gameOver", text: tr().flow.noResultRestart, record: { ...this.tally }, result: "drawn", mated: null });
        return fx;
      }
      default:
        return [];
    }
  }

  /**
   * The socket closed. True if the client should try to rejoin (only a
   * duel is worth it); inputs stop until the rejoin's duel state arrives.
   */
  socketClosed(): void {
    // Rejoined in either phase (plan reconnect D15); a duel's id is forgotten.
    if (this.duelPhase() !== null) this._myId = undefined;
    // A practice cannot be rejoined (plan practice-range D6).
    if (this._practice) return;
    this.rejoining = true;
  }

  /** One sampled own input: true if the local weapon fires (effects only; the server decides). */
  pull(fire: boolean, reload: boolean): boolean {
    return this.weapon?.step(fire, reload) ?? false;
  }

  /** Forget the match (Play again, failed rejoin). */
  reset(): void {
    this._practice = false;
    this._myId = undefined;
    this._paused = false;
    this.rejoining = false;
    this._mySide = undefined;
    this.opponentName = "";
    this.myName = "";
    this.shown = undefined;
    this.lastBoard = null;
    this.outcomes.clear();
    this.weapon = null;
    this.tally = { won: 0, lost: 0 };
    this.matchId = null;
    this.moves = null;
    this.score = null;
  }

  /** Own display name, wired by the adapter where the match starts (plan hud, D3). */
  setName(name: string): void {
    this.myName = name;
  }

  /** What to show at `now` (clocks and timers count down locally). */
  view(now: number): MatchView {
    const s = this.shown;
    const moveList = this.moveList();
    if (this.rejoining) return { status: tr().flow.rejoining, cards: null, duelHud: null, buttons: "hidden", moveList };
    if (!s || !this._mySide) return { status: null, cards: null, duelHud: null, buttons: "hidden", moveList };
    const elapsed = now - s.at;
    // No draw or resign-confirm controls in practice (plan practice-range D14).
    const buttons = this._practice ? "hidden" : drawButtons({ inMatch: true, phase: s.phase.type, drawOffer: s.drawOffer, mySide: this._mySide });
    if (s.phase.type === "duel") return { status: "", cards: null, duelHud: this.hud(s.phase, s.awayMs, elapsed, now), buttons, moveList };
    const left = (c: Color) => {
      const base = c === "white" ? s.clocks.white_ms : s.clocks.black_ms;
      return s.clocks.running === c ? base - elapsed : base;
    };
    // Player cards carry the old status line's information (plan hud, D1/D12).
    // `shown` and `lastBoard` are written together in onState; a chess phase implies both.
    const board = this.lastBoard;
    if (!board) return { status: null, cards: null, duelHud: null, buttons, moveList };
    const captured = capturedBy(board);
    const card = (side: Color): PlayerCardView => {
      const clockMs = Math.max(0, left(side));
      return {
        name: side === this._mySide ? this.myName : this.opponentName,
        side,
        toMove: s.toMove === side,
        checked: s.check === side,
        lowTime: clockMs < 30_000,
        clockMs,
        captured: captured[side],
      };
    };
    const status = s.awayMs === null ? null : opponentAwayText(s.awayMs - elapsed);
    return { status, cards: { white: card("white"), black: card("black") }, duelHud: null, buttons, moveList };
  }

  /** The **Move list** to show now (plan move-list D12). */
  private moveList(): MoveListView | null {
    if (this.rejoining || this._practice || this.moves === null) return null;
    if (this.shown?.phase.type === "duel") return null;
    return moveListView(this.moves, this.score, tr().moves.letters);
  }

  private onState(msg: Extract<ServerMessage, { type: "match_state" }>, now: number): Effect[] {
    const fx: Effect[] = [{ type: "board", board: msg.board, previous: this.lastBoard }];
    this.lastBoard = msg.board;
    this.moves = msg.moves; // practice sends none, and `moveList()` hides it there anyway
    this.shown = {
      phase: msg.phase,
      toMove: msg.side_to_move,
      clocks: msg.clocks,
      drawOffer: msg.draw_offer,
      check: msg.check,
      awayMs: msg.opponent_away_ms ?? null,
      at: now,
    };
    // Before any duel-start reset: the post-duel state shows the stored outcome.
    const outcome = this.outcomes.state(msg.phase.type, msg.clocks.running, msg.last_move);
    const p = msg.phase;
    if (p.type === "duel" && this.myId === undefined) {
      fx.push({ type: "hideOutcome" }, this.enterDuel(p));
    } else if (p.type === "chess" && this.myId !== undefined) {
      fx.push(...this.leaveDuel());
    } else if (p.type === "duel" && p.waiting_for === null && this.paused) {
      fx.push({ type: "resumed" });
    }
    if (outcome) fx.push({ type: "outcome", lines: outcome });
    this._paused = p.type === "duel" && p.waiting_for !== null;
    return fx;
  }

  private enterDuel(p: DuelPhase): Effect {
    this._myId = p.entity_id;
    this.healths = { me: null, enemy: null };
    this.ammo = null;
    this.weapon = new WeaponModel(p.weapon);
    this.outcomes.clear();
    const me = this.myRole(p) === "attacker" ? p.attacker : p.defender;
    const them = me === p.attacker ? p.defender : p.attacker;
    this.gunfire = { mine: p.weapon.kind, theirs: p.enemy_weapon.kind, theirSide: them.color };
    return {
      type: "enterDuel",
      entityId: p.entity_id,
      spawnPos: p.spawn_pos,
      spawnYaw: p.spawn_yaw,
      weapon: p.weapon.kind,
      opponent: them,
      myPiece: me.kind,
      prompt: fightPrompt(me.kind, them.kind),
      arena: p.arena,
      intro: p.capture_square && p.countdown_ms >= INTRO_FROM_COUNTDOWN_MS ? p.capture_square : null,
    };
  }

  private leaveDuel(): Effect[] {
    this._practice = false;
    this._myId = undefined;
    this.weapon = null;
    this.gunfire = null;
    this._paused = false;
    return [{ type: "leaveDuel" }];
  }

  private onSnapshot(msg: Extract<ServerMessage, { type: "snapshot" }>): Effect[] {
    const fx: Effect[] = [];
    let iHit = false;
    let flashed = false;
    const gun = this.gunfire;
    for (const s of msg.shots) {
      const mine = s.shooter === this.myId;
      if (mine) {
        iHit ||= s.hit !== null; // own tracers were drawn when fired
      } else {
        fx.push({ type: "enemyShot", origin: s.origin, dir: s.dir, length: s.length, weapon: gun?.theirs ?? "pistol" });
        if (gun && !flashed) {
          fx.push({ type: "enemyFlash", origin: s.origin, dir: s.dir, weapon: gun.theirs });
          flashed = true;
        }
      }
      // Impacts (D9): none on me (the damage flash shows it) or where nothing was struck.
      if (!gun || s.hit === this.myId || (s.hit === null && s.length >= MAX_SHOT_RANGE)) continue;
      const at: Vec3 = [0, 1, 2].map((i) => s.origin[i] + s.dir[i] * s.length) as Vec3;
      fx.push({
        type: "impact",
        at,
        dir: s.dir,
        weapon: mine ? gun.mine : gun.theirs,
        on: s.hit === null ? { type: "world" } : { type: "body", side: gun.theirSide },
        origin: s.origin,
        length: s.length,
        mine,
      });
    }
    if (iHit) fx.push({ type: "hitMarker" });
    for (const e of msg.entities) {
      if (e.id === this.myId) {
        const strength = damageFlash(this.healths.me, e.kind.health);
        if (strength > 0) fx.push({ type: "damage", strength });
        this.healths.me = e.kind.health;
        this.ammo = e.kind.ammo;
        this.weapon?.sync(e.kind.ammo, e.kind.reloading);
      } else {
        this.healths.enemy = e.kind.health;
      }
    }
    // A downed dummy is out of the snapshots: no enemy health (practice-range C5).
    if (this._practice && this.myId !== undefined && !msg.entities.some((e) => e.id !== this.myId && e.kind.type === "player")) this.healths.enemy = null;
    return fx;
  }

  private hud(p: DuelPhase, awayMs: number | null, elapsed: number, now: number): DuelHudView | null {
    if (!this.weapon) return null;
    const view = duelHud({
      attacker: p.attacker,
      defender: p.defender,
      myHealth: this.healths.me,
      enemyHealth: this.healths.enemy,
      // The time limit runs after the countdown (plan duel-countdown D8).
      timeLeftMs: p.waiting_for === null ? p.time_left_ms - Math.max(0, elapsed - p.countdown_ms) : p.time_left_ms,
      // The seat is lost at whichever runs out first: the grace or the away budget (plan reconnect D12).
      waitingGraceMs: p.grace_ms === null ? null : Math.min(p.grace_ms, awayMs ?? Infinity) - elapsed,
      countdownMs: this.countdownLeft(now),
      weapon: {
        kind: p.weapon.kind,
        ammo: this.ammo === null ? null : this.weapon.ammo,
        magazine: p.weapon.magazine,
        reloadProgress: this.weapon.reloadProgress,
      },
    });
    // No time limit in practice: no timer (plan practice-range D10).
    return this._practice ? { ...view, timer: "", urgent: false } : view;
  }

  private duelPhase(): DuelPhase | null {
    return this.shown?.phase.type === "duel" ? this.shown.phase : null;
  }

  private myRole(p: DuelPhase) {
    return p.attacker.color === this._mySide ? ("attacker" as const) : ("defender" as const);
  }
}
