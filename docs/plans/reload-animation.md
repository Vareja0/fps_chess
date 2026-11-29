# Reload animation (#48)

Glossary: **Reload**, **Reload animation** (new), **Weapon**, **Magazine**, **Muzzle**. ADRs relied on: none
changed (the server stays authoritative; this is client rendering only).

## Goal

While the own reload runs, the first-person weapon dips and tilts, then comes back up, lasting exactly the
weapon's reload time, so a reload is visible on the gun and not only on the HUD's reload ring.

## Out of scope

- The enemy's weapon (its ammo and reload state are hidden in the snapshot, plan hide-enemy-state D1).
- Reload timing or rules (`shared/src/weapons.rs`, server-authoritative).
- A per-weapon animation (shotgun pump, etc.; D1).
- Sound: the project has no audio (D5).
- Interpolating between ticks (D7).

## Decisions

- **D1 One curve for all weapons**: a single procedural pose curve, the same for all five weapon kinds,
  driven by the reload's progress (0..1), so it stretches to each weapon's reload time (1.5–3.5 s). No new
  models; the weapon group is moved and rotated.
- **D2 Curve shape**: with `p` the reload progress and `smoothstep(t) = t²(3 − 2t)` (t clamped to 0..1):
  - weight `w(p)`: `smoothstep(p / 0.2)` for `p < 0.2`; `1` for `0.2 ≤ p ≤ 0.8`; `smoothstep((1 − p) / 0.2)`
    for `p > 0.8`.
  - bump `b(p)`: `0.02 · sin(π · (p − 0.45) / 0.2)` for `0.45 ≤ p ≤ 0.65`, else `0` (peak 0.02 m at 0.55: the
    magazine seats).
  - pose: `y = −0.12 · w + b` (metres, camera space), `roll = 0.5 · w` (rad, rotation about z: the gun's side
    turns toward the player), `pitch = 0.25 · w` (rad, rotation about x: nose up).
  - `p = 0` and `p = 1` give exactly the rest pose (all zero). The constants sit together in one place.
- **D3 Early end snaps**: progress null (not reloading: the server corrected it, or the duel ended) is the
  rest pose at once, no ease back. A player cannot cancel a reload, so this is rare.
- **D4 Kick adds on top**: the kick (z) and the reload pose (y, rotations) are independent and both apply,
  e.g. the last pull empties the magazine and starts the reload in the same frame. `muzzleCameraSpace`
  ignores the reload pose: no pull fires during a reload.
- **D5 No sound** (no audio system in the project).
- **D6 Glossary**: **Reload animation** added.
- **D7 Tick granularity**: the pose follows `WeaponModel.reloadProgress` as is (it changes per 60 Hz input
  tick); no interpolation.

## Expected behaviours (tests)

Pure function `reloadPose(progress: number | null): { y: number; roll: number; pitch: number }` in
`client/src/render/meshes.ts` (next to `kickOffset`), tested in `meshes.test.ts`:

- **R1** `reloadPose(null)` → `{ y: 0, roll: 0, pitch: 0 }`.
- **R2** `reloadPose(0)` and `reloadPose(1)` → all zero (rest).
- **R3** `reloadPose(0.3)` (hold, outside the bump) → `y −0.12`, `roll 0.5`, `pitch 0.25`.
- **R4** `reloadPose(0.55)` → `y −0.10` (−0.12 + the 0.02 bump peak), `roll 0.5`, `pitch 0.25`.
- **R5** `reloadPose(0.1)` → half way down (smoothstep(0.5) = 0.5): `y −0.06`, `roll 0.25`, `pitch 0.125`;
  `reloadPose(0.9)` → the same (symmetric rise).
- R3–R5 compare with `toBeCloseTo` (floating point: `(1 − 0.9) / 0.2` is not exactly 0.5).
- **R6** Monotonic: `y` never increases from 0 to 0.2 and never decreases from 0.8 to 1 (sampled every 0.01).

Scene wiring (`client/src/render/scene.ts`, WebGL, not unit-tested): `render(now, reloadProgress)` sets
`weapon.position.y = WEAPON_POS.y + pose.y`, `weapon.rotation.z = pose.roll`, `weapon.rotation.x =
pose.pitch`, and keeps the kick on z. It writes all three on every call, null included, so no stale pose
survives a weapon swap. The weapon points down −z, so a positive rotation about x raises the nose; the roll
sign is confirmed by eye in M1. `main.ts` passes the own reload progress
(`view.duelHud?.weapon.reloadProgress ?? null`): `match.view(now)` is computed once before `scene.render`
and reused by the HUD calls (`view()` only reads match state; neither `scene.render` nor `menu.coversGame()`
depends on the old order).

Manual checks (browser): **M1** press R with a part-empty magazine: the gun dips, tilts, bumps and rises,
ending at rest when the ammo refills (the HUD ring fills alongside). **M2** empty the magazine: the same, and the last pull's muzzle flash and tracer still start at the gun.
**M3** all five weapons (pawn, knight, bishop, rook, queen); the tilt's pivot looks natural on every gun model. **M4** the duel ending mid-reload: the next duel's
gun starts at rest.

## Edge cases

- Progress outside 0..1 cannot happen (`reloadProgress` clamps); the function clamps anyway via smoothstep.
- Leaving first person mid-reload: the weapon is hidden; the next duel starts with a new `WeaponModel`
  (progress null) → rest pose.
- A gun model loading late replaces the box inside the same weapon group, so it inherits the pose.

## Affected files

- `client/src/render/meshes.ts`: `reloadPose` + constants; `meshes.test.ts`: R1–R6.
- `client/src/render/scene.ts`: `render(now, reloadProgress = null)` applies the pose.
- `client/src/main.ts`: `match.view(now)` before `scene.render`, passes the progress.
- `GLOSSARY.md`: **Reload animation** (done during planning).

## Slices

1. `reloadPose` (R1–R6), red then green.
2. Scene and main wiring; typecheck and build; manual checks M1–M4.

Superseded in part by [reload-clips](reload-clips.md) D4: the dip is lighter (5 cm, 0.15 rad roll, 0.1 rad pitch) and the magazine bump is gone, since each gun's own reload clip now shows the magazine.
