# Plan: time controls (#42)

Glossary: **Time control**, **Increment**, **Bullet / Blitz / Rapid**, **Chess clock**, **Queue**, **Player card**, **Home**.
No ADR: every decision is cheap to reverse (presets are one list on each side, the column has a default).

## Goal

Players pick a **Time control** before Play: one of seven presets (`minutes+increment`). Matches use its start
time and **Increment**; the matchmaker pairs only players who picked the same preset. The control is shown while
searching, on the splash and during the match, and is stored with each match in history.

## Out of scope

- A rating per category (Bullet / Blitz / Rapid): one rating stays. Filed as a follow-up issue at delivery.
- Custom time controls; queue fallback to another control; a time-control filter on History.
- Time control on the Profile page, the rating graph or the duel detail UI.
- Changing the low-time warning (stays `< 30 s`, every control).
- Clocks during duels: still paused, unchanged.

## Decisions

- **D1 Presets**: exactly `1+0, 2+1, 3+0, 3+2, 5+0, 10+0, 15+10`, in that order (menu order too). Presets only,
  no custom values.
- **D2 Categories**: fixed per preset, not computed: Bullet = 1+0, 2+1; Blitz = 3+0, 3+2, 5+0; Rapid = 10+0, 15+10.
- **D3 Default**: `10+0` (today's 10 min, no increment).
- **D4 Text form**: the id of a control is `"<minutes>+<increment seconds>"`, ASCII, no spaces (`"3+2"`). The
  display label is `"<Category> <minutes> + <increment>"` (`"Blitz 3 + 2"`).
- **D5 Increment timing**: added to the mover's clock at the moment the server accepts their move, when their
  clock stops:
  - a quiet move (non-capture): added after the move is played, only if that move did not end the game;
  - a capture: added when the duel starts (the clock stops), whoever then wins the duel;
  - no increment after a duel resolves, nor for resign / draw agreement / flag; an exposed-king capture is not a
    duel (it ends the game on the quiet path), so it gets none.
  Order: the match loop's `before(now)` already checks the flag first on every wake, so a move arriving after
  the deadline is a flag loss before it is looked at; an accepted move is then: clock stop → (game not over) →
  `Clocks::add(mover, increment)` → next clock start / duel start → broadcast. In `start_duel` the add sits
  right after `clocks.stop(now)`, before any state is broadcast. With increment 0 nothing changes from today.
- **D6 Rating**: one rating for all controls (unchanged Elo).
- **D7 Queue**: one FIFO queue per preset; strict — a player is paired only with someone in the same preset's
  queue, never moved to another. Within a queue the existing rules hold (never the same account twice; dead
  sessions skipped; coin picks sides). `leave` takes the session out of whichever queue holds it. Changing control
  while searching means Cancel (`leave_queue`) then Play again: a second `join` while queued is already refused
  ("already joined"). The chips are on the menu page only, so they are not reachable while searching.
- **D8 Wire (join)**: `join` gains an optional `time_control` string. Missing → `10+0` (old clients keep working).
  A string that is not a preset id → the server replies `error` (the JSON did not parse as a `ClientMessage`,
  the existing malformed-message path) and the session stays Idle (not queued). `rejoin` unchanged.
- **D9 Wire (match start)**: `match_started` gains `time_control` (the id string). Sent at start and on rejoin
  (the rejoin path already resends `MatchStarted`), so the client always knows the control of its match.
  `welcome` unchanged.
- **D10 Picker**: a row of seven chip buttons (`#menu-tc`, one per preset, label `"3 + 2"`, category as a small
  heading per group) just above Play on the menu page — the same `#menu` page serves guests and Home, so both get
  it. The selected chip has `aria-pressed="true"`. Play sends the selected control.
- **D11 Remembered**: the choice is saved in `localStorage` key `fps-chess-time-control` (per browser, guests too,
  not on the server). A stored value that is not a preset id (or storage failing) → `10+0`.
- **D12 Display**:
  - matchmaking: `"Looking for an opponent · Blitz 3 + 2 … 0:12"` (the label goes in a new `#mm-tc` span);
  - splash: `"You are White vs bob · Blitz 3 + 2"`;
  - during the match: a small centred label `#tc-label` between the two **Player cards** (`"Blitz 3 + 2"`),
    shown with the cards, hidden with them.
- **D13 History**: migration `0006_match_time_control.sql`:
  `ALTER TABLE matches ADD COLUMN time_control TEXT NOT NULL DEFAULT '10+0';` (existing rows = what they were
  played at). The recorded match inserts its control's id. `MatchRecord.time_control` and
  `HistoryEntry.time_control` are plain `String`s (the stored text as is), so the history JSON and the flattened
  match detail JSON gain `time_control`, and a row is never skipped for its control: dropping a preset later
  must not hide old matches (same reason as D14). Each History row (History page and Home's last matches) shows the label
  (`"Blitz 3 + 2"`) next to the reason. Match detail UI and Profile unchanged.
- **D14 Client parse**: `parseHistory` requires `time_control` to be a string (any string — a preset dropped
  later must not blank the list); the row label of an unknown id is the id itself.
- **D15 Mirror**: `shared/src/time_control.rs` (presets, categories, id parse/format) ↔
  `client/src/game/timeControl.ts` are mirrored by hand (CLAUDE.md / AGENTS.md rule gains this pair). Guard: T1
  and C1 both assert the same literal list `["1+0","2+1","3+0","3+2","5+0","10+0","15+10"]` and the same
  categories.
- **D16 Old constant**: `CLOCK_START` is removed; the default control's `start()` replaces it.
- **D17 Construction**: `Match::new` keeps the default control; `Match::timed(tc)` is the only way to change it.
  The matchmaker keeps plain `Match::new(..)` until slice 5 adds `.timed(tc)`, so every slice compiles green.

## Interfaces

- `shared/src/time_control.rs` (new, `pub mod time_control` in `shared/src/lib.rs`):
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
  #[serde(try_from = "String", into = "String")]
  pub struct TimeControl { minutes: u32, increment_secs: u32 }
  pub enum Category { Bullet, Blitz, Rapid }
  impl TimeControl {
      pub const PRESETS: [TimeControl; 7];
      pub const DEFAULT: TimeControl;        // 10+0
      pub fn start(self) -> Duration;        // minutes
      pub fn increment(self) -> Duration;    // seconds
      pub fn category(self) -> Category;
  }
  impl Display for TimeControl              // "3+2"
  impl FromStr / TryFrom<String> for TimeControl  // only preset ids; else Err(UnknownTimeControl)
  impl Default for TimeControl              // DEFAULT
  ```
  Fields private: a `TimeControl` is always a preset.
- `protocol::ClientMessage::Join { name, token, #[serde(default)] time_control: TimeControl }`.
- `protocol::ServerMessage::MatchStarted { .., time_control: TimeControl }`.
- `server/src/game/mod.rs`: `Clocks::new(tc)` starts both at `tc.start()`; `Clocks::add(side, d)`;
  `Match::timed(self, tc) -> Self` builder (like `recording_to`); `Match::new` keeps the default control, so
  existing tests stand. `FinishedMatch.time_control`.
- `server/src/services/matchmaking.rs`: `Matchmaker::join(session_id, who, tc, tx)`; queues
  `HashMap<TimeControl, VecDeque<Seat>>`.
- `server/src/services/history.rs`: `MatchRecord.time_control: String`, `HistoryEntry.time_control: String`;
  `MATCH_COLUMNS` and `Row` gain the column.
- `server/src/services/progress.rs`: the `matches` INSERT binds `time_control` (its `to_string()`).
- `client/src/game/timeControl.ts` (new):
  ```ts
  export type Category = "Bullet" | "Blitz" | "Rapid";
  export interface TimeControl { id: string; minutes: number; increment: number; category: Category }
  export const TIME_CONTROLS: readonly TimeControl[];   // D1 order
  export const DEFAULT_TIME_CONTROL = "10+0";
  export function storedTimeControl(raw: string | null): string;   // valid id or default (D11)
  export function timeControlLabel(id: string): string;            // "Blitz 3 + 2"; unknown → id (D14)
  export function chipText(tc: TimeControl): string;               // "3 + 2"
  ```
- `client/src/net/protocol.ts`: `join` gets `time_control?: string`; `match_started` gets `time_control: string`.
- `client/src/game/clientMatch.ts`: the `matchStarted` effect carries `timeControl`.
- `client/src/net/history.ts`: `HistoryEntry.time_control: string`; `client/src/ui/text.ts`: `HistoryRow.control`
  = `timeControlLabel(entry.time_control)`.
- `client/src/ui/menu.ts`: `selectTimeControl(id)`, `onTimeControl(id)` handler, `showMatchmaking(label)`,
  history row renders `row.control`; `client/src/main.ts`: storage, join payload, splash text, `#tc-label`.
- `client/index.html`: `#menu-tc` chips, `#mm-tc`, `#tc-label` (+ CSS).
- Docs: `docs/game-design.md` Chess clock bullet; CLAUDE.md = AGENTS.md (current-code line, mirror rule);
  GLOSSARY (done).

## Expected behaviours (tests)

Shared (`cargo test -p shared`):
- **T1** `"3+2".parse::<TimeControl>()` → minutes 3, increment 2; every preset's `to_string()` parses back to
  itself; `PRESETS` order is D1.
- **T2** `"4+0"`, `"3+ 2"`, `"3"`, `""`, `"-1+0"`, `"03+2"` → `Err`.
- **T3** categories: 1+0, 2+1 Bullet; 3+0, 3+2, 5+0 Blitz; 10+0, 15+10 Rapid. `DEFAULT` = 10+0, `start` 600 s,
  `increment` 0.
- **T4** protocol: `{"type":"join","name":"x"}` → `time_control` = 10+0; `{"type":"join","name":"x",
  "time_control":"3+2"}` → 3+2; `"time_control":"4+0"` → parse error; `match_started` JSON has
  `"time_control":"3+2"`.

Server game (`server/src/game/tests.rs`, paused time):
- **G1** a 3+2 match: first `MatchState` clocks are 180 000 ms each.
- **G2** 3+2: white thinks 5 s and plays a quiet move → white has 180 000 − 5 000 + 2 000 = 177 000 ms; black's
  clock runs.
- **G3** 3+2: white captures after 4 s → during the duel white shows 178 000 ms (increment in, clock stopped),
  and still 178 000 after the duel ends, whoever won; no second increment.
- **G4** a 10+0 match (`Match::new`): a quiet move after 5 s leaves 595 000 ms (no increment, as today).
- **G5** a quiet move that mates: the final `MatchState` shows the mover's clock without the increment.
- **G6** a 1+0 match (`Match::new(..).timed(..)`, paused time) flags after 60 s of thinking (timeout loss), not
  600 s.
- **G7** 3+2, white has 1 s left and plays a quiet move 2 s later → the match already ended on time (white loses
  by timeout); no increment rescues it.
- **G8** an exposed-king capture by white in a 3+2 match ends the game (king_capture) with no increment in the
  final clocks.
- **G9** `FinishedMatch` of a 3+2 match carries `time_control` 3+2 (unit test on `finished`, which the INSERT
  binds with `to_string()`); a `Match::new` match carries 10+0.

Server matchmaking (`services/matchmaking.rs` tests):
- **Q1** A on 3+2 then B on 5+0: no match; C on 3+2 → A and C paired, B still queued.
- **Q2** the paired match uses the queue's control: both get `MatchStarted { time_control: 3+2 }`.
- **Q3** `leave` works for a session in a non-default queue (true, then never paired).
- **Q4** same-account rule still holds within one control's queue (existing test, adapted to pass a control).

Server gateway (`gateway/mod.rs` socket tests):
- **W1** `join` with `"time_control":"4+0"` → `error` reply, no `welcome`; a following valid `join` is accepted
  (the session stayed Idle).
- **W2** two clients join with `"3+2"` → both `match_started` carry `"3+2"`.

Server history:
- **H1** `MemoryMatchHistoryStore` / `entry_for`: an entry carries the record's control; JSON shows
  `"time_control":"3+2"`.
- **H2** `GET /api/me/matches/{id}` detail JSON has `time_control`.
- **H3** `Row::record` with `time_control = "4+0"` → a record whose control is `"4+0"` (kept, not skipped).
- **H4** (manual, M5) a real Postgres match row has its `time_control`; pre-existing rows read `10+0`. Automated: `pg_0006_old_matches_read_10_0` (#60).

Client (`npm test`):
- **C1** `TIME_CONTROLS` ids in D1 order, categories per D2; `chipText` = `"3 + 2"`.
- **C2** `storedTimeControl`: `"3+2"` → `"3+2"`; `null`, `""`, `"4+0"`, `"3 + 2"` → `"10+0"`.
- **C3** `timeControlLabel("3+2")` = `"Blitz 3 + 2"`, `("1+0")` = `"Bullet 1 + 0"`, `("15+10")` =
  `"Rapid 15 + 10"`, `("9+9")` = `"9+9"`.
- **C4** `clientMatch.receive` of the wire `match_started` with `time_control: "3+2"` → effect has
  `timeControl: "3+2"`.
- **C5** `parseHistory`: entry with `time_control` string parses and keeps it; missing or non-string → `null`.
- **C6** `historyRow`: `control` = `"Blitz 3 + 2"`; unknown id → the id.

Manual (browser; the user):
- **M1** menu (guest and logged in): seven chips above Play, grouped Bullet / Blitz / Rapid; 10+0 pressed on a
  fresh browser.
- **M2** pick 3+2, reload → 3+2 still pressed.
- **M3** two browsers on 3+2 → paired; matchmaking showed `Blitz 3 + 2`; splash and `#tc-label` show it; clocks
  start at 3:00 and gain 2 s per move.
- **M4** one browser 3+2, other 5+0 → neither paired; switch one (cancel, pick, Play) → paired.
- **M5** logged in: History row shows `Blitz 3 + 2`; older matches show `Rapid 10 + 0`.
- **M6** rejoin mid-duel (reload) → `#tc-label` shows the control again.

## Edge cases and errors

- Unknown control in `join` → `error`, not queued (W1). Missing → default (T4).
- Stored control junk / storage throws → default chip (C2; `keyStorage` already swallows errors).
- History row with an unknown control text → kept server side (H3); client shows unknown ids as-is (C6).
- A duel that decides the game after a capture: increment was already given at the capture; harmless (D5).
- Flag during the chess phase uses the control's remaining time (G6); clocks still pause in duels.

## Implementation order (vertical slices)

1. **Shared type**: `time_control.rs` + T1–T3.
2. **Wire**: `Join.time_control`, `MatchStarted.time_control` (server sends `DEFAULT` for now) + T4; client
   `protocol.ts` types.
3. **Clock start**: `Clocks::new(tc)`, `Match::timed`, `MatchStarted` carries the match's control + G1, G4, G6, G9.
4. **Increment**: D5 + G2, G3, G5, G7, G8.
5. **Queues**: matchmaker per-control queues + `.timed(tc)` + Q1–Q4.
5b. **Gateway**: session passes `Join.time_control` to the matchmaker + W1, W2.
6. **History server**: migration 0006, `FinishedMatch`/INSERT, `MatchRecord`/`Row`/`HistoryEntry` + H1–H3.
7. **Client module**: `timeControl.ts` + C1–C3.
8. **Client match/history parse**: C4–C6.
9. **Client picker**: chips + storage + join payload (manual M1, M2).
9b. **Client displays**: `#mm-tc`, splash, `#tc-label`, History row label (manual M3–M6).
10. **Docs**: game-design Chess clock; CLAUDE.md = AGENTS.md; follow-up issue for per-category ratings and a
    per-control low-time warning (1+0 warns for half the game).
