# Plan: the hitbox follows the body animation (server body pose in snapshots)

Issue: #56. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Body animation** and **Body pose**, updated/added; **Hitbox**,
**Lag compensation**, **Rewind**, **Snapshot**, **Interpolation**), [ADR-0011](../adr/0011-body-pose-is-server-state.md)
(new), [ADR-0010](../adr/0010-binary-hot-path.md) (binary snapshot), [ADR-0008](../adr/0008-lag-compensation-by-capped-position-rewind.md),
[ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md); plans [body-animation](body-animation.md) (its D2
superseded), [tighter-hitboxes](tighter-hitboxes.md) (elliptical yaw-turned hitbox, `Placed`), [binary-wire](binary-wire.md).
Qn = the grilling questions (all answered "yes"); Rn = plan-review findings.

## Goal

A duelist's hop, lean and squash/stretch (its **Body pose**) are computed by the server each tick, move its hitbox,
are kept in the rewind, and are sent in snapshots; the client draws the opponent in that pose. A shot at the top of a
leaning, hopping piece hits where the piece is drawn.

## Out of scope

Changing how the animation looks (same caps and timing); per-piece animation styles; the own player's camera feel;
dust and footstep sounds (client-side as today); a TypeScript copy of the pose step (Q1).

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Server computes, client draws** (Q1, ADR-0011). One pose step in Rust; the client never computes the drawn pose. |
| D2 | **Pose step** (Q3): `shared/src/pose.rs`, `PoseState::step(&mut self, motion: &MotionState, yaw: f32) -> Pose`, once per server duel tick per duelist (60 Hz, so the per-frame easing `k = 0.2` of body-animation D4/D6 applies per tick unchanged). Ported from `client/src/game/bodyFeel.ts` with these changes: the horizontal velocity input is `motion.vel` (x, z) eased by `k` (instead of Δpos/dt); `vy = motion.vel[1]`; no teleport guard (a blink only moves the position, `movement.rs` `blink`, so the velocity never jumps); a dash's speed (up to 20 m/s) is clamped by `speed01 ≤ 1` and the lean clamp; no dust/stride. Lean: `fwd = −(vx·sin yaw + vz·cos yaw)`, `side = vx·cos yaw − vz·sin yaw`, targets `MAX_LEAN·fwd/MAX_SPEED` and `MAX_LEAN·side/MAX_SPEED` clamped to ±`MAX_LEAN`, eased by `k`. Airborne (`!on_ground`): `fall = max(0, −vy)` saved, `scaleY = 1 + MAX_STRETCH·clamp(vy/JUMP_SPEED, 0, 1)`, hop 0. On the ground: on the landing tick (was airborne), `squash = min(MAX_SQUASH, 0.015·fall)`, `squashLeft = 9` ticks (150 ms), `phase = 0`, the landing tick shows the full squash; else `squashLeft = max(0, squashLeft − 1)`; `scaleY = 1 − squash·squashLeft/9`; `phase += π·HOP_HZ·(1/60)·speed01` with `speed01 = min(1, hypot(vx, vz)/MAX_SPEED)`; `hop = HOP_HEIGHT·speed01·|sin phase|`. Constants as today: `HOP_HEIGHT` 0.10 m, `HOP_HZ` 2.5, `MAX_LEAN` 10°, `MAX_SQUASH` = `MAX_STRETCH` = 0.12, `MAX_SPEED`/`JUMP_SPEED` from `shared::movement`. A fresh `PoseState` (duel start, rejoin keeps the server's) is at rest. Non-finite `motion.vel` or `yaw`: the step returns the last quantized pose unchanged and leaves its state as it was (R4). |
| D3 | **Quantized pose** (Q4): `shared::pose::Pose { hop: u8, forward: i8, right: i8, squash: i8 }` (serde, `#[serde(default)]` at rest = all 0). Quantize: `hop = round(255·hop_m/HOP_HEIGHT)` clamped 0..255; `forward/right = round(127·rad/MAX_LEAN)` clamped −127..127; `squash = round(127·(scaleY − 1)/0.12)` clamped −127..127. Dequantize (`Pose::offset_y`, `forward_rad`, `right_rad`, `scale_y`, `scale_xz = 1/sqrt(scale_y)`): the inverse products. The step returns the quantized `Pose`; **everything downstream (hitbox, rewind, snapshot, drawing) uses the quantized pose**. The internal easing state stays f32 (quantization never feeds back). |
| D4 | **Hitbox** (Q2): `hit_distance(from, d, target_feet, target_yaw, pose, segments)`. After turning into the yawed body frame (tighter-hitboxes D7), the ray goes into the posed model frame, inverting the drawing's transform: the pose group is placed at `(0, offset_y, 0)`, rotated by three.js `rotation.set(−forward, 0, −right)` (Euler XYZ: `R = Rx(−forward)·Rz(−right)`) and scaled `(scale_xz, scale_y, scale_xz)`, so a model point `m` is drawn at `b = T + R·S·m`. Hence `m = S⁻¹·Rᵀ·(b − T)` for the origin and `S⁻¹·Rᵀ·d` for the direction; the ray parameter is unchanged (affine map), so the returned distance stays in world metres. Then the existing elliptical segment test. At rest the result equals today's exactly. |
| D5 | **Rewind**: `Placed { feet, yaw, pose }` (`Copy`, `Default`; `Pose` too); the history stores it; a pull uses the pose of the rewound tick. Storage (R5): a hecs component (implementation: `PoseState` itself, which keeps its last pose, `PoseState::pose()`, so there is one copy) spawned beside `Transform` when the duel is built (`duel/mod.rs` ~152), so a new duel starts at rest and `Duel::entities()` reads it in its query. `Duel::tick` steps each duelist's `Posed` **once per tick** after all of that seat's `apply_inputs` (also when no input was applied: the motion stays as it is), and fills `Placed.pose` (mod.rs ~365). The countdown (`aim_only`) keeps the motion at rest, so the pose eases back to rest. |
| D6 | **Wire** (Q4): `EntityState` gains `#[serde(default)] pose: Pose` (`Pose: Default` = rest); every `EntityState` constructor in tests (`server/src/game/tests.rs`, `duel/tests.rs`, wire tests) gains the field (R6). `visible_to` leaves the pose as is: it is derived from position, velocity and yaw, already visible, so it hides nothing (R8); the own entity's pose is sent too and ignored by its client. Binary snapshot: 4 bytes per entity right after `yaw` (`u8 hop, i8 forward, i8 right, i8 squash`); `wire::VERSION` 1 → 2 (both codecs; a version-1 frame is malformed). `shared/wire/fixtures.json` regenerated with Python `struct.pack` from the layout (as today), each entity gaining its pose. JSON snapshots carry `pose` as `{hop, forward, right, squash}` integers. Existing wire tests updated (R7): `w4_a_two_player_snapshot_is_small` bound +8 bytes (≤ 138), the malformed-frame offsets in `wire.rs` (~408) shift by the 4 new bytes per entity. |
| D7 | **Client** (Q5): `client/src/net/protocol.ts` `EntityState.pose`; `client/src/net/wire.ts` decodes it (version 2). New `client/src/game/pose.ts`: `bodyPose(p: { hop, forward, right, squash }): BodyPose` (the dequantize mirror of D3; inputs may be fractional after interpolation). `Interpolator` interpolates the four pose numbers linearly between the two snapshots, like `pos` (its hand-built output entity, interpolation.ts ~145-160, gains `pose` explicitly; the linear blend of the |sin| hop is at most half a tick off the hitbox, within D8) (R9). `GameScene.sync` applies `applyBodyPose(mesh, bodyPose(e.pose))`; `BodyFeel` is still updated each frame but only for `lastStep` / `lastLanding` (dust); its pose is unused. The own entity's pose is ignored (own body not drawn). Pause: no server ticks, the pose stays. The `?hitboxes` outline moves from the outer body group to its pose group (`body.userData.pose`, set in `meshFor` only), in the same frame and scale as the model, so it leans, hops and squashes with it (R10). |
| D8 | **Gap accepted** (Q6): drawn pose interpolates between ticks, the server uses the newest tick at or before the view tick: up to one tick of pose motion apart, as for positions. |
| D9 | **Docs** (Q7): ADR-0011 (done); GLOSSARY **Body animation** updated and **Body pose** added (done); body-animation plan D2 marked superseded; tighter-hitboxes "Out of scope" line updated; `docs/game-design.md` Movement section (the hitbox moves with the hop, lean and squash); CLAUDE.md + AGENTS.md (identical) mirror list gains `shared/src/pose.rs` (dequantize) ↔ `client/src/game/pose.ts` `bodyPose`, and `EntityState.pose` falls under the existing protocol/wire mirrors. |

## Expected behaviours (tests)

Pose step (`shared/src/pose.rs` tests; 60 steps = 1 s):

- P1 (D2): standing on the ground for 1 s → `Pose::default()` every tick.
- P2 (D2): walking forward (along the facing) at `MAX_SPEED` on the ground for 2 s: `forward` settles at 127 (±1), `right` 0; over the last second `hop` has at least two local maxima ≥ 230 and a minimum ≤ 20 between them (R3).
- P3 (D2): walking to the body's right: `right` settles at 127 (±1), `forward` 0; yaw π/2 with the same world velocity gives the lean on the other axis (lean follows the facing).
- P4 (D2): rising at `JUMP_SPEED` airborne: `squash` = 127; falling: 0; landing after falling at 8 m/s: the landing tick `squash` = round(127·(−0.12)/0.12) = −127 (min(0.12, 0.015·8) = 0.12), then recovering linearly to 0 by the 9th tick after.
- P6 (D2, R4): a non-finite velocity or yaw returns the previous pose unchanged.
- P7 (D5): the countdown: after walking, 1 s of rest motion eases the pose back to `Pose::default()` (forward ≤ 1).
- P5 (D3): quantize/dequantize round trip of extreme and mid values within half a step; `scale_xz = 1/sqrt(scale_y)`.

Hit maths (`server/src/game/duel/combat.rs` tests):

- H1 (D4): at rest (`Pose::default()`), every existing hit test passes unchanged (they now pass the default pose).
- H2 (D4, R1): `UNIFORM_HITBOX` (rx = rz = 0.4, top 1.8), yaw 0, full forward lean (`forward` 127 → 10°). Independent three.js maths: a model point `(0, y, 0)` is drawn at `Rx(−10°)·(0, y, 0) = (0, y·cos10°, −y·sin10°)`. Shots at 1.5 m (implementation: at 1.75 m a shot 0.55 m ahead already passes over the tilted top cap, model height 1.82 > 1.8), the axis there at z = −1.5·tan10° = −0.264. Horizontal shots along +x: on z = −0.55 the leaning body is hit (0.28 m from its axis in the model frame) and the upright body missed (0.55 > 0.4); on z = +0.35 the upright body is hit and the leaning one missed (0.6 m off).
- H3 (D4): sideways lean mirrors H2 on x (same 1.5 m height); yaw π/2 turns the lean with the facing (independent three.js maths).
- H4 (D4, R2): hop 255 (offset 0.1 m): a horizontal shot at 1.85 m, inside the lifted top (1.9 m), hits (an upright body ends at 1.8 m); a shot at 0.05 m, under the lifted feet (0.1 m), misses.
- H5 (D4): squash −127 (scale_y 0.88): a shot at 1.70 m (over the squashed top at 1.584 m) misses; at rest it hits.
- H6 (D5): rewind: a target posed upright for ticks 1–9 and fully leaning from tick 10; a shot through the leaning top at tick 10 with `view_tick 7` misses (upright then), with `view_tick 10` hits.
- H7b (D5, code review): after 30 ticks of walking, combat's newest rewind entry for the walker holds the same pose as its snapshot (`Combat::latest_pose`, test-only).
- H7c (D5): during the duel countdown, walking inputs leave the pose at rest.
- H7 (D5): `Duel::tick` fills the pose: a duelist walking forward for 1 s has a non-default `forward` in its snapshot entity and in combat's checks (via the shot outcome of H2's geometry at the duel level, or via the snapshot entity).

Wire (both codecs):

- W1 (D6): the regenerated fixtures decode/encode byte-exact in Rust and TypeScript, including the pose bytes; a version-1 frame is rejected as malformed.
- W2 (D6): JSON `EntityState` without `pose` deserializes to the default pose.

Client (Vitest):

- C1 (D7): `bodyPose({hop:255, forward:127, right:-127, squash:127})` = `{offsetY: 0.1, forward: MAX_LEAN, right: −MAX_LEAN, scaleY: 1.12, scaleXZ: 1/sqrt(1.12)}`; all-zero → identity; mirrors `shared::pose` dequantize (same literals asserted in both test suites).
- C2 (D7): `Interpolator` halfway between two snapshots gives the mean of their pose numbers.

By eye: a duel against a walking, jumping opponent looks as before (hop, lean, stretch, squash), and with `?hitboxes` the outline leans/hops/squashes with the piece (the debug outline moves to the pose group's frame, D7 note below).

## Edge cases

- `?hitboxes` outline: it now follows the pose too (child of the pose group instead of the outer group), since the hitbox does.
- Non-finite motion → the step keeps its previous pose (guard: skip easing on non-finite input).
- Quantization clamps: a lean target beyond ±MAX_LEAN is already clamped before quantizing.
- A rejoin keeps the server's pose state; the client simply starts drawing the received poses.

## Affected files

- New `shared/src/pose.rs` (+ `lib.rs`), `client/src/game/pose.ts` (+ test).
- `shared/src/protocol.rs` (`EntityState.pose`), `shared/src/wire.rs` + `shared/wire/fixtures.json`, `client/src/net/protocol.ts`, `client/src/net/wire.ts`.
- `server/src/game/duel/mod.rs` (step, `Placed.pose`, entities), `server/src/game/duel/combat.rs` (`Placed`, `hit_distance`, history).
- `client/src/game/interpolation.ts`, `client/src/render/scene.ts` (draw server pose, outline in the pose group).
- Docs (D9).

## Implementation order

1. `shared::pose`: `Pose`, quantize/dequantize, `PoseState::step` (P1–P5).
2. Posed hit maths and `Placed.pose` with the rewind (H1–H6), default pose fed from `Duel::tick`.
3. `Duel::tick` steps the pose; `EntityState.pose` (H7, W2).
4. Binary wire v2 + fixtures, both codecs (W1).
5. Client: `pose.ts` (C1), interpolation (C2), scene draws the server pose, outline in the pose group; check by eye. Steps 4 and 5 ship together (one branch, merged at once): a version-2 server needs the version-2 client (R11).
6. Docs (D9).
