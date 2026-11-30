import { describe, expect, test } from "vitest";
import type { DuelEndReason, DuelRole, GameResult, PieceKind, ResultReason, WeaponKind } from "../net/protocol";
import { opponentLabel, howToPlayControls, overlayText, leaderboardView, duelNotation, duelRows, openMatchText, accountRecordText, homeTiles, ratingText, historyRow, memberSinceText, opponentAwayText, playedText, winRateText, ammoText, bannerText, drawButtons, duelEndedText, duelHud, elapsedText, fightPrompt, pieceGlyph, recordText, rejectText, rejoinFailedText, resultText, traitHud, traitName, weaponName } from "./text";
import type { DuelEntry, HistoryEntry, MatchDetail } from "../net/history";
import { DASH_COOLDOWN, readyAbility, type AbilityState } from "../game/movement";

const r = (winner: GameResult["winner"], reason: ResultReason): GameResult => ({ winner, reason });

describe("resultText", () => {
  test("win, loss and draw from the player's side", () => {
    expect(resultText(r("white", "checkmate"), "white")).toBe("You win — checkmate");
    expect(resultText(r("white", "checkmate"), "black")).toBe("You lose — checkmate");
    expect(resultText(r(null, "stalemate"), "white")).toBe("Draw — stalemate");
  });

  test("every reason has its wording", () => {
    const words: Record<ResultReason, string> = {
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
    for (const [reason, word] of Object.entries(words)) {
      expect(resultText(r("black", reason as ResultReason), "black")).toBe(`You win — ${word}`);
    }
  });
});

test("rejectText", () => {
  expect(rejectText("illegal")).toBe("Illegal move");
  expect(rejectText("not_your_turn")).toBe("Not your turn");
  expect(rejectText("wrong_phase")).toBe("Wait for the duel to end");
});

describe("pieceGlyph", () => {
  test("filled glyph per kind, both sides use the same set", () => {
    const glyphs: Record<PieceKind, string> = {
      king: "♚",
      queen: "♛",
      rook: "♜",
      bishop: "♝",
      knight: "♞",
      pawn: "♟",
    };
    for (const [kind, glyph] of Object.entries(glyphs)) {
      expect(pieceGlyph(kind as PieceKind)).toBe(glyph);
    }
  });
});

describe("weaponName and ammoText", () => {
  test("weapon name per kind", () => {
    const names: Record<WeaponKind, string> = {
      pistol: "Pistol",
      shotgun: "Shotgun",
      smg: "SMG",
      assault_rifle: "Assault rifle",
      heavy: "LMG",
    };
    for (const [kind, name] of Object.entries(names)) {
      expect(weaponName(kind as WeaponKind)).toBe(name);
    }
  });

  test("ammoText keeps the dash convention for unknown ammo", () => {
    expect(ammoText(7, 8)).toBe("7/8");
    expect(ammoText(0, 8)).toBe("0/8");
    expect(ammoText(null, 8)).toBe("–/8");
  });
});

describe("drawButtons", () => {
  const base = { inMatch: true, phase: "chess" as const, drawOffer: null, mySide: "white" as const };
  test("hidden outside a match and during a duel", () => {
    expect(drawButtons({ ...base, inMatch: false })).toBe("hidden");
    expect(drawButtons({ ...base, phase: "duel" })).toBe("hidden");
  });
  test("offer, pending or answer by who offered", () => {
    expect(drawButtons(base)).toBe("offer");
    expect(drawButtons({ ...base, drawOffer: "white" })).toBe("pending");
    expect(drawButtons({ ...base, drawOffer: "black" })).toBe("answer");
  });
});

describe("duelHud", () => {
  const weapon = { kind: "pistol", ammo: 7, magazine: 8, reloadProgress: null } as const;
  const base = {
    attacker: { color: "white", kind: "bishop" },
    defender: { color: "black", kind: "pawn" },
    myHealth: 80,
    enemyHealth: 60,
    timeLeftMs: 42_000,
    waitingGraceMs: null,
    countdownMs: null,
    weapon,
  } as const;

  test("matchup pieces, time, healths and structured weapon", () => {
    expect(duelHud(base)).toEqual({
      banner: { attacker: { color: "white", kind: "bishop" }, defender: { color: "black", kind: "pawn" } },
      timer: "0:42",
      urgent: false,
      countdown: null,
      myHealth: 80,
      enemyHealth: 60,
      weapon: { kind: "pistol", name: "Pistol", ammo: 7, magazine: 8, reloadProgress: null },
    });
  });

  test("the banner's text form uses glyphs (plan hud, C6)", () => {
    expect(bannerText(base.attacker, base.defender)).toBe("♝ vs ♟");
  });

  test("the duel countdown: whole seconds rounded up, then Fight! for 0.5 s (plan duel-countdown D8)", () => {
    const at = (countdownMs: number | null) => duelHud({ ...base, countdownMs }).countdown;
    expect([at(3_000), at(2_001), at(1), at(0), at(-499), at(-500), at(null)]).toEqual([
      "3",
      "3",
      "1",
      "Fight!",
      "Fight!",
      null,
      null,
    ]);
  });

  test("a paused duel shows the grace countdown, never urgent", () => {
    expect(duelHud({ ...base, waitingGraceMs: 12_000 })).toMatchObject({
      timer: "Waiting for opponent 0:12",
      urgent: false,
    });
  });

  test("urgent only in the last 10 s of a running duel (C7)", () => {
    expect(duelHud({ ...base, timeLeftMs: 10_000 }).urgent).toBe(true);
    expect(duelHud({ ...base, timeLeftMs: 10_001 }).urgent).toBe(false);
    expect(duelHud({ ...base, timeLeftMs: 0 }).urgent).toBe(true);
  });

  test("reloading reports progress; out-of-range healths clamp; time floors at 0:00", () => {
    const hud = duelHud({
      ...base,
      myHealth: -5,
      enemyHealth: 140,
      weapon: { ...weapon, ammo: null, reloadProgress: 0.4 },
    });
    expect(hud.weapon).toEqual({ kind: "pistol", name: "Pistol", ammo: null, magazine: 8, reloadProgress: 0.4 });
    expect(duelHud({ ...base, timeLeftMs: -250 }).timer).toBe("0:00");
    expect([hud.myHealth, hud.enemyHealth]).toEqual([0, 100]);
  });
});

describe("duelEndedText", () => {
  const ended = (winner: DuelRole, reason: DuelEndReason) => ({ winner, reason });
  test("won or lost from my role", () => {
    expect(duelEndedText(ended("attacker", "eliminated"), "attacker")).toBe("Duel won — eliminated");
    expect(duelEndedText(ended("attacker", "eliminated"), "defender")).toBe("Duel lost — eliminated");
  });
  test("reasons", () => {
    expect(duelEndedText(ended("defender", "timeout"), "defender")).toBe("Duel won — time up");
    expect(duelEndedText(ended("defender", "abandoned"), "defender")).toBe("Duel won — opponent didn't return");
  });
});

describe("rejoinFailedText", () => {
  test("wording", () => {
    expect(rejoinFailedText()).toBe("Could not rejoin the match");
  });
});

describe("fightPrompt", () => {
  test("names both pieces", () => {
    expect(fightPrompt("bishop", "pawn")).toBe("Click to fight — your bishop vs their pawn");
  });
});

describe("recordText", () => {
  test("duel tally wording", () => {
    expect(recordText({ won: 2, lost: 1 })).toBe("Duels: 2 won · 1 lost");
    expect(recordText({ won: 0, lost: 3 })).toBe("Duels: 0 won · 3 lost");
  });
});

describe("elapsedText", () => {
  test("floor-based m:ss", () => {
    expect(elapsedText(0)).toBe("0:00");
    expect(elapsedText(999)).toBe("0:00");
    expect(elapsedText(61_000)).toBe("1:01");
    expect(elapsedText(600_000)).toBe("10:00");
  });
});

describe("traitHud (plan traits D12, C2)", () => {
  const ability = (over: Partial<AbilityState>): AbilityState => ({ ...readyAbility(), ...over });

  test("names every trait", () => {
    expect((["charge", "double_jump", "diagonal_dash", "sprint", "dash", "blink"] as const).map(traitName)).toEqual([
      "Charge",
      "Double jump",
      "Diagonal dash",
      "Sprint",
      "Dash",
      "Blink",
    ]);
  });

  test("a running dash: not ready, full cooldown left, active", () => {
    expect(traitHud("dash", ability({ cooldown: DASH_COOLDOWN, active: 5 }))).toEqual({
      name: "Dash",
      ready: false,
      cooldown: 1,
      active: true,
    });
    const later = traitHud("dash", ability({ cooldown: DASH_COOLDOWN - 1 }));
    expect(later.cooldown).toBeCloseTo((DASH_COOLDOWN - 1) / DASH_COOLDOWN, 6);
    expect(later.active).toBe(false);
  });

  test("ready once the cooldown is over", () => {
    expect(traitHud("blink", ability({}))).toEqual({ name: "Blink", ready: true, cooldown: null, active: false });
  });

  test("the knight's spent air jump is not ready, with no cooldown ring", () => {
    expect(traitHud("double_jump", ability({ airJumpUsed: true }))).toMatchObject({ ready: false, cooldown: null });
  });

  test("the rook holding the key is sprinting", () => {
    expect(traitHud("sprint", ability({ held: true }))).toMatchObject({ ready: true, active: true, cooldown: null });
  });
});

describe("historyRow (plan history-screen T1)", () => {
  const win: HistoryEntry = {
    id: "1",
    color: "white",
    opponent: { name: "trinity", account: true },
    result: "win",
    reason: "checkmate",
    rating_before: 1200,
    rating_after: 1216,
    started_at: "2026-11-21T14:00:00Z",
    finished_at: "2026-11-21T14:30:05Z",
    time_control: "3+2",
  };

  test("a win against an account", () => {
    expect(historyRow(win, "UTC")).toEqual({
      badge: "W",
      tone: "win",
      opponent: "trinity",
      guest: false,
      reason: "checkmate",
      rating: "+16 → 1216",
      when: "21 Nov, 14:30",
      control: "Blitz 3 + 2",
      detail: "checkmate · Blitz 3 + 2",
    });
    expect(historyRow({ ...win, time_control: "9+9" }, "UTC").control).toBe("9+9");
  });

  test("a loss, a draw and a guest opponent", () => {
    const loss = historyRow({ ...win, result: "loss", rating_after: 1192 }, "UTC");
    expect([loss.badge, loss.tone, loss.rating]).toEqual(["L", "loss", "-8 → 1192"]);
    const draw = historyRow({ ...win, result: "draw", reason: "draw_agreement", rating_after: 1200 }, "UTC");
    expect([draw.badge, draw.tone, draw.rating, draw.reason]).toEqual(["D", "draw", "0 → 1200", "agreement"]);
    expect(historyRow({ ...win, opponent: { name: "bob", account: false } }, "UTC").guest).toBe(true);
  });

  test("who left, resigned or ran out of time is told from the player's side", () => {
    const said = (result: HistoryEntry["result"], reason: ResultReason) =>
      historyRow({ ...win, result, reason }, "UTC").reason;
    expect(said("win", "opponent_left")).toBe("opponent left");
    expect(said("loss", "opponent_left")).toBe("you left");
    expect(said("win", "resignation")).toBe("opponent resigned");
    expect(said("loss", "resignation")).toBe("you resigned");
    expect(said("win", "timeout")).toBe("opponent ran out of time");
    expect(said("loss", "timeout")).toBe("you ran out of time");
    expect(said("loss", "king_lost_duel")).toBe("king lost its duel");
  });

  test("a missing rating shows a dash", () => {
    expect(historyRow({ ...win, rating_before: null }, "UTC").rating).toBe("—");
    expect(historyRow({ ...win, rating_after: null }, "UTC").rating).toBe("—");
  });

  test("dates read the same on every ICU, midnight is 00, time zones apply", () => {
    const at = (finished_at: string, tz = "UTC") => historyRow({ ...win, finished_at }, tz).when;
    expect(at("2026-01-03T00:05:00Z")).toBe("3 Jan, 00:05");
    expect(at("2026-09-09T23:59:00Z")).toBe("9 Sep, 23:59");
    expect(at("2026-09-09T23:59:00Z", "Asia/Tokyo")).toBe("10 Sep, 08:59");
  });
});

describe("hub numbers (plan player-hub P4)", () => {
  test("a record is wins, losses and draws, losses never below zero", () => {
    expect(accountRecordText({ matches_played: 19, matches_won: 12, matches_drawn: 2 })).toBe("12 W · 5 L · 2 D");
    expect(accountRecordText({ matches_played: 1, matches_won: 1, matches_drawn: 1 })).toBe("1 W · 0 L · 1 D");
  });

  test("the win rate is a rounded whole percent, or a dash before any match", () => {
    expect(winRateText({ matches_played: 19, matches_won: 12 })).toBe("63%");
    expect(winRateText({ matches_played: 8, matches_won: 1 })).toBe("13%");
    expect(winRateText({ matches_played: 4, matches_won: 4 })).toBe("100%");
    expect(winRateText({ matches_played: 4, matches_won: 0 })).toBe("0%");
    expect(winRateText({ matches_played: 0, matches_won: 0 })).toBe("—");
  });

  test("member since is the UTC month and year", () => {
    expect(memberSinceText("2026-11-21T10:00:00Z")).toBe("Nov 2026");
    expect(memberSinceText("2026-12-31T23:30:00Z")).toBe("Dec 2026");
    expect(memberSinceText("2027-01-01T00:30:00+02:00")).toBe("Dec 2026");
  });

  test("matches played, singular and plural", () => {
    expect(playedText(1)).toBe("1 match played");
    expect(playedText(19)).toBe("19 matches played");
    expect(playedText(0)).toBe("0 matches played");
  });
});

describe("homeTiles (plan menu-redesign D13)", () => {
  const profile = { username: "neo", member_since: "2026-11-01T00:00:00Z", rating: 1234, matches_played: 10, matches_won: 6, matches_drawn: 2, provisional: false };
  const cached = { username: "neo", rating: 1200, matches_played: 9, matches_won: 5, provisional: false };

  test("C3: a provisional rating shows \"?\", fresh or cached (plan glicko-ratings D6)", () => {
    expect(homeTiles({ state: "ok", value: { ...profile, provisional: true } }, cached).rating).toBe("1234?");
    expect(homeTiles({ state: "loading" }, { ...cached, provisional: true }).rating).toBe("1200?");
  });

  test("T1: fresh stats", () => {
    expect(homeTiles({ state: "ok", value: profile }, cached)).toEqual({ rating: "1234", record: "6 W · 2 L · 2 D", winRate: "60%", played: "10", note: "" });
  });

  test("T2: loading shows the cached rating and played", () => {
    expect(homeTiles({ state: "loading" }, cached)).toEqual({ rating: "1200", record: "—", winRate: "—", played: "9", note: "" });
  });

  test("T3: an error is the cached ones with the reason", () => {
    expect(homeTiles({ state: "error", text: "Couldn't load" }, cached)).toEqual({ rating: "1200", record: "—", winRate: "—", played: "9", note: "Couldn't load" });
  });

  test("T4: no matches yet", () => {
    const fresh = { ...profile, rating: 1200, matches_played: 0, matches_won: 0, matches_drawn: 0 };
    expect(homeTiles({ state: "ok", value: fresh }, cached)).toEqual({ rating: "1200", record: "0 W · 0 L · 0 D", winRate: "—", played: "0", note: "" });
  });
});

describe("opponent away (plan reconnect D8)", () => {
  test("whole seconds left, rounded up, never below zero", () => {
    expect(opponentAwayText(42_800)).toBe("Opponent disconnected — forfeits in 43 s");
    expect(opponentAwayText(60_000)).toBe("Opponent disconnected — forfeits in 60 s");
    expect(opponentAwayText(-5)).toBe("Opponent disconnected — forfeits in 0 s");
  });
});

test("C1: ratingText marks a provisional rating with \"?\" (plan glicko-ratings D6)", () => {
  expect(ratingText(1234, true)).toBe("1234?");
  expect(ratingText(1234, false)).toBe("1234");
});

describe("duel detail (plan history-duels D2, D3, D9)", () => {
  const sq = (name: string) => ({ file: name.charCodeAt(0) - 97, rank: Number(name[1]) - 1 });
  const duel = (over: Partial<DuelEntry> = {}): DuelEntry => ({
    order: 1,
    move: { from: sq("b4"), to: sq("d5"), promotion: null },
    arena: "crucible",
    role: "attacker",
    won: true,
    reason: "eliminated",
    duration_ms: 42500,
    you: { piece: "knight", health: 100, shots: 12, hits: 8 },
    opponent: { piece: "pawn", health: 0, shots: 10, hits: 3 },
    ...over,
  });
  const detail = (duels: DuelEntry[]): MatchDetail => ({
    id: "m1",
    color: "white",
    opponent: { name: "trinity", account: true },
    result: "win",
    reason: "checkmate",
    rating_before: null,
    rating_after: null,
    started_at: "2026-11-21T14:00:00Z",
    finished_at: "2026-11-21T14:30:05Z",
    time_control: "3+2",
    duels,
  });
  const move = (from: string, to: string, promotion: PieceKind | null = null) => ({ from: sq(from), to: sq(to), promotion });

  test("T1: short capture notation from the attacker's piece", () => {
    expect(duelNotation(duel())).toBe("Nxd5");
    const attacking = (piece: PieceKind, m = move("b4", "d5")) => duelNotation(duel({ move: m, you: { ...duel().you, piece } }));
    expect(attacking("king")).toBe("Kxd5");
    expect(attacking("queen")).toBe("Qxd5");
    expect(attacking("rook")).toBe("Rxd5");
    expect(attacking("bishop")).toBe("Bxd5");
    expect(attacking("pawn", move("e4", "d5"))).toBe("exd5");
    expect(attacking("pawn", move("e5", "d6"))).toBe("exd6");
    expect(attacking("pawn", move("e7", "d8", "queen"))).toBe("exd8=Q");
    expect(attacking("pawn", move("e7", "d8", "knight"))).toBe("exd8=N");
    // A defender's duel: the attacker is the opponent.
    const defended = duel({ role: "defender", you: { ...duel().you, piece: "pawn" }, opponent: { ...duel().opponent, piece: "bishop" } });
    expect(duelNotation(defended)).toBe("Bxd5");
  });

  test("T2: a won attacker duel by elimination", () => {
    expect(duelRows(detail([duel()]))).toEqual([
      {
        title: "1. Nxd5 · Crucible",
        tone: "win",
        outcome: "Won",
        reason: "eliminated",
        matchup: "Your knight (attacker) vs their pawn · 0:42",
        you: "You 100 HP · 8/12 hits (67%)",
        them: "Them 0 HP · 3/10 hits (30%)",
      },
    ]);
  });

  test("T3: a lost defender duel, and a timeout tie won by the defender", () => {
    const lost = duel({ role: "defender", won: false, you: { ...duel().you, piece: "pawn" }, opponent: { ...duel().opponent, piece: "knight" } });
    const [row] = duelRows(detail([lost]));
    expect([row.matchup, row.tone, row.outcome]).toEqual(["Your pawn (defender) vs their knight · 0:42", "loss", "Lost"]);
    const tie = duel({ role: "defender", won: true, reason: "timeout", duration_ms: 60000, you: { piece: "pawn", health: 40, shots: 3, hits: 1 }, opponent: { piece: "knight", health: 40, shots: 3, hits: 2 } });
    const [t] = duelRows(detail([tie]));
    expect([t.outcome, t.reason, t.tone]).toEqual(["Won", "time up", "win"]);
  });

  test("T4: reasons from the player's side", () => {
    const reason = (r: DuelEndReason, won: boolean) => duelRows(detail([duel({ reason: r, won })]))[0].reason;
    expect(reason("timeout", false)).toBe("time up");
    expect(reason("eliminated", false)).toBe("eliminated");
    expect(reason("abandoned", true)).toBe("opponent didn't return");
    expect(reason("abandoned", false)).toBe("you didn't return");
  });

  test("T5: accuracy as a whole percent, a dash with no shots", () => {
    const you = (shots: number, hits: number) => duelRows(detail([duel({ you: { piece: "knight", health: 100, shots, hits } })]))[0].you;
    expect(you(0, 0)).toBe("You 100 HP · 0/0 hits (—)");
    expect(you(3, 1)).toBe("You 100 HP · 1/3 hits (33%)");
    expect(you(3, 2)).toBe("You 100 HP · 2/3 hits (67%)");
  });

  test("T6: fight time as m:ss, seconds floored, no hours", () => {
    const time = (ms: number) => duelRows(detail([duel({ duration_ms: ms })]))[0].matchup.split(" · ")[1];
    expect(time(3_600_000)).toBe("60:00");
    expect(time(60000)).toBe("1:00");
    expect(time(999)).toBe("0:00");
    expect(time(0)).toBe("0:00");
    expect(time(125_000)).toBe("2:05");
  });

  test("T7: the arena label, retired ones included; none drops the separator", () => {
    const title = (arena: string) => duelRows(detail([duel({ arena })]))[0].title;
    expect(title("monolith")).toBe("1. Nxd5 · Monolith");
    expect(title("crypt")).toBe("1. Nxd5 · Crypt");
    expect(title("")).toBe("1. Nxd5");
  });

  test("T8: the server's order and numbering are kept", () => {
    const rows = duelRows(detail([duel({ order: 1 }), duel({ order: 2, arena: "split" })]));
    expect(rows.map((r) => r.title)).toEqual(["1. Nxd5 · Crucible", "2. Nxd5 · Split"]);
  });

  test("T9: the open match's status line", () => {
    expect(openMatchText({ state: "loading" })).toBe("Loading…");
    expect(openMatchText({ state: "error", text: "Match not found" })).toBe("Match not found");
    expect(openMatchText({ state: "ok", value: detail([]) })).toBe("No duels in this match");
    expect(openMatchText({ state: "ok", value: detail([duel()]) })).toBeNull();
  });
});

describe("leaderboardView (plan leaderboard T1)", () => {
  const row = (rank: number, username: string, played = 10, won = 5) => ({ rank, username, rating: 1600 - rank, matches_played: played, matches_won: won });
  const alice = row(1, "alice", 10, 3);
  const bob = row(2, "bob");

  test("rows, the own one marked, win rate with draws counted as played", () => {
    const view = leaderboardView({ entries: [alice, bob], you: bob });
    expect(view.rows).toEqual([
      { rank: "#1", name: "alice", rating: "1599", played: "10", winRate: "30%", mine: false },
      { rank: "#2", name: "bob", rating: "1598", played: "10", winRate: "50%", mine: true },
    ]);
    expect([view.tail, view.empty, view.note]).toEqual([null, "", ""]);
  });

  test("ranked outside the list: a tail row", () => {
    const view = leaderboardView({ entries: [alice], you: row(7, "neo") });
    expect(view.tail).toEqual({ rank: "#7", name: "neo", rating: "1593", played: "10", winRate: "50%", mine: true });
  });

  test("provisional: the note, no tail; empty: its line; both together", () => {
    const provisional = { ...row(1, "neo", 2, 1), rank: null };
    const view = leaderboardView({ entries: [alice], you: provisional });
    expect([view.tail, view.note]).toEqual([null, "Your rating is provisional (?): play more matches to be ranked."]);
    const both = leaderboardView({ entries: [], you: provisional });
    expect([both.empty, both.note]).toEqual(["No ranked players yet", "Your rating is provisional (?): play more matches to be ranked."]);
  });

  test("a guest: nothing marked, no tail, no lines", () => {
    const view = leaderboardView({ entries: [alice], you: null });
    expect(view.rows.map((r) => r.mine)).toEqual([false]);
    expect([view.tail, view.empty, view.note]).toEqual([null, "", ""]);
  });
});

describe("help texts from the key bindings (plan key-bindings T1)", () => {
  const labels = (over: Partial<Record<string, string>> = {}) => ({
    forward: "W", left: "A", back: "S", right: "D", jump: "Space", trait: "Left Shift", reload: "R", ...over,
  });

  test("the defaults read as today, with Left Shift", () => {
    expect(overlayText(labels())).toBe("Click to play (WASD + mouse)");
    expect(howToPlayControls(labels())).toBe("In a duel: WASD moves, mouse aims, click fires, R reloads, Space jumps, Left Shift uses your piece's trait.");
  });

  test("other layouts and keys", () => {
    expect(overlayText(labels({ forward: "Z", left: "Q", back: "S", right: "D" }))).toBe("Click to play (ZQSD + mouse)");
    expect(overlayText(labels({ forward: "↑", left: "←", back: "↓", right: "→" }))).toBe("Click to play (↑←↓→ + mouse)");
    const numpad = labels({ forward: "Num 8", left: "Num 4", back: "Num 5", right: "Num 6", reload: "E" });
    expect(overlayText(numpad)).toBe("Click to play (Num 8/Num 4/Num 5/Num 6 + mouse)");
    expect(howToPlayControls(numpad)).toBe("In a duel: Num 8/Num 4/Num 5/Num 6 moves, mouse aims, click fires, E reloads, Space jumps, Left Shift uses your piece's trait.");
  });
});

describe("practice stats text (plan practice-range H2)", () => {
  test("accuracy as a whole percent, times in seconds, dashes when none", async () => {
    const { practiceStatsText } = await import("./text");
    expect(practiceStatsText(null)).toEqual({ shots: "0", hits: "0", accuracy: "—", last: "—", best: "—" });
    expect(practiceStatsText({ shots: 0, hits: 0, lastTtkMs: null, bestTtkMs: null })).toEqual({ shots: "0", hits: "0", accuracy: "—", last: "—", best: "—" });
    expect(practiceStatsText({ shots: 12, hits: 7, lastTtkMs: 1240, bestTtkMs: 1100 })).toEqual({
      shots: "12",
      hits: "7",
      accuracy: "58%",
      last: "1.24 s",
      best: "1.10 s",
    });
    expect(practiceStatsText({ shots: 3, hits: 3, lastTtkMs: 0, bestTtkMs: 0 })).toMatchObject({ accuracy: "100%", last: "0.00 s" });
  });

  test("a piece card names its weapon and trait", async () => {
    const { practicePieceText } = await import("./text");
    expect(practicePieceText("rook")).toBe("Rook: Assault rifle · Sprint");
    expect(practicePieceText("knight")).toBe(`Knight: ${weaponName("shotgun")} · ${traitName("double_jump")}`);
  });
});

describe("opponentLabel (plan bot U3)", () => {
  test("a bot is named by its difficulty, a human by their name", () => {
    expect(opponentLabel("Bot", "easy")).toBe("Bot (Easy)");
    expect(opponentLabel("Bot", "hard")).toBe("Bot (Hard)");
    expect(opponentLabel("trinity", undefined)).toBe("trinity");
  });
});
