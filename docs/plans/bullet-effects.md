# Plan: better shot effects: travelling tracers, impacts, shot marks, hit bursts, casings (#51)

Issue: #51. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Shot**, **Hit**, **Tracer**, **Impact**, **Shot mark**,
**Hit burst**, **Casing**, **Muzzle flash**, **Arena**, **Board theme**), plans [gunfire-effects](gunfire-effects.md)
(pools, D8–D13), [muzzle](muzzle.md), [arena](arena.md) D5 (tracers end where the shot ended),
[ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md) (hand mirrors). Qn = the grilling questions
(all "yes" to the recommendation); branch `bullet-effects` from `main` after #50 merged (user).

## Goal

Shots read clearly: a tracer flies from the gun to where the shot ended, sized and tinted per gun; the shotgun
shows its pellets (own included); where a shot ends the arena gets chips or dirt and a fading **Shot mark**; a hit
on the opponent gets a **Hit burst** and a body flash; the own gun throws **Casing**s. Client-only, cosmetic; the
server stays authoritative and no protocol change.

## Out of scope

Per-material surfaces (only box vs floor, Q5), marks on duelists, casings from the opponent's gun, casings
colliding with walls, sound changes, enemy random spread prediction (the non-shotgun own tracer stays along the aim),
GPU particles / a particle library, theme-specific effect colours (the effect palette stays one set, as today).

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Travelling tracer** (Q2): a tracer of length `L` and width `W` whose head moves from the origin along `dir` at **200 m/s**, its tail `L` behind the head (clamped at the origin); when the head reaches the shot's end (`length`) the tail keeps going until it too reaches the end, then it is gone. Head at time `t` (s since start): `min(length, 200 t)`; tail: `clamp(200 t − L, 0, length)`; gone when tail = length. A shot shorter than `L` shows as a tracer from origin to head. Pure: `streakAt(t, length, L): { tail, head } \| null` in `client/src/render/streak.ts`; a tracer of length ≤ 0 is never drawn (null at every t). The tracer's life comes from `streakAt` returning null (today's fixed 80 ms `TRACER_MS` goes); the existing tracer tests in `effects.test.ts` (80 ms expiry) are rewritten in slice 3, the pool's take-oldest rule kept. |
| D2 | **Per-gun tracers** (Q2): `L × W` and tint (in `EFFECTS`, palette): pistol 1.2 m × 3 cm, smg 1.0 × 2.5 cm, assault_rifle 2.0 × 3.5 cm, heavy 2.5 × 5 cm, shotgun 0.6 × 2 cm (per pellet). Tints (hex): pistol `0xffd27a`, smg `0xffe9a0`, assault_rifle `0xff9a4a`, heavy `0xff5a3a`, shotgun `0xfff0c0`; the tracer is a flat strip with a darker ink edge (the cartoon outline: a second strip 1.6× wider in `0x2a1a12` behind it, so two meshes per tracer), facing the camera axially as today. Constant table `TRACER_LOOK: Record<WeaponKind, { length; width; tint }>` in `effects.ts`. |
| D3 | **Impact on arrival** (Q2): every impact (sparks, chips/dirt, smoke, shot mark, hit burst, body flash) starts when its tracer's head reaches the end. The `impact` effect from `clientMatch` gains the server shot's `origin`, `length` and `mine` (the shot was mine); `main.ts` (which has the arena) computes the delay and the surface (D5) and calls `scene.impact(at, dir, on, weapon, { delayMs, surface })` → `Effects.impact(…, opts)`. Enemy shot: `delayMs = arrivalMs(length)` (the snapshot is when its tracer starts). Own shot: its tracer started at fire time, about a round trip before the snapshot, so `delayMs = max(0, arrivalMs(length) − (now − lastOwnFireAt))`, `lastOwnFireAt` being the frame time of the latest own trigger pull (main). Both use the server's `origin`/`length` (eye to end), while the own tracer runs muzzle to end (`ownTracerLength`): the few-cm difference is accepted. Hit marker, damage flash and sound stay at once. Pure helper `arrivalMs(length) = 1000 · length / TRACER_SPEED`. |
| D4 | **Own shotgun pellets** (Q3): at fire time the own shotgun draws 8 tracers along the server's fixed pattern — centre pellet along the aim, then 7 at the spread angle (6°) around it, starting at "up" and turning towards "right" — each ending at the arena (`ownTracerLength`). Client mirror `shotgunPattern(yaw, pitch): Vec3[]` in `client/src/game/aim.ts` of `spread()`'s shotgun branch in `server/src/game/duel/combat.rs`, with `SHOTGUN_PELLETS = 8`, `SHOTGUN_SPREAD_DEG = 6` mirrored from `shared/src/weapons.rs`. Fixture `shared/weapons/shotgun_pattern.json`: `{ aims: [{ yaw, pitch, dirs: [[x, y, z] × 8] }] }` for the aims (0, 0), (1.2, −0.3), (−2.5, 0.4). In `combat.rs`'s tests: an `#[ignore]` `write_shotgun_pattern_fixture` regenerates it (`cargo test -p server write_shotgun_pattern_fixture -- --ignored`, like the placeholder fixture), and a normal test reads it (`include_str!` with the relative path) and compares `spread()` within 1e-5. The client test reads the same file (`readFileSync`) within 1e-5. CLAUDE.md/AGENTS.md's hand-mirror list gains: `spread()`'s shotgun pattern in `server/src/game/duel/combat.rs` and the shotgun's `pellets`/`spread_deg` in `shared/src/weapons.rs` ↔ `shotgunPattern`, `SHOTGUN_PELLETS`, `SHOTGUN_SPREAD_DEG` in `client/src/game/aim.ts` (fixture-guarded). Other guns: one own tracer along the aim (their spread is random on the server). |
| D5 | **Surface** (Q4, Q5): what an arena impact landed on, worked out on the client: `surfaceAt(origin, dir, length, boxes, ramps): { kind: "floor" \| "box" \| "ramp"; normal: Vec3 } \| null` in `client/src/game/arena.ts`, called by `main.ts` with the server shot's origin and length and the duel's arena. The end point `p = origin + dir·length`; candidates within 2 cm of `length`: the floor plane y = 0 (normal (0, 1, 0)) if `dir.y < 0`; each box `rayBox` hit, normal = the face the ray entered (the axis whose entry slab bound decided `t`, sign against `dir`); each ramp `rayRamp` hit, normal = its slope normal if the ray entered through the slope, else the entered side face. Nearest wins; none within 2 cm (a shot at max range, or into the bounds above the walls) → `null`: no mark, no chips (sparks only, as today). |
| D6 | **Shot marks** (Q4): a cartoon hole: a dark centre disc `0x1a1418` inside a light chipped rim `0xd8cfc0` (the rim carries the contrast on dark themes, the centre on light ones), diameter 8 cm (shotgun pellet 6 cm), laid flush on the surface 5 mm off it along the normal, random spin about the normal; unlit, `depthWrite: false`, `polygonOffset` (−1, −1) against z-fighting. Marks sit on the collision boxes, which kit arena models may differ from by up to a few cm: a mark can float or sink slightly there — accepted. Pool of **64**; each lives 6 s, fully opaque until 5 s then fading to 0 at 6 s; the oldest is reused when full. World impacts with a surface only (never on duelists, never without a surface). All marks cleared when the duel ends (`clear()`, as today) and on entering one. |
| D7 | **Chips and dirt** (Q5): on a box or ramp surface, 3–5 stone chips (small flat inked shards `0xcfc6b8`, 4–7 cm), thrown off the surface (velocity 2–4 m/s within 60° of the normal), falling with gravity (9.8), spinning, 500 ms, plus today's smoke puff and sparks. On the floor: today's sparks plus one dirt kick (the walk-dust puff, `kick: true`, rising 0.6 m/s) tinted a light dirt colour chosen in slice 7 so that C1 passes (starting from `0xd9c9a3`), no chips. Chips from a pool of 64. |
| D8 | **Hit burst** (Q6): on a body impact, instead of today's small coloured sparks: an 8-point inked star (0.25 m radius, ink 1.3×), in the opponent's piece colour, facing the camera, popping in over 40 ms and shrinking away by 150 ms. Pool of 8 bursts; `clear()` drops them. **Body flash**: `Effects.bodyFlashing(now): boolean` is pure timing (true for 80 ms from the latest body impact's start). Each frame `scene.ts` applies it to the opponent's duel body (the object `sync` keeps for the non-own entity): while flashing, every mesh in it whose material is not `noOutline` is drawn with one shared white unlit material (`MeshBasicMaterial` 0xffffff, outline kept), its own material kept in `userData` and restored when the flash ends or the body is rebuilt. Tested at mesh level in `scene`-free form: a pure `flashMeshes(root, on, white)` in `client/src/render/meshes.ts` (swap and restore) with a test; the scene wiring is manual. |
| D9 | **Casings** (Q7): per own trigger pull (one for the shotgun, not per pellet), a brass casing (a small inked cylinder 1.2 cm × 3.5 cm, `0xd4a23a`) from the gun's ejection point (`muzzleLocal` + (−0.05, 0.02, 0.12) in the gun's frame, i.e. above and behind the muzzle) thrown to the camera's right and up (2.0 m/s right, 1.5 m/s up, ±20 % random), tumbling, falling with gravity, bouncing once on the floor (y = 0: vertical speed × −0.4, horizontal × 0.6; the second floor contact stops it), fading over its last 300 ms, life 1.5 s. Pool of 16. No wall collision. Pure step `casingAt(t, from, vel)` → position, with the single bounce, in `client/src/render/streak.ts` (shared ballistic helpers). |
| D10 | **Pools and cost**: every new object comes from a pool made once (D12 of gunfire-effects); the take-oldest rule applies. Tracer pool grows to 48 (a shotgun volley is 8 own + 8 enemy). Scene objects never grow; the per-call `Vector3`s of today's `impact` become module scratch vectors (no test: a pool-growth test only). |
| D11 | **Themes**: the effect colours stay one fixed set (EFFECTS), readable on every theme's arena: C1 checks the fills that carry contrast — the five tracer tints, the chips, the dirt, the casing — each ΔE ≥ 15 against every theme's `world.floor`, `world.wall` and `world.cover`; for a shot mark, the larger of its centre's and its rim's ΔE is ≥ 15. Ink edges are exempt (the fill carries the contrast). Measured while planning: tints 35–90, casing ≥ 43, chips `0xcfc6b8` ≥ 15, mark max(centre, rim) ≥ 29. |

## Expected behaviours (tests)

`game/clientMatch.test.ts`:
- K1 an `impact` effect carries the shot's `origin`, `length` and `mine` (an enemy shot on the wall: `mine` false; my shot on the opponent: `mine` true); an `enemyShot` effect carries the enemy's `weapon`.

`render/streak.test.ts`:
- S1 `streakAt` (length 0 → null at t 0 and later): length 50, L 2: t 0 → {tail 0, head 0}; t 0.005 → {0, 1}; t 0.1 → {18, 20}; t 0.25 → {48, 50}; t 0.26 → null (the tail reached the end); length 0.5, L 2: t 0.001 → {0, 0.2}, t 0.003 → {0, 0.5}, t 0.013 → null.
- S2 `arrivalMs(50) = 250`, `arrivalMs(0) = 0`.
- S3 `casingAt`: starting at height 1.5 with vy 1.5 it rises, crosses y = 0 once, bounces (vy flips × −0.4, horizontal × 0.6), and after the second contact stays at y = 0; never below 0.

`game/aim.test.ts`:
- P1 `shotgunPattern(yaw, pitch)` returns 8 unit vectors: the first equals `aimDir(yaw, pitch)`; the other 7 are each 6° from it (within 1e-4 rad), evenly spaced around it (consecutive azimuths 2π/7 apart); the second is tilted towards "up".
- P2 golden: for three aims (0, 0), (1.2, −0.3), (−2.5, 0.4) the 8 directions match the fixture `shared/weapons/shotgun_pattern.json` (written by a Rust test from `spread()`), within 1e-5.

`game/arena.test.ts`:
- A1 `surfaceAt` from (0, 1.7, 0) straight down (length 1.7) → floor, normal (0, 1, 0).
- A2 into a box x 2..3 along +x (length 2) → box, normal (−1, 0, 0); onto its top from above → (0, 1, 0).
- A3 onto a ramp's slope from above → ramp, the slope's upward unit normal; into its high side face → that face's normal.
- A4 a shot ending in mid-air (length 100, nothing within 2 cm) → null.

`render/effects.test.ts` (the existing fake-camera style, through `Effects`' public methods and `group`):
- E1 a tracer requested at t0 for length 50 shows a strip whose ends match `streakAt` at t0 + 100 ms, and is hidden at t0 + 300 ms.
- E2 per weapon the strip's width and colour come from `TRACER_LOOK`; a heavy tracer is wider than a smg one.
- E3 an impact with surface box and `delayMs` 250: nothing visible at t0 + 249 ms; at t0 + 251 ms, sparks, chips (3–5) and one shot mark flush with the surface (its normal along the given normal, 5 mm off).
- E4 a floor impact: sparks, a dirt kick, a shot mark facing up, no chips.
- E5 a body impact (delay 0): a hit burst star in the given colour, no sparks, no shot mark; `bodyFlashing` is true at +10 ms and +79 ms, false at +81 ms.
- E5b `flashMeshes(root, true, white)` swaps every outlined mesh's material to `white` and leaves `noOutline` meshes alone; `flashMeshes(root, false, white)` restores the originals; calling it twice with `true` keeps the original (no white saved as original).
- E6 shot marks: the 65th mark reuses the oldest; a mark is opaque at 4.9 s, partly faded at 5.5 s, hidden at 6 s; `clear()` hides all.
- E7 casings: `casing(...)` ×17 keeps 16 visible (oldest reused); one is hidden after 1.5 s.
- E8 pool growth: after warm-up, 200 tracers + impacts + marks + casings add no children to `group`.

`render/palette.test.ts`:
- C1 as D11: tints, chips, dirt, casing ≥ 15 against every theme's floor, wall and cover; each mark's max(centre, rim) ≥ 15.

`server/src/game/duel/combat.rs` (Rust):
- R1 a test writes/compares `shared/weapons/shotgun_pattern.json` (the three aims' directions from `spread()`), like the wire fixtures: fails if the pattern changes without the fixture.

Manual (the user): every gun's tracer looks distinct; the shotgun cone shows; marks, chips and dirt read at range; the hit burst is obvious; casings fly right.

## Review notes (plan review round 2, applied)

- N1 **Own-shot delay** (replaces D3's own-shot rule): `delayMs = max(0, arrivalMs(length) − rttMs)` with the measured
  round trip (`rttMs` in main): an approximation (automatic fire makes "the latest trigger pull" wrong); the own
  tracer of a non-shotgun gun follows the aim while the server shot has random spread, so its impact can land a few
  cm off the tracer's end — both accepted.
- N2 **Pending items**: a delayed item is taken from its pool at request time with `start = now + delayMs` and its
  random values (chip velocities, spin) drawn then; it stays hidden until `start`; the take-oldest rule orders by
  `start`, so a pending item is the newest and is not reused before older ones; `clear()` drops pending items too.
- N3 **Casings**: `scene.casing(now)` places the casing at the gun's muzzle in camera space (`WEAPON_POS + muzzleLocal +
  kick`) plus (−0.05, 0.02, 0.12), turned into world space with the current camera; velocity in camera space (right
  2.0, up 1.5, ±20 %) turned the same way. The second floor contact stops it completely (velocity 0).
- N4 **Floor impact**: sparks + dirt kick + shot mark; no smoke puff on the floor (smoke is for cover and walls).
- N5 **K1 fallback**: `enemyShot.weapon` is `gun?.theirs ?? "pistol"` (no gunfire state only before the first duel
  snapshot); existing `toEqual` expectations on `impact`/`enemyShot` in `clientMatch.test.ts` are updated in slice 1.
- N6 **Hit burst contrast**: its rim is light (`0xfff6e0`, the flash core) instead of dark ink, so a black piece's burst
  reads on dark themes; E5b also asserts the shared white material has no `outlineParameters` (outline kept).
- N7 **Fixture**: the Rust test passes a seeded `StdRng` (the pellet branch ignores it); `include_str!` path
  `../../../../shared/weapons/shotgun_pattern.json`; the server's Docker build already copies `shared/`.
- N8 **Slices**: slice 7 splits into 7a delayed-start pools + shot marks (E6, C1 marks), 7b chips and dirt (E3, E4, C1
  chips/dirt), 7c `main.ts` delay and surface wiring; E8 also covers hit bursts.

## Edge cases

- A shot of length 0 (point-blank into a wall): tracer never visible beyond a dot; impact at once.
- Many simultaneous impacts (heavy + shotgun): pools take the oldest; no growth.
- Duel ends while tracers fly: `clear()` hides everything at once.
- A pause (opponent away): effects run on wall time, as today; nothing new is spawned.
- The own shotgun's predicted pellets and the server's pellets diverge only if the aim sent differs from the drawn one (lag compensation uses the same yaw/pitch): accepted.

## Affected files

New: `client/src/render/streak.ts` (+ test), `shared/weapons/shotgun_pattern.json` (fixture). Changed:
`client/src/render/effects.ts` (+ test), `client/src/render/palette.ts` (+ test), `client/src/render/scene.ts`
(tracer weapon, impact surface, body flash, casings), `client/src/game/aim.ts` (+ test), `client/src/game/arena.ts`
(+ test), `client/src/game/clientMatch.ts` (enemyShot carries the shooter's weapon; impacts carry length — if not
already), `client/src/main.ts` (own pellets, own tracer weapon, surfaces, casings), `server/src/game/duel/combat.rs`
(fixture test), `docs/plans/gunfire-effects.md` (pointer), `docs/game-design.md` (one line), `CLAUDE.md` +
`AGENTS.md` (hand-mirror pair; identical), `GLOSSARY.md` (Tracer, Impact, Shot mark, Hit burst, Casing — done).

## Slices

1. `clientMatch`: `impact` gains `origin`/`length`/`mine`, `enemyShot` gains `weapon` (K1).
2. `streak.ts`: `streakAt`, `arrivalMs` (S1, S2).
3. Travelling, per-gun tracers in `Effects` (rewriting the 80 ms tracer tests) + scene/main passing the weapon (E1, E2, C1 for the tints).
4. Shotgun pattern mirror: Rust fixture and tests (R1), `shotgunPattern` (P1, P2); CLAUDE/AGENTS mirror line.
5. Own shotgun pellets in `main.ts` (wiring; manual).
6. `surfaceAt` (A1–A4).
7. Impacts on arrival with chips / dirt / shot marks (E3, E4, E6, C1 for chips, dirt, marks), `main.ts` delay and surface.
8. Hit burst, `bodyFlashing`, `flashMeshes` (E5, E5b), scene wiring.
9. Casings: `casingAt` (S3), pool and wiring (E7, C1 for the casing).
10. Pool growth (E8).
11. Docs.
