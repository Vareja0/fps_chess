# Plan: game audio: synthesised sound effects (#50)

Issue: #50. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Sound cue** (new), **Duel**, **Duel countdown**, **Shot**,
**Hit**, **Trait**, **Time control**), [ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md) (client
only, no protocol change). Qn = the grilling questions (all answered "yes" to the recommendation).

## Goal

The game makes sound: every duel, chess and UI event of #50 plays a **Sound cue**. All cues are synthesised in code
with the Web Audio API. The opponent's gunshots and footsteps come from their position, and the existing master
volume slider controls everything.

## Out of scope

Music (Q2), recorded samples, separate effect/music sliders (Q4), server or protocol changes, sounds for spectators
(none exist), sounds on the Board preview, and a mute key.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Synthesised** (Q1). Each cue is a **recipe**: plain data of one to three layers. A layer is an oscillator (`sine`/`square`/`triangle`/`sawtooth`, a start → end frequency) or filtered white noise (a `lowpass`/`bandpass`/`highpass` cutoff), with its own gain and attack/decay envelope in ms. Recipes live in `client/src/audio/cues.ts`. A later recording can replace one recipe without touching the triggers. |
| D2 | **Cues** (Q2, Q7–Q10), by name: `gunshot:pistol`, `gunshot:shotgun`, `gunshot:smg`, `gunshot:assault_rifle`, `gunshot:heavy` (one per `WeaponKind`: five), `reload`, `hitMarker`, `hurt`, `step`, `land`, `jump`, `trait:<Trait>` (one per trait: `charge`, `double_jump`, `diagonal_dash`, `sprint`, `dash`, `blink`), `countdownTick`, `fight`, `duelWon`, `duelLost`, `move`, `capture`, `check`, `lowTime`, `matchWon`, `matchLost`, `matchDrawn`, `matchFound`, `click`. Each recipe lasts ≤ 1.5 s; each gunshot is ≤ 0.6 s. No music. |
| D3 | **Positional** (Q3). The opponent's gunshot (at the shot's origin) and footsteps and landings (at their feet) play through a `PannerNode` (`HRTF`, `inverse` distance model, `refDistance` 2 m, `rolloffFactor` 1). They are inaudible beyond 30 m: a positional cue whose source is more than 30 m from the listener is not played. The listener follows the first-person camera (position and yaw/pitch) every frame. Every other cue plays centred. |
| D4 | **Volume** (Q4). Master gain = (volume / 100)², where volume is the existing persisted setting (0–100). Volume 0 plays nothing, and no nodes are built. A change applies at once. |
| D5 | **Unlock** (Q5). The `AudioContext` is created and resumed on the first `pointerdown` or `keydown` anywhere on the page. A cue requested before that is dropped, not queued. |
| D6 | **Own gunshot** (Q6). One `gunshot:<own weapon>` per entry that `match.pull` adds to `fired` in the tick loop (predicted, centred). The own weapon kind is `view.duelHud.weapon.kind`. A predicted shot the server later rejects still sounds; accepted, since its tracer is drawn too. The enemy's gunshot plays on each `enemyFlash` effect. That effect comes from the snapshot, so the sound is slightly ahead of the interpolated body; accepted. |
| D7 | **Duel end** (Q7). `clientMatch` gains an effect `{ type: "duelEnded"; won: boolean }` on `duel_ended`, emitted only when a duel phase is known, as the tally already requires. It maps to `duelWon` / `duelLost`. A killing hit still plays its `hitMarker` / `hurt` first, since that snapshot arrives before `duel_ended`. |
| D8 | **Chess cues** (Q8). <ul><li>`move`: a `board` effect whose `diffMoves(previous, board)` is non-empty, so not the first board of a match, where `previous` is null.</li><li>`capture`: an `enterDuel` effect.</li><li>`check`: the checked side going from null to a colour, or from one colour to the other. The checked side is derived per frame from the match view's two cards: `white` if White's card is `checked`, `black` if Black's, else null. While `cards` is null (in a duel, or outside a match) the observation is skipped and the memory is kept, so a check that lasts across a duel doesn't replay.</li><li>`matchWon` / `matchLost` / `matchDrawn`: on `gameOver`, whose effect gains `result: "won" \| "lost" \| "drawn"`. `winner === mySide` gives won, `winner === null` gives drawn, and anything else gives lost. The server sets `winner` for an abandon or a forfeit, which `resultText` already relies on.</li><li>`lowTime`: my own card's `lowTime` going false → true. It plays once per crossing: it fires again only after `lowTime` has gone false first, for example after an increment.</li></ul> |
| D9 | **Steps** (Q9). A `StepTracker` per body (own and opponent) turns successive samples into events: `sample(feet: Vec3, onGround: boolean, nowMs: number): "step" \| "land" \| null`, called with the frame time (rAF `now`). It emits `step` every 2.2 m of horizontal (x–z) travel while on the ground (the distance is kept across frames and reset on leaving the ground), and `land` on onGround false → true after ≥ 0.15 s airborne. A jump between ticks is not a landing. A sample more than 3 m from the previous one counts as a teleport (spawn, a 4 m king blink, a stall): it moves the reference point and emits nothing. Own body: the predictor's drawn feet and `onGround`. Opponent: the interpolated entity's `pos` and `on_ground`, positional. |
| D10 | **Movement cues**. `jump`: own `onGround` true → false with vertical velocity > 0. `trait:<own trait>`: the own trait activating, which is the predictor's `ability.cooldown` going from 0 to > 0. It is sampled once per frame, after the tick loop, so a reconciliation inside the loop isn't seen as a fresh activation. Only own body; the enemy's ability state is hidden on the wire. `reload`: the own weapon HUD's `reloadProgress` going null → a number. |
| D11 | **Countdown** (the duel countdown, #45). The input is `view.duelHud?.countdownMs`: null means no duel, paused, waiting or no countdown, and ≤ 0 means over. `secs = ceil(ms / 1000)`. `countdownTick` on every decrease of `secs` while `ms > 0` (3 → 2 and 2 → 1). The first value only seeds, so a duel opening at 3.0 s ticks at 2 and at 1. `fight` when the value goes from > 0 to ≤ 0, both non-null. A null in between (a pause) is skipped and keeps the memory. A first non-null frame already ≤ 0 (a rejoin past the countdown) plays nothing. |
| D12 | **UI** (Q10). `click` on a `pointerdown` whose target is inside a `<button>` (one listener on `document`). `matchFound` on the `matchStarted` effect. The very first gesture unlocks the context (D5), and its own click is dropped; accepted. |
| D13 | **Structure**. Pure, unit-tested modules: <ul><li>`client/src/audio/cues.ts`: the `Cue` type and the recipes.</li><li>`client/src/audio/volume.ts`: `masterGain(volume)`.</li><li>`client/src/audio/steps.ts`: `StepTracker`.</li><li>`client/src/audio/director.ts`: `SoundDirector`, which turns match effects and per-frame observations into `{ cue, at? }` requests. It holds all the edge memory. **Seeding**: the first observation of each watched value after construction or a reset only records it and fires nothing. There are two resets. `resetDuel()` runs on `enterDuel` and `leaveDuel` and clears the countdown, onGround, cooldown, reload and both step trackers. `resetMatch()` runs on `matchStarted` and `gameOver` and clears check and lowTime as well as the duel memory.</li></ul> One thin side-effecting module, `client/src/audio/engine.ts` (`AudioEngine`): context unlock, master gain, listener pose, `play(cue, at?)`. It is covered by a fake-context test (D14), not by real audio. `main.ts` wires it: it feeds effects and a per-frame observation to the director and plays what comes out. |
| D14 | **Engine fake**. `AudioEngine` takes a context factory, so its test injects a fake `AudioContext`-like recorder. It checks: nothing before unlock; volume 0 builds no nodes; a positional cue beyond 30 m is skipped; a cue builds one source node per recipe layer, connected to the master gain. |

## Expected behaviours (tests)

`audio/cues.test.ts`:
- C1: every `Cue` name in D2 has a recipe. Each recipe's longest layer (attack + decay) is ≤ 1500 ms, and each gunshot is ≤ 600 ms.
- C2: the five gunshot recipes differ pairwise, and each one has a noise layer.

`audio/volume.test.ts`:
- V1: `masterGain(0) = 0`, `masterGain(50) = 0.25`, `masterGain(100) = 1`. Values outside 0–100 are clamped.

`audio/steps.test.ts` (StepTracker):
- T1: walking 5 m in a straight line on the ground, in 0.1 m samples, emits 2 `step`s (at 2.2 and 4.4 m).
- T2: airborne 0.3 s then grounded emits one `land`. Airborne 0.1 s emits none.
- T3: leaving the ground resets the stride: 2 m, jump, land, 2 m gives no step (one `land`).
- T4: a 5 m jump between two samples emits nothing and the next 2.2 m emits one `step`.

`audio/director.test.ts` (SoundDirector, through `effects(…)` and `frame(…)`):
- D-a: `enemyFlash` (pistol, origin O) → `gunshot:pistol` at O. `ownShot` with own weapon `heavy` → `gunshot:heavy`, centred.
- D-b: `hitMarker` → `hitMarker`. `damage` → `hurt`. `duelEnded` won/lost → `duelWon` / `duelLost`. `gameOver` with result won/lost/drawn → the matching cue. `matchStarted` → `matchFound`. `enterDuel` → `capture`.
- D-c: `board` with `previous` null → nothing. `board` whose diff has a move → `move`.
- D-d: after a seeding frame with no check, null → white gives `check`. white → white gives nothing. white → black gives `check`. A frame without cards in between keeps the memory: white, no cards, white gives nothing. A first frame already at white only seeds.
- D-e: after a seeding frame, `lowTime` false → true gives `lowTime` once. It stays true: nothing. It goes false then true again: once more. A first frame already true only seeds.
- D-f: countdown ms 3000 (seed) → 1900 → 900 → −10 gives `countdownTick`, `countdownTick`, `fight`. 2500 (seed) → null (a pause) → 1500 → 0 gives `countdownTick`, `fight`. A first frame at −50 gives nothing.
- D-g: own onGround true → false with vy > 0 gives `jump`; with vy ≤ 0 (walking off a ledge), nothing. Cooldown 0 → 120 gives `trait:dash` (trait dash). 120 → 119 gives nothing, and 119 → 120 (a correction) gives nothing. Reload progress null → 0.1 gives `reload`, and 0.1 → 0.5 gives nothing.
- D-h: enemy samples walking 2.2 m on the ground give `step` at the enemy's feet (positional); own samples give a centred `step`. `resetDuel()` keeps the check memory (white stays white: nothing) but reseeds the countdown. `resetMatch()` reseeds the check too, so a first frame at white after it gives nothing.

`game/clientMatch.test.ts`:
- M-a: `duel_ended` with my role winning → a `duelEnded { won: true }` effect, and the losing role → `won: false`.
- M-b: `match_ended` → `gameOver` carries `result` from my side (my colour wins → `won`, the other → `lost`, `winner: null` → `drawn`, an abandon won by my colour → `won`).

`audio/engine.test.ts` (fake context, D14):
- E1: `play` before `unlock()` builds no nodes.
- E2: with volume 0, `play` builds no nodes.
- E3: a positional cue 31 m from the listener builds nothing. At 10 m it builds a panner.
- E4: `gunshot:shotgun` builds one source per recipe layer, reaching the master gain.
- E5: `setListener(pose)` sets the fake listener's position and forward/up vectors. The roll is ignored. The pose is the drawn eye: predictor feet + eye height + the camera feel's offset. HRTF itself is checked by ear (manual).

Manual (the user): every cue is audible and reads right; the enemy's shots pan left and right; the slider scales the volume.

## Review notes (plan review round 2, applied)

- R1 **Why a new `StepTracker`**: `BodyFeel` (dust) strides every 0.6 m and lands on a fall-speed threshold; audio
  steps every 2.2 m and lands on airtime, so they stay separate.
- R2 **Frame observation** (the director's per-frame input), computed after the tick loop and after
  `match.view(now)`:
  `{ nowMs, mySide: Color | null, checked: Color | null | undefined (undefined = no cards), lowTime: boolean | undefined,
  countdownMs: number | null, reloadProgress: number | null, own: { feet, onGround, vy, cooldown } | null,
  enemy: { feet, onGround } | null }`. Own shots are counted in the tick loop and passed to `director.ownShots(n,
  weapon)` after the view is computed (the weapon kind from `view.duelHud.weapon.kind`); `main.ts` moves the
  `match.view(now)` call above the fire-effects block.
- R3 **Enemy gunshots**: `enemyFlash` is emitted once per snapshot, so two enemy shots in one snapshot sound once
  (accepted; own shots are one per shot).
- R4 **Rejoin**: a rejoin also receives `match_started`; the `matchStarted` effect gains `rejoined: boolean` (true when
  the match was rejoining) and `matchFound` plays only when it is false. Test M-c: a rejoin's `matchStarted` carries
  `rejoined: true`; D-b: `matchStarted { rejoined: true }` → nothing.
- R5 **Unlock** listens to `pointerdown`, `keydown` and `touchend` (touch is otherwise out of scope). The unlock and
  click listeners are both on `document`, unlock registered first; the first gesture's click is dropped (D12).
- R6 **M-a** also checks that `duel_ended` with no known duel phase emits no `duelEnded`. `gameOver.result` comes
  from one helper `resultFor(result, mySide)` that `resultText` also uses.
- R7 **E5** checks the yaw convention: yaw 0 / pitch 0 faces −z (forward (0, 0, −1)), yaw π/2 faces −x, matching
  `aimDir`.
- R8 The 30 m cut: the farthest enemy in a 36 m arena is ≈ 51 m away diagonally; beyond 30 m the gain would be
  ≤ 0.07 anyway, so the cut is not heard as a drop.
- R11 (code review) The engine plays nothing while the context is not `running` (still starting, or a hidden tab), so the first gesture's own click is dropped as D12 says, and nothing queues up for a burst; a browser that cannot make an `AudioContext` stays silent. Noise layers are ≤ 1 s (the shared noise buffer).
- R10 (implementation) The countdown input is `match.countdownLeft(now)` (made public), not `view.duelHud.countdownMs`: the HUD view carries only the countdown's text.
- R9 Slice 7 is split: 7a unlock, volume, clicks; 7b effects and own shots; 7c per-frame observation and listener.

## Edge cases

- The tab is hidden: the context may suspend. Sounds simply don't play; no catch-up.
- Many shots per frame (the SMG, the LMG `heavy`): one gunshot per shot, no cap. Each is ≤ 0.6 s, so overlap is bounded.
- A rejoin mid-duel: `resetDuel()` on `enterDuel` plus seeding mean the duel's current state fires no edge cues.
- Board changes after a duel: the capture's board update plays `move` once; accepted.

## Affected files

New: `client/src/audio/{cues,volume,steps,director,engine}.ts` and their tests. Changed:
`client/src/game/clientMatch.ts` (+ test: `duelEnded`, `gameOver.result`), `client/src/main.ts` (wiring, listener,
unlock, button clicks, volume from settings), `client/src/game/settings.ts` (the volume comment loses "inert"),
`docs/game-design.md` (an Audio section), `CLAUDE.md` + `AGENTS.md` identically (current-code line; `client/src/audio` in the client unit-test list), `GLOSSARY.md` (**Sound cue**,
done).

## Slices

1. `clientMatch`: `duelEnded`, `gameOver.result`: M-a, M-b.
2. `volume.ts` + `cues.ts`: V1, C1, C2.
3. `steps.ts`: T1–T4.
4. `director.ts`, effects: D-a … D-c.
5. `director.ts`, per-frame edges and resets: D-d … D-h.
6. `engine.ts` with the fake context: E1–E5.
7. Wiring in `main.ts` (unlock, listener pose, effects, frame observation, own shots, clicks, volume); typecheck and build.
8. Docs.
