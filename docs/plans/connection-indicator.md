# Plan: connection indicator in the HUD

Issue: #68. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Connection indicator**, **Debug stats**, **Client
stage**, **Duel**, **Rejoin**), [plan hud](hud.md) (toast, debug stats D10), [plan client-flow](client-flow.md)
(stages). No ADR: a client-only readout, cheap to change.

## Goal

During a match the player sees how good their connection is: three bars and the smoothed round-trip time, graded
good, fair or poor, with a toast when it stays poor.

## Out of scope

- Any server or protocol change: `ping`/`pong` stay as they are (pings every 1 s from `main.ts`).
- A Settings toggle (D7). The **Debug stats** (F3) keep showing the raw RTT.
- Packet loss, jitter, server tick health.

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **Where and when.** Shown only while the **Client stage** is `inMatch` and the socket is open (board view and duel). Hidden in the menu, splash, rejoining and game over. Bottom-left corner; in a duel (the duel HUD shows) it sits above the own health bar. |
| D2 (Q2) | **Look.** Three bars and the text: good = 3 bars `--accent-2`, fair = 2 bars `--gold`, poor = 1 bar `--danger`; unlit bars and the no-tier state use `--muted`. Small muted font, `pointer-events: none`. Colours only from theme variables. |
| D3 (Q3) | **Tiers** by the shown value: `< 80` good, `80 ≤ ms < 150` fair, `≥ 150` poor (80 → fair, 150 → poor). |
| D4 (Q4) | **Smoothing.** The shown value is the median of the last 5 RTT samples (fewer while fewer exist; an even count takes the mean of the two middle values), rounded to a whole ms (`Math.round`). Before the first sample: text `— ms`, no tier. The samples reset when the stage enters `inMatch` from any other stage (a match start, a rejoin back into the match). |
| D5 (Q5) | **Stall.** If no pong has arrived for 3000 ms or more (counted from the last pong, or from the reset when none came yet), the reading is stalled: text `— ms`, tier poor. A later pong ends the stall. A closed socket hides the indicator (D1). |
| D6 (Q6) | **Warning.** When the tier has been poor (stalled included) for 5000 ms or more without a break, a toast shows once: `Poor connection: 180 ms` (the current shown value) or, when stalled, `Poor connection: no response`. It re-arms only after the tier has been good or fair for 5000 ms or more without a break. A streak starts at the first `read` that sees its tier class (poor, or good/fair) and its length is `now` − that start; a `read` of the other class ends it. A no-tier reading breaks neither streak. The reset (D4) re-arms it and clears both streaks. The toast uses the existing `hud.toast` (it replaces whatever toast shows, as today). Works in the board view and the duel. Accepted: the toast lasts `TOAST_MS` (2 s) and another toast may replace it; the red indicator stays. |
| D7 (Q7) | **No setting, no server change.** |
| D8 (Q8) | **Glossary**: **Connection indicator** added (done). |
| D9 | **Pure meter.** New `client/src/game/connectionMeter.ts`: `class ConnectionMeter { reset(now); pong(rttMs, now); read(now): ConnectionReading }` with `ConnectionReading = { tier: "good" \| "fair" \| "poor" \| null; bars: 0 \| 1 \| 2 \| 3; text: string; warning: string \| null }`. `warning` is non-null on exactly the one `read` at which D6 fires. `now` is `performance.now()` ms. A fresh meter behaves as if `reset(0)` was called. Also exported: `rttTier(ms)`. |
| D10 | **Adapter.** `main.ts`: `pong` → `meter.pong(rtt, performance.now())` (the raw `rttMs` for debug stats and impacts stays). Each frame: if the stage is `inMatch` with the socket open and the last frame's was not (entering a match, or the socket reopening in one; code review) → `meter.reset(now)`; if `inMatch` and `conn.open` → `const r = meter.read(now)`, `hud.setConnection(r, duelShowing)`, and `if (r.warning) hud.showToast(r.warning)`; else `hud.setConnection(null, false)`. `duelShowing` = `view.duelHud !== null` (the match view the frame already builds). `hud.setConnection` writes the DOM only when tier, bars, text or the duel placement changed. `#net` is a top-level element (a sibling of `#duel-hud`, not inside the debug `#hud`), fixed `bottom: 16px; left: 16px`, above the click-to-play overlay (`z-index`); `#net.duel` moves it to `bottom: 52px` (the health bar's 16 px + 26 px + a 10 px gap). Pongs feed the meter in every stage; samples from before entering `inMatch` are discarded by the reset, so this is harmless. Accepted: after a background tab returns, the first reads may show a stall until the next pong (about 1 s); too short for the 5 s warning. |

## Expected behaviours (tests)

Meter (`client/src/game/connectionMeter.test.ts`):

- M1: `rttTier`: 0 → good, 79 → good, 80 → fair, 149 → fair, 150 → poor, 900 → poor.
- M2: a fresh meter read at 0 → `{tier: null, bars: 0, text: "— ms", warning: null}`.
- M3: samples 40, 300, 50 → median 50 → `{tier: "good", bars: 3, text: "50 ms"}`; then 60, 70 → median of 40,300,50,60,70 = 60; a sixth sample 200 drops the first (40) → median of 300,50,60,70,200 = 70.
- M4: even count: samples 40, 61 → 51 (50.5 rounded); 100.4 alone → `100 ms`, fair.
- M5: fair (`100 ms`, 2 bars) and poor (`180 ms`, 1 bar).
- M6: stall: reset at 0, no pong → at 2999 no tier; at 3000 `{tier: "poor", bars: 1, text: "— ms"}`. After a pong of 40 at 1000, read at 3999 → good; at 4000 → stalled. A pong of 100 at 4500 ends the stall: samples 40, 100 → `70 ms`, good.
- M7: warning (in M7–M10 a `read` happens at each pong instant, right after the pong, plus at the instants named): poor samples from t=0 (pong 200 at 0, 1000, 2000 …); reads at 4999 → no warning, at 5000 → `Poor connection: 200 ms`, at 5001 and later → none (shown once).
- M8: re-arm. Base: a pong of 200 at 0, 1000, …, 5000 (warning at the read at 5000, as M7), then pongs of 20 at 6000, 7000, 8000 → the median is good from the read at 8000; reads every 1000 ms (and at the instants named). (a) Pongs of 20 continue to 13000 (good streak 8000→13000 = 5000 → re-armed); pongs of 300 at 14000, 15000, 16000, … → median poor from the read at 16000 → no warning at 20999, warning at 21000. (b) Instead pongs of 300 at 9000, 10000, 11000, … → median poor from the read at 11000 (good streak 8000→10000, 2000 ms) → no warning at any read up to 30000.
- M8c (added in implementation; D6's "without a break" for the good streak): after M8's base, pongs of 20 at 9000, 10000, a stalled read at 13000 (poor), pongs of 20 at 13500, 14000 (good from 13500), pongs of 300 from 15000 (poor from 17000) → no warning up to 40000.
- M9: stalled warning text: reset at 0, no pong ever → at 8000 (stalled since 3000) → `Poor connection: no response`; at 7999 none. Poor then stalled: pongs of 200 at 0, 1000, 2000, then none → poor from 0, stalled from 5000 → the warning at the read at 5000 says `Poor connection: no response`.
- M10: a poor streak broken by a fair reading restarts the count: pongs of 200 at 0, 1000, 2000; 100 at 3000, 4000, 5000 (median fair from the read at 5000; poor streak 0→4000 never reached 5000 ms); 200 at 6000, 7000, 8000, … (median poor from the read at 8000) → no warning up to 12999, warning at 13000.
- M11: `reset(now)` clears samples (back to `— ms`), restarts the stall clock from `now`, re-arms the warning and clears the streaks.

Adapter / DOM (`main.ts`, `hud.ts`, `index.html`): no automated test (no DOM in Vitest); checked by hand: the indicator shows in the board view and the duel (above the health bar), hides in menus, splash, rejoining, game over; with the browser's network throttling at 200 ms the bars turn red and the toast appears after 5 s.

## Affected files and interfaces

- `client/src/game/connectionMeter.ts` + test (new): `ConnectionMeter`, `ConnectionReading`, `rttTier` (D9).
- `client/src/ui/hud.ts`: `setConnection(reading: ConnectionReading | null, inDuel: boolean)`.
- `client/index.html`: `<div id="net" class="hidden"><span class="bars"><i></i><i></i><i></i></span><span class="ms"></span></div>` and its CSS (theme variables only; `uiTheme.test.ts` must stay green).
- `client/src/main.ts`: meter wiring (D10).
- `GLOSSARY.md` (done), `CLAUDE.md` + `AGENTS.md` (identical): the Vitest list names `connectionMeter.ts`; the current-code line mentions the indicator.

## Slices

1. Meter: tiers and median (M1–M5).
2. Meter: stall (M6) and reset of samples and stall clock (M11's first half).
3. Meter: warning once (M7, M9).
3b. Meter: streak breaks and re-arm (M8, M10, M11's re-arm and streak clearing).
4. HUD + adapter + CSS (`hud.ts`, `index.html`, `main.ts`); `npm run build`; manual check.
5. Docs (CLAUDE.md, AGENTS.md).
