import { expect, test } from "vitest";
import { TICK_RATE_HZ, ticks, ticksAt, type ClientMessage, type Difficulty, type InviteRejectReason, type PracticeMode, type ServerMessage } from "./protocol";

test("K1: ticks round a duration to the nearest tick at any rate (mirror of shared::ticks_at)", () => {
  const table: [number, number, number][] = [
    [400, 12, 24],
    [133, 4, 8],
    [267, 8, 16],
    [1067, 32, 64],
    [2133, 64, 128],
    [10_000, 300, 600],
    [0, 0, 0],
  ];
  for (const [ms, at30, at60] of table) {
    expect(ticksAt(ms, 30)).toBe(at30);
    expect(ticksAt(ms, 60)).toBe(at60);
  }
  expect(ticks(1000)).toBe(TICK_RATE_HZ);
});

test("K3: the client ticks at 60 Hz, like the server", () => {
  expect(TICK_RATE_HZ).toBe(60);
});

test("W1: invite messages have the server's exact JSON shapes (plan private-match D9)", () => {
  const out: ClientMessage[] = [
    { type: "create_invite", name: "neo", time_control: "3+2" },
    { type: "join_invite", name: "", token: "t", code: "ABCD2345" },
  ];
  expect(out.map((m) => JSON.stringify(m))).toEqual([
    '{"type":"create_invite","name":"neo","time_control":"3+2"}',
    '{"type":"join_invite","name":"","token":"t","code":"ABCD2345"}',
  ]);
  const inbound: ServerMessage[] = [
    JSON.parse('{"type":"invite_created","code":"ABCD2345"}'),
    JSON.parse('{"type":"invite_rejected","reason":"unavailable"}'),
    JSON.parse('{"type":"invite_rejected","reason":"own_invite"}'),
    JSON.parse('{"type":"invite_expired"}'),
  ];
  const reasons: InviteRejectReason[] = ["unavailable", "own_invite"];
  expect(inbound.map((m) => m.type)).toEqual(["invite_created", "invite_rejected", "invite_rejected", "invite_expired"]);
  expect(inbound.filter((m) => m.type === "invite_rejected").map((m) => (m as { reason: string }).reason)).toEqual(reasons);
});

test("W1: practice messages have the server's exact JSON shapes (plan practice-range D11)", () => {
  const modes: PracticeMode[] = ["static", "strafe"];
  const out: ClientMessage[] = [
    { type: "start_practice", name: "neo", piece: "rook", arena: "crossroads" },
    { type: "start_practice", name: "", token: "t", piece: "pawn", arena: null },
    ...modes.map((mode): ClientMessage => ({ type: "set_practice_mode", mode })),
    { type: "leave_practice" },
  ];
  expect(out.map((m) => JSON.stringify(m))).toEqual([
    '{"type":"start_practice","name":"neo","piece":"rook","arena":"crossroads"}',
    '{"type":"start_practice","name":"","token":"t","piece":"pawn","arena":null}',
    '{"type":"set_practice_mode","mode":"static"}',
    '{"type":"set_practice_mode","mode":"strafe"}',
    '{"type":"leave_practice"}',
  ]);
  const inbound: ServerMessage[] = [
    JSON.parse('{"type":"practice_started","piece":"rook","arena":"crossroads"}'),
    JSON.parse('{"type":"practice_stats","shots":12,"hits":7,"last_ttk_ms":1240,"best_ttk_ms":null}'),
    JSON.parse('{"type":"practice_ended"}'),
  ];
  expect(inbound.map((m) => m.type)).toEqual(["practice_started", "practice_stats", "practice_ended"]);
});

test("server restart messages have the server's exact JSON shapes (plan server-restart D10)", () => {
  const inbound: ServerMessage[] = [
    JSON.parse('{"type":"server_restarting","ends_in_ms":299000}'),
    JSON.parse('{"type":"match_aborted"}'),
  ];
  expect(inbound.map((m) => m.type)).toEqual(["server_restarting", "match_aborted"]);
  const restarting = inbound[0];
  expect(restarting.type === "server_restarting" && restarting.ends_in_ms).toBe(299000);
});

test("P1: bot messages have the server's exact JSON shapes (plan bot D9)", () => {
  const levels: Difficulty[] = ["easy", "normal", "hard"];
  const out: ClientMessage[] = levels.map((difficulty) => ({ type: "play_bot", name: "neo", time_control: "3+2", difficulty }));
  expect(JSON.stringify(out[2])).toBe('{"type":"play_bot","name":"neo","time_control":"3+2","difficulty":"hard"}');
  const started: ServerMessage = JSON.parse(
    '{"type":"match_started","match_id":"m","side":"white","opponent_name":"Bot","rejoin_token":"tok","time_control":"3+2","opponent_bot":"easy"}',
  );
  expect(started.type === "match_started" && started.opponent_bot).toBe("easy");
  const human: ServerMessage = JSON.parse(
    '{"type":"match_started","match_id":"m","side":"white","opponent_name":"neo","rejoin_token":"tok","time_control":"3+2"}',
  );
  expect(human.type === "match_started" && human.opponent_bot).toBeUndefined();
});
