# Plan: gunfire effects — a round cartoon muzzle flash, a flat tracer, sparks and puffs on impact

> Superseded in part by plan [bullet-effects](bullet-effects.md) (#51): tracers now fly (200 m/s, per-gun look; the
> fixed 80 ms tracer of D8 is gone), impacts land when their tracer arrives, add shot marks, chips and dirt, and a
> body hit is a hit burst with a body flash instead of coloured sparks (D9); the own gun throws casings.

Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Duel**, **Muzzle**, **Shot**, **Hit**; adds **Tracer**, **Muzzle
flash**, **Impact**), plans [muzzle](muzzle.md) (the muzzle point and light), [arena](arena.md) D5 (a shot's length
ends at the first wall, cover or floor, else `MAX_SHOT_RANGE`), [cartoon-look](cartoon-look.md) and #32 (the dark
cel-shaded look: hard bands, dark outlines, hot accents).
Qn = the grilling questions (round 1 Q1–Q6, round 2 Q1a–Q1e); answers: all "yes" except Q1 ("more cartoonish, cel
shaded") and Q1a ("kind of round"). Rn = plan-review findings.

## Goal

Firing reads like a cel-shaded cartoon: a round, inked, hard-edged muzzle "bang" held for a few drawings, a flat
tracer that shrinks away, and flat sparks plus popping smoke balls where the shot ends; for the own gun and the enemy's.

## Out of scope

Sound (Q5, a later issue); shell casings; decals or bullet holes that stay; screen shake; any server or protocol
change (the duel phase already sends `enemy_weapon`).

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Flash shape** (Q1, Q1a, R5): round and puffy, not spiky. Outer layer: a scalloped circle `r(θ) = R · (1 + BUMP · sin(n·θ + φ))`, `BUMP` 0.1, `n` a random whole number in 6–8, `φ` random per shot, 48 segments. Mid layer: the same curve (same `n`, `φ`) at 0.75 scale. Core: a plain circle of 0.45 R. Ink: the outer curve pushed out by 0.15 R at every angle (`r(θ) + 0.15 R`), behind the others. Layers are flat, unlit `MeshBasicMaterial`s, depth-tested, colours `EFFECTS.flashCore` / `flashMid` / `flash` / `PALETTE.outline`; the layers are coplanar and stacked by draw order (`renderOrder` ink 1 < outer 2 < mid 3 < core 4, materials with `depthWrite: false`; sparks ink 1 < face 2; tracers 2), not by depth gaps, which would z-fight at duel range (code review); the ink layer is the outline (flat shapes get no OutlineEffect rim, so every effect material except the puffs' is `noOutline`). |
| D2 | **Held drawings** (Q1b): no fading. Drawing 0 for [0, 30) ms: the full bang (scale 1) with flares (D3); drawing 1 for [30, 60): scale 0.7, rotated by a random 20–40° in its plane, no flares; drawing 2 for [60, 90): scale 0.4, core hidden; from 90 ms hidden and free in the pool. |
| D3 | **Flares** (Q1c, kept round per Q1a): drawing 0 adds three rounded ellipse flares, each in outer colour over an ink ellipse 0.15 R larger: one forward along the shot (length 2.2 R, width 0.6 R, from the bang's centre), two at ±60° to it (length 1 R, width 0.4 R). |
| D4 | **Facing** (R2, R7): computed in world space each `update`. The bang turns its normal to the camera (billboard). The flares lie in the plane through the shot direction turned towards the camera (axial billboard); if the shot direction is within 1e-3 of the view line, the camera's up vector picks the plane. Seen from behind the own gun they are edge-on, so the own flash reads as the round bang; the enemy's reads from the side too. The enemy's flash centre is moved R forward along `dir` from the shot origin so it clears the piece's body; the own flash 0.5 R in front of the barrel so it does not cover the gun (playtest). The muzzle point sits at the barrel's height for models whose barrel is not mid-height (`BORE_HEIGHT` in `render/guns.ts`; the pistol's was ≈ 5 cm low, playtest). |
| D5 | **Where** (R1): every effect object lives in `Effects.group` (world space). A flash has a source: `{ type: "world", at, dir }` (world point and direction; the enemy's) or `{ type: "attached", obj, local }` (the own gun: a point in `obj`'s space; direction `obj`'s world −z). An attached flash re-reads `obj`'s world matrix (`updateWorldMatrix(true, false)`) each `update`, so it follows the gun and its kick without being parented to it (`setWeapon`'s `clear()` never touches it). One enemy flash per snapshot (shotgun pellets share one). |
| D6 | **Light** (Q1e, R9): `Effects` owns the muzzle point light (in its group; colour `EFFECTS.flash`, range 8, as today), placed at the latest live flash's world centre and stepped with its drawings: intensity 6 in drawing 0, 3 in drawing 1, 0 from drawing 2 or with no live flash. `Scene`'s `flash` light, `FLASH_MS`, `FLASH_INTENSITY` and `flashUntil` go. |
| D7 | **Size by weapon** (Q4): bang radius R by weapon: pistol 0.12 m, smg 0.10, assault_rifle 0.15, shotgun 0.20, heavy 0.24. Own flash from the own weapon; enemy flash from `enemy_weapon`. |
| D8 | **Tracer** (Q2, Q1d): a flat strip in `EFFECTS.tracer` from origin to `origin + dir · length`, axial-billboarded around its direction, 3 cm wide, its width shrinking linearly to 0 over the existing 80 ms (no fade), then pooled. Its plane uses the same facing and on-the-view-line fallback as the flares (D4): the own tracer runs almost along the view. Replaces the 1-px line for own and enemy tracers. |
| D9 | **Impacts** (Q3, Q1d, R2): at `origin + dir · length` of every server shot event, own included (the own tracer stays immediate; its impact comes with the server's word). No impact when `hit` is the own player (the damage flash covers it) or when `hit` is null and `length ≥ MAX_SHOT_RANGE` (nothing was struck; `MAX_SHOT_RANGE` from `game/arena.ts`). `hit` = the opponent: sparks in the opponent piece's colour, no puffs. `hit` null (wall, cover, floor): sparks in `EFFECTS.spark` and smoke puffs. |
| D10 | **Sparks**: flat 4-point stars over an ink star 1.3× their size, billboarded, size 4 cm, launched from the impact point back along `−dir` within a 60° cone at 3–6 m/s, falling under 9.8 m/s², shrinking linearly to 0 over 250 ms. Count per impact by weapon: pistol 6, smg 5, assault_rifle 7, heavy 9, shotgun 2 (each pellet is its own impact, so a full shotgun volley gives 16). |
| D11 | **Puffs**: toon balls (`toonMaterial(EFFECTS.smoke)`, outlined by the OutlineEffect like any mesh), radius 6–10 cm, placed within 8 cm of the impact, swelling from 0.4 to 1 of their size over 200 ms, then popping (hidden) at 250 ms. 2–3 per world impact; shotgun 1 per pellet (8 per volley). |
| D12 | **Pools** (Q3, R8): fixed pools made once: 4 flashes, 24 tracers, 96 sparks, 32 puffs. An item is free when never used or `now − start` ≥ its duration, checked in `flash`/`tracer`/`impact` as well as `update`; when none is free the oldest live item is reused (acceptable under very fast fire). Nothing is created or disposed per shot; `Effects.group`'s descendant count stays constant. |
| D13 | **Randomness**: an injectable `rand: () => number` (default `Math.random`), so tests are seeded. |
| D14 | **`Effects`** (Q6): `client/src/render/effects.ts`, `class Effects(rand?)` with `group`, `light`, `flash(source, weapon, now)`, `tracer(origin, dir, length, now)`, `impact(at, dir, on, weapon, now)` (`on`: `{ type: "world" }` or `{ type: "body", color: number }`), `update(now, camera)` and `clear()`. Effects are driven by `now`, not frame count. |
| D15 | **`ClientMatch` effects** (R3, R4, R5): it reads `p.enemy_weapon.kind` at `enterDuel` (kept beside the own weapon, cleared in `leaveDuel`). It also keeps the own weapon kind (`p.weapon.kind`) and the opponent's side (from `them`), all three set in `enterDuel` and cleared in `leaveDuel`. Outside a duel (no own id) `enemyShot` is unchanged and no `enemyFlash` or `impact` is given. In a duel: each enemy shot keeps today's `{ type: "enemyShot", origin, dir, length }`; the first enemy shot of the snapshot also gives `{ type: "enemyFlash", origin, dir, weapon }`; every shot passing D9 gives `{ type: "impact", at, dir, weapon, on: { type: "world" } \| { type: "body", side } }` (`weapon` the shooter's; `side` the struck opponent's `Color`, mapped to a colour by `main.ts` with `pieceColor`, so `ClientMatch` stays free of render code). The existing `enemyShot` tests stand. |
| D16 | **Wiring** (R9): `Scene` makes one `Effects`, adds its group, and delegates: `tracer(...)` → `effects.tracer`; `muzzleFlash(now)` (own) → `effects.flash({ type: "attached", obj: weapon group, local: muzzleLocal }, weaponKind, now)`; new `enemyFlash(origin, dir, weapon, now)` and `impact(...)`. `render` applies the kick to the weapon group first, then `effects.update(now, camera)`. `leaveFirstPerson` calls `effects.clear()`. `main.ts` calls the new `muzzleFlash(now)` (no world muzzle needed for it; the tracer still starts at the world muzzle) and handles `enemyFlash` and `impact`. |
| D17 | **Colours**: `EFFECTS` gains `flashMid` 0xffd23a, `flashCore` 0xfff6e0, `spark` 0xffb02e, `smoke` 0x5a5468. |

## Expected behaviours

`client/src/render/palette.test.ts`:

- M2 (D17): every `EFFECTS` colour has `deltaE` ≥ 30 against `arenaFloor` and `arenaWall`, except `smoke` (≥ 15).

`client/src/render/effects.test.ts` (Three.js objects, no WebGL; seeded `rand`):

- E1 (D1): a flash's layers are all `MeshBasicMaterial` with outlines off; sampling 96 angles, ink radius ≥ outer + 0.14 R,
  outer > mid > core; every outer-edge vertex lies within R · (1 ± 0.11) (round, no spikes).
- E2 (D1, D13): two flashes from different seeds have different bump layouts; the same seed gives the same one.
- E3 (D2, D3): at 0 ms drawing 0 is shown with 3 flares; at 35 ms drawing 1 (scale 0.7, rotated 20–40° from drawing 0,
  no flares); at 65 ms drawing 2 (scale 0.4, no core); at 90 ms hidden and free in the pool.
- E4 (D4): after `update` with a camera off to the side of a world flash, the bang's world normal points at the camera
  (dot > 0.999) and the flare plane contains the shot direction; the centre is R along `dir` from the origin; with
  the camera on the shot line, everything is finite.
- E5 (D5): an attached flash's world centre equals `obj.localToWorld(local)`; after moving `obj` and updating, it
  follows; it is never a child of `obj`.
- E6 (D6): light intensity 6, 3, 0 in drawings 0, 1, 2, at the flash's centre; a later flash moves it; 0 with no flash.
- E7 (D7): heavy's bang radius is 2× pistol's; shotgun's > assault rifle's.
- E8 (D12, slice 1): 20 flashes in a row: the descendant count stays that of a fresh `Effects`; the 5th reuses the oldest.
- E9 (D8): a tracer spans origin → origin + dir · length; width 3 cm at 0 ms, 1.5 cm at 40 ms, hidden at 80 ms; seen
  from its own line it stays finite.
- E10 (D9–D11): a pistol world impact shows 6 sparks and 2–3 puffs, a shotgun world impact 2 sparks and 1 puff; sparks
  move away from the surface (velocity · dir < 0) and fall; puffs grow; all hidden by 250 ms. A body impact shows sparks
  in the given colour and no puffs.
- E11 (D12): 500 tracers and 500 impacts later the descendant count is unchanged; `clear()` hides everything and zeroes
  the light.

`client/src/game/clientMatch.test.ts`:

- M1 (D9, D15): in a duel, a snapshot with 8 enemy shotgun pellets gives 8 `enemyShot`s, 1 `enemyFlash` with the enemy
  weapon and 8 impacts; an own shot that hit the opponent gives a `body` impact with the opponent's side and no
  `enemyShot`/`enemyFlash`; an enemy shot that hit me gives no impact; a shot with `hit` null and length 12 gives a
  `world` impact at origin + dir · 12; one with `hit` null and length 100 gives none; an own shotgun pull of 8 pellets
  that hit the opponent gives 8 `body` impacts, no `enemyFlash`, and the hit marker.

## Edge cases

- Effects past their time are hidden even if no frame ran between (driven by `now`).
- Leaving a duel hides every live effect (`leaveFirstPerson` → `clear()`).
- Pool exhausted (very fast fire, two shotgun volleys): the oldest live item is reused; nothing grows.
- The own impact sits at the server's `origin + dir · length` (from the eye) while the own tracer is drawn from the muzzle: they can differ by the muzzle offset (≈ 0.3–0.5 m). Accepted.
- Flash sizes are first guesses, tuned by eye in slice 4 (`npm run dev`).
- A weapon model loading mid-flash (`setWeapon`'s `clear()`): the flash is not its child, so it stays.

## Affected files

`client/src/render/effects.ts` (new) + test, `client/src/render/scene.ts`, `client/src/render/palette.ts` + test,
`client/src/game/clientMatch.ts` + test, `client/src/main.ts`, `GLOSSARY.md` (**Tracer**, **Muzzle flash**, **Impact**
— _Avoid:_ hit, which is a shot that struck and dealt damage), this plan.

## Slices

1. Palette colours (M2); `Effects` flash with its pool and light (E1–E8).
2. Tracer strip (E9), impacts (E10), their pools and `clear()` (E11).
3. `ClientMatch` shot effects (M1).
4. `Scene` and `main.ts` wiring (D16); build; glossary.
