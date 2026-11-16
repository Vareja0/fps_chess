# Plan: own shot effects start at the gun's muzzle

Issue: #26. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Muzzle**, **Shot**, **Tracer**), plans
[duel-view](duel-view.md), [weapons](weapons.md), [cartoon-look](cartoon-look.md). No wire or server change.

## Goal

Own tracers and the muzzle flash start at the visible barrel end of the equipped gun instead of a generic spot
beside the camera: the **muzzle** is derived from the weapon's bounding box, and shot effects use the full camera
transform (yaw, pitch, strafe roll, eye height, kick), so the tracer runs parallel to the aim from the barrel and
visually converges on the crosshair (a ~0.3 m offset at the target, per D3's approximation).

## Out of scope

Opponents' tracers (still start at the server's shot origin — they hold no gun models); a flash sprite/billboard;
hit detection (server-side hitscan still starts at the eye, ADR-0001); the missing SMG model (#24 — the SMG keeps
the placeholder box, whose front is used like any other).

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Muzzle point** (Q1): the front face center of the weapon's bounding box in weapon-group space — `(center.x, center.y, min.z)`. The GLBs do have named part nodes (`slide_Armature`, `body_7`, `mag_02`…), but none marks the muzzle tip, so the bbox is the rule. Same call for the fitted model and the placeholder box: `gunMuzzle(obj: THREE.Object3D) → Vec3` in `client/src/render/guns.ts`, computed from the actual object **while it is detached** (its local space is the weapon-group space), called in `setWeapon` before `weapon.add(...)` — both the initial box and the model-load swap allow this. `Box3.setFromObject` returns world coordinates once the child is parented under the camera, so calling it on the attached weapon would silently break the D4 composition. Because `fitGun` centres its result, the value is `(0, 0, −size_z·GUN_SCALE/2)` for a fitted model and `(0, 0, −size_z/2)` for a box. `scene.setWeapon` recomputes it on every weapon change: the initial box **and** the swap when a model finishes loading. |
| D2 | **Flash** (Q2): the existing point light moves from the camera position to the muzzle's world position; duration (50 ms) and intensity unchanged: `muzzleFlash(at: Vec3, now = performance.now())` (the timestamp still drives the decay). No sprite — the light at the barrel end carries it, a cartoon sprite is separable polish. |
| D3 | **Transform** (Q3): `client/src/game/aim.ts` gains `cameraSpaceToWorld(yaw, pitch, roll, point) → Vec3` — a hand-rolled three.js `YXZ` Euler rotation (`R = Ry·Rx·Rz`, the same maths `THREE.Vector3.applyEuler(new THREE.Euler(pitch, yaw, roll, "YXZ"))` performs), matching how `scene.setView` sets the camera. It is client-only cosmetic maths with no server counterpart, so aim.ts's mirror header extends with a note saying so (the CLAUDE.md mirror line is unchanged). Own tracers start at the world muzzle with direction `aimDir(yaw, pitch)` (the server's ray direction from the eye): the line is parallel to the eye ray offset by the muzzle's perpendicular offset (~0.3 m), so it **visually converges on the crosshair** at the target (parallel-ray approximation — exactness would need aiming the tracer through the eye-ray point, which diverges from the server's path beyond it; parallel is the faithful cosmetic). `gunSpot` is removed (its yaw-only approximation is superseded). Enemy tracers are untouched. |
| D4 | **Kick** (Q4): `scene.muzzleCameraSpace(now = performance.now()) → Vec3` = `WEAPON_POS + muzzleLocal + (0, 0, kickOffset(now − lastKick))` — the exact kick at ask time, not a frame-stale read of the weapon group's transform (the fire-effects block runs before `render()` updates the kick). `main.ts` calls `scene.kick()` **before** reading the muzzle, so the just-fired kick applies to this shot's effects and they match where `render()` draws the gun this frame. `main.ts` composes: eye = drawn position + `[0, EYE_HEIGHT + feel.offsetY, 0]` (`EYE_HEIGHT` imported from `aim.ts`; `scene.ts` also switches to that import, dropping its private copy, so the two can't drift); muzzle world = eye + `cameraSpaceToWorld(yaw, pitch, feel.roll, muzzleCameraSpace())`. The fired block runs before this frame's `cameraFeel.update`, so the **previous frame's** `feel` is used (roll and bob change smoothly; a one-frame lag is invisible). |

## Expected behaviours (test cases)

Pure (Vitest, headless like `guns.test.ts`):

- M1. `gunMuzzle` on the `fitGun` test's synthetic gun (10 long, 3 high, 1 thick): after fitting, the muzzle is the
  front face center — `(0, 0, −weaponModelSize(kind)[2]·GUN_SCALE/2)` ± 1e-5. On `weaponMesh(kind)` (the placeholder
  box): `(0, 0, −size_z/2)` exactly.
- M2. `cameraSpaceToWorld` is hand-rolled (no `applyEuler` inside — that would make the test compare three.js with itself) and matches `THREE.Vector3.applyEuler(new THREE.Euler(pitch, yaw, roll, "YXZ"))` for a
  spread of yaw / pitch / roll / point combinations (property check against three.js itself, the same maths the camera
  uses). With zero rotation it is the identity; a forward point maps to `aimDir`.
- M3. `gunSpot` is gone (no remaining imports).

Scene / adapter (manual):

- Own tracers start at the barrel end of each gun and track toward the crosshair; with the pistol the start sits
  visibly further forward than the old 30 cm spot; the SMG starts at its box's front.
- The flash lights the wall beside the barrel, not the screen center.
- Correct while turning, strafing (camera roll), and right after firing (kick): the effects track the gun.

## Edge cases

- A model that loads late or fails: the box's muzzle is used until the swap; the swap updates `muzzleLocal`, so the
  next shots use the model's front. The SMG (no model, #24) always uses its box front.
- Kick decays after 60 ms (`KICK_MS`); asking for the muzzle after that yields the resting position.
- The tracer's obstacle ray (its `ownTracerLength`) starts at the muzzle too, so a tracer never pokes through the
  cover the shot was stopped by.
- No duel / no weapon: `muzzleCameraSpace` is only called while firing in a duel (weapon present).

## Affected files

- `client/src/render/guns.ts` (`gunMuzzle`), `client/src/render/guns.test.ts` (M1).
- `client/src/game/aim.ts` (`cameraSpaceToWorld`; `gunSpot` removed in slice 2), `client/src/game/aim.test.ts`
  (M2, M3; gunSpot test removed).
- `client/src/render/scene.ts` (`muzzleLocal` tracking in `setWeapon`, `muzzleCameraSpace`, `muzzleFlash(at: Vec3)`),
  `client/src/main.ts` (fired block composes eye + muzzle, passes world positions; previous-frame `feel`).
- Docs: `GLOSSARY.md` (**Muzzle**, done with this plan). No CLAUDE.md mirror change (client-only, cosmetic).

## Implementation order

Each slice: tests first, all suites, `npm run build`, commit.

1. **Pure maths**: `gunMuzzle` (M1) and `cameraSpaceToWorld` (M2) with tests. `gunSpot` stays for now (build green).
2. **Scene + wiring**: `muzzleLocal` tracking, `muzzleCameraSpace`, `muzzleFlash(at)`; `main.ts` fired block;
   remove `gunSpot` (M3); manual checks.
