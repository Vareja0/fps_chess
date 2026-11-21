# Plan: walk dust — cartoon smoke puffs at footsteps and landings

Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Body animation**, **Impact**, **Prediction**), plans
[body-animation](body-animation.md) (the hop and landing of the opponent's piece), [gunfire-effects](gunfire-effects.md)
(the `Effects` pools and the toon smoke balls).
Qn = the grilling questions (all answered "yes").

## Goal

Movement kicks up cel-shaded dust: a small puff each time the opponent's piece touches down mid-hop, and a ring of
puffs when anyone lands from a jump or fall.

## Out of scope

Per-trait trails (Q4); footstep sounds; dust on the board view; own walk puffs (Q3: the own feet are off-screen).

## Playtest change

After the first build the user asked for white smoke, more often and bigger (a running cartoon dust trail): puffs
now come every `DUST_STEP_M` 0.5 m walked on the ground instead of at each hop touchdown (≈ 16 a second at full speed),
in near-white `0xf2eee8`, balls of 10–16 cm (landing ring 12–20 cm on a 0.3 m ring), swelling over 300 ms and
popping at 450 ms, drifting 0.5 m/s up and 0.4 m/s back. The decisions below are updated to match; W1/W2 count puffs
per distance (≈ 30 in 2 s at full speed, ≈ 15 at half).

Second playtest change (a gentler, hiking-game-like kick): one puff per footstep beside the foot (`FOOT_SIDE` 8 cm,
left and right in turn) every `DUST_STEP_M` 0.6 m; 8–12 cm; it pops in from half size over 60 ms (eased), holds puffy
while swelling 10% until 180 ms, then vanishes along a smoothstep (slow, fast, tapering; third playtest: not
linear) to nothing by 400 ms (no swell-and-pop), skidding back at 0.8 m/s and up at 0.3 m/s and slowing to a stop. Landings spread
6 puffs (8 when hard) from a 0.2 m ring outward along the ground at 1.2 m/s, slowing, 10–16 cm, the same pop-in and
shrink. Impact smoke is unchanged. Where the table below disagrees, this paragraph wins.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Events** (Q1, Q5): `BodyFeel.update` also records, for that call only, `step: [dx, dz] \| null` (another `DUST_STEP_M` 0.5 m walked on the ground since the last puff, from the eased horizontal speed; the unit horizontal walking direction) and `landing: number \| null` (the fall speed, m/s, on the landing frame, only if ≥ `DUST_MIN_FALL` 2 m/s). The landing frame is never also a step (it restarts the stride). A zero step (`dtMs ≤ 0`) records neither. Exposed as `lastStep` and `lastLanding`. |
| D2 | **Footstep puff** (Q2): `Effects.footstep(feet, dir, now)`: 2 balls of radius 10–16 cm, each within 6 cm of the feet (y + 3 cm), drifting at 0.5 m/s up and 0.4 m/s against `dir`; they swell from 0.4 to 1 of their size over 300 ms and pop (hide) at `DUST_MS` 450 ms. |
| D3 | **Landing ring** (Q2): `Effects.landing(feet, fallSpeed, now)`: 5 balls (6 when `fallSpeed` ≥ 8 m/s) evenly round a 0.3 m ring at the feet, 3 cm up, no jitter (random start angle), radius `(12–20 cm) · (0.7 + 0.3 · min(1, fallSpeed / 10))`, drifting outward at 0.6 m/s and up at 0.2 m/s; same swell and 450 ms life. |
| D4 | **Colour** (Q2): `EFFECTS.dust` 0xf2eee8, a soft white (playtest), far lighter than `smoke`; toon material, outlined like any mesh (as the impact puffs). |
| D5 | **Pool** (Q5): the puff pool grows from 32 to 48 and serves impact smoke and dust alike; `Puff` gains `from`, `drift` (m/s), `growMs`, `lifeMs`; `take` and `alive` read each puff's `lifeMs` (impact smoke 200/250 ms, no drift; dust 240/300 ms), and every `take` sets the mesh material (smoke or dust), so a reused ball never keeps the wrong colour. Oldest-reuse as before. |
| D6 | **Whose feet** (Q3): the opponent: `Scene.sync` steps the body's `BodyFeel`, then calls `footstep` on `lastStep` and `landing` on `lastLanding`, at the entity's `pos` (its feet). Own: `main.ts` keeps a `BodyFeel` fed with the drawn own position, yaw, `onGround` and the frame step, reset at a duel start, and calls `scene.landing` on its `lastLanding` (never footsteps). `Scene.sync(entities, skip, dtMs, now)` takes the frame's rAF `now` as a 4th parameter (default `performance.now()`); `main.ts` passes it, the same clock `render(now)` steps effects with. `Scene.sync` calls `Effects.footstep` itself; a new `Scene.landing(feet, fallSpeed, now)` delegates to `Effects` for the own landing. The own `BodyFeel` is reset where `cameraFeel.reset()` is called. `DUST_MIN_FALL` is exported from `bodyFeel.ts`. |
| D7 | **Traits** (Q4): no special handling; the hop rate already scales with speed (capped at `MAX_SPEED`). |

## Expected behaviours

`client/src/game/bodyFeel.test.ts`:

- W1 (D1): walking at full speed for 2 s at 60 fps: 4–6 steps; every step frame's `offsetY` < 0.015; each `lastStep` is
  the unit walking direction (±1e-3). Standing still or airborne: no steps.
- W2 (D1): at half speed for 2 s: 2–3 steps.
- W3 (D1): a fall at 8 m/s then a grounded frame: `lastLanding` 8 (±1e-9) on that frame only, no step on it; a fall at
  1.5 m/s: no landing.
- W4 (D1): `dtMs = 0`: no step or landing.

`client/src/render/effects.test.ts`:

- W5 (D2): a footstep shows 2 dust balls within 4 cm of the feet (+3 cm up), in `EFFECTS.dust`; after 150 ms each has
  risen and moved against `dir`, and grown; all hidden at 300 ms.
- W6 (D3): a landing at 5 m/s shows 5 balls, at 9 m/s 6, each 0.25 m (±1e-6) from the feet horizontally; they move
  outward and up; hidden at 300 ms.
- W7 (D5): impact smoke still pops at 250 ms and its position stays put; 500 footsteps and landings later the descendant count
  is unchanged.

`client/src/render/palette.test.ts`: W8 (D4) `dust` reads on the arena floor and walls (`deltaE` ≥ 15) and is lighter
than `smoke`.

## Edge cases

- Paused (`dtMs` 0): no new dust; live dust still ends on time.
- Teleport (blink): the body feel keeps its velocity (body-animation D7); a blink onto the ground right after airborne frames lands with the stale fall speed, as the squash does. Accepted.
- Own reconciliation snaps: the drawn own position can jump; the teleport guard and the 2 m/s floor keep stray landings rare. Accepted.
- Leaving a duel: `Effects.clear()` hides the dust with everything else.

## Affected files

`client/src/game/bodyFeel.ts` + test, `client/src/render/effects.ts` + test, `client/src/render/palette.ts` + test,
`client/src/render/scene.ts`, `client/src/main.ts`, `GLOSSARY.md` (**Dust**), this plan.

## Slices

1. Step and landing events in `BodyFeel` (W1–W4).
2. Dust colour (W8); `Effects.footstep` / `landing` on a drifting puff pool (W5–W7).
3. Wiring (D6): `Scene.sync` for the opponent, `main.ts` for the own landing; build; glossary.
