# Duel countdown (#45)

Glossary: **Duel countdown**, **Time limit**, **Duel**, **Duelist**, **Duel HUD**, **Duel record**.
ADRs relied on: ADR-0002 (hand-mirrored protocol), ADR-0007 (client prediction replays the shared step).

## Goal

Every duel opens with a 3 s **Duel countdown**. During it both duelists can only aim; the **Time limit**
starts when it ends. Nobody gets a head start from loading or orienting faster.

## Out of scope

- A countdown after a duel paused mid-fight resumes (D5): the fight resumes at once, as today.
- Sound, animation beyond the text, a configurable length.
- The chess match start (it already opens with a splash).

## Decisions

- **D1 Length**: 3 s, fixed, one server constant `DUEL_COUNTDOWN` (`server/src/game/duel/mod.rs`).
- **D2 Aim only**: while the countdown runs, the server steps every applied input as
  `InputFrame::neutral(seq, input.yaw, input.pitch)`: acknowledged (the ack advances), aim kept, no
  movement, jump, trait, fire or reload. A frame with a non-finite value keeps today's neutral (current
  yaw, pitch 0). Combat still steps each duelist's weapon with fire and reload off. The client sends
  `neutralFrame`s itself while it counts down (D7), so prediction and muzzle effects stay quiet.
- **D2b Clock**: the countdown is decided by the `now` passed to `tick` (wall clock, like `ends_at`
  today), not by tick counts; it is over when `now >= fight_at` (inclusive). `controls.neutral()` already
  sends the current yaw and pitch (`neutralFrame(seq, yaw, pitch)`), so the client keeps aim.
- **D3 Time limit after the countdown**: a duel opened at `t` is fought from `t + 3 s` and times out at
  `t + 63 s`. While counting down the HUD's time left is a frozen 1:00. `fought(now)` (the **Duel record**
  duration) counts only from the end of the countdown (0 during it).
- **D3b Invariants**: while running, `fight_at` is the countdown's end (past once fought) and
  `ends_at = fight_at + time_left` (time left after the countdown). Time limit left at `now` =
  `min(ends_at - now, DUEL_TIME_LIMIT)`; `away` stores that, and `fought = DUEL_TIME_LIMIT - left`.
  Countdown left at `now` = `fight_at - now` (saturating). `deadline()` and `due()` keep using `ends_at` and
  the grace expiries; while paused `ends_at` is `None`, so only graces are due.
- **D4 Drop during the countdown**: the existing pause applies (time limit frozen, inputs dropped, grace
  runs). On resume the countdown **restarts in full** (3 s from the resume), and the time limit is the full
  60 s after it.
- **D5 Drop after the countdown**: unchanged: on resume the fight continues at once with its time left.
- **D6 Protocol**: `PhaseView::Duel` gains `countdown_ms: u64`, the countdown left in whole ms (floored)
  when sent; 0 once fought. While paused it is the countdown the resume will run (3000 if the drop came
  during the countdown, else 0). `time_left_ms` is the time limit left *after* the countdown (60000 during
  it). Mirrored in `client/src/net/protocol.ts` (ADR-0002). No message at fight start: the server switches
  by its tick time, the client by its local count; a frame's disagreement at the edge is absorbed by
  reconciliation (ADR-0007). The client counts from receipt, the server from sending, so each client's
  countdown ends about its one-way latency after the server's: frames in that gap are neutral on both
  sides, so a player starts moving that much later. Accepted, like the rest of the latency model.
- **D7 Client frames**: `frameFor` gains `countingDown: boolean`: in a running duel, open, not paused and
  counting down → `"neutral"` (even with the pointer locked). `ClientMatch.countingDown(now)` is true when
  the shown phase is a running duel (not paused) and `countdown_ms - elapsed > 0`.
- **D8 What the client shows**: `DuelHudView.countdown: string | null`: `"3"`, `"2"`, `"1"` (seconds left
  rounded up) while counting down; `"Fight!"` for 0.5 s after it reaches 0, only if the duel state shown had
  `countdown_ms > 0`; otherwise `null`. Computed from the latest duel state only: a newer state with `countdown_ms` 0 (e.g. a
  rebroadcast) clears a showing "Fight!". Never shown while paused (the waiting line shows). Drawn as large
  centred text over the **Duel HUD** (`#duel-countdown`), which stays visible. HUD time left =
  `time_left_ms - max(0, elapsed - countdown_ms)` while running (frozen while paused, as today).
- **D9 Snapshots**: the duel ticks during the countdown (snapshots flow, the enemy's aim is visible).
- **D10 Name**: **Duel countdown** (glossary). `docs/game-design.md` gets the rule.

## Expected behaviours (tests)

Server, `server/src/game/duel/tests.rs` (synchronous, time passed in; `tick` takes `now`):

- **S1** A duel started at `t0`: an input with `move_z = 1` and `fire` applied by a tick at `t0 + 1 s` →
  ack is its seq, the duelist's position is the spawn, no shot is fired; its yaw is the input's yaw.
- **S2** The same input applied by a tick at `t0 + 3 s` (countdown over) → the duelist moves.
- **S3** `due(t0 + 62.9 s)` is `None`; `due(t0 + 63 s)` is `Some(Due::Over(..))` (time limit after the
  countdown). `deadline()` at start is `t0 + 63 s`.
- **S4** `view(side, t0 + 1 s)`: `countdown` 2 s, `time_left` 60 s. `view(side, t0 + 13 s)`: countdown 0,
  time left 50 s.
- **S5** `fought(t0 + 2 s)` is 0; `fought(t0 + 13 s)` is 10 s.
- **S6** Drop at `t0 + 1 s`, back at `t0 + 5 s` → `view(t0 + 5 s)` countdown 3 s, time left 60 s;
  `due` fires `Over` at `t0 + 68 s`, not before; an input applied at `t0 + 6 s` does not move; one at
  `t0 + 8 s` does. While away, `view` countdown is 3 s.
- **S7** Drop at `t0 + 10 s` (fighting, 53 s left), back at `t0 + 12 s` → countdown 0, time left 53 s,
  inputs move at once.
- **S7b** `ticking()` is true during the countdown (snapshots flow, D9).
- **S7c** Drop at `t0 + 1 s`: `deadline()` is the grace expiry `t0 + 16 s`; with no return,
  `due(t0 + 16 s)` is `Abandoned` for the dropped side.
- **S8** A non-finite input during the countdown is still neutral with the current yaw (existing D6 kept).

Server, `server/src/game/tests.rs` (match level, tokio paused time):

- **S9** The duel phase sent at the capture carries `countdown_ms` 3000 and `time_left_ms` 60000.
- **S10** A duelist drops during the countdown and rejoins: the state the staying player gets at the resume
  has `countdown_ms` 3000, `waiting_for` null and `time_left_ms` 60000.

Shared, `shared/src/protocol.rs`:

- **P1** The duel phase JSON shape includes `"countdown_ms"` (golden JSON updated).

Client, Vitest:

- **C1** `frameFor({inDuel, open, paused: false, locked: true, countingDown: true})` → `"neutral"`;
  `countingDown: false` → `"real"`; paused or not in a duel → `"none"` whatever `countingDown`.
- **C2** `ClientMatch`: duel state with `countdown_ms: 3000` received at 0 → `countingDown(2_999)` true,
  `countingDown(3_000)` false; paused state → false; chess phase → false.
- **C3** `view(now).duelHud.countdown`: received at 0 with 3000 → `"3"` at 0, `"3"` at 1, `"2"` at 1_000,
  `"1"` at 2_999, `"Fight!"` at 3_000 and 3_499, `null` at 3_500.
- **C4** received with `countdown_ms: 0` → `countdown` null at 0 (no "Fight!").
- **C5** time left: received at 0 with countdown 3000, time left 60000 → timer `"1:00"` at 2_000 and
  `"0:59"` at 4_000 (`clockText` rounding as today).
- **C6** paused state with `countdown_ms: 3000` → countdown null (waiting line shows).

## Edge cases

- Both drop during the countdown → existing `Deserted`; nothing new.
- Grace runs out during a countdown-paused duel → existing `Abandoned` outcome.
- A rejoining client gets the state with the remaining (or restarted) countdown and counts from it.
- The client's countdown ends a frame before or after the server's: at most a frame's input is neutral on
  one side and real on the other; the next snapshot reconciles.

## Affected files and interfaces

- `server/src/game/duel/mod.rs`: `pub const DUEL_COUNTDOWN`; `Duel` gains `fight_at: Option<Instant>`
  (running countdown end) and `countdown_on_resume: bool`; `tick(match_tick, now)`; `DuelView.countdown:
  Duration`; `away`/`back`/`view`/`fought`/`deadline` per D3–D6; `apply_inputs` neutralises during the
  countdown.
- `server/src/game/mod.rs`: `duel.tick(self.tick, now)`; `countdown_ms` in `state_for`.
- `shared/src/protocol.rs` ↔ `client/src/net/protocol.ts`: `countdown_ms`.
- `client/src/game/movement.ts`: `frameFor` `countingDown`.
- `client/src/game/clientMatch.ts`: `countingDown(now)`, HUD countdown and time left.
- `client/src/ui/text.ts`: `duelHud` input `countdownMs` (remaining, may be negative) and `countdownShown`
  (had a countdown); `DuelHudView.countdown`.
- `client/src/ui/hud.ts`, `client/index.html`: `#duel-countdown`.
- `client/src/main.ts`: passes `countingDown: match.countingDown(now)` to `frameFor`.
- Fixtures that gain `countdown_ms` in slice 3: the `duel_phase` helper and golden JSON in
  `shared/src/protocol.rs`, `client/src/game/selection.test.ts`, the `duelPhase` helper in
  `client/src/game/clientMatch.test.ts` (default 0 there, so the later tests stay small).
- Docs: `docs/game-design.md` (Capture → duel), `GLOSSARY.md` (Duel countdown done; **Duel HUD** gains the
  countdown text), `CLAUDE.md` + `AGENTS.md` (identical; "3 s duel countdown" in the duel summary).

## Slices

1. Server countdown core: `DUEL_COUNTDOWN`, `tick(.., now)`, neutral inputs, time limit after it with the
   D3b invariants (incl. the clamp in `away`) (S1–S5, S7b, S8); match caller updated.
2. Pause during / after the countdown (S6, S7, S7c).
3. Protocol `countdown_ms` both sides + `state_for` + fixtures (P1, S9, S10).
4. Client frames: `frameFor` + `ClientMatch.countingDown` + main wiring (C1, C2).
5. Client HUD: countdown text and time left (C3–C6), `#duel-countdown`.
6. Docs: game-design rule, glossary Duel HUD, CLAUDE.md + AGENTS.md.
