# Plan: piece movement traits in duels

Issue: #14. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Trait**, **Cooldown**, **Motion state**, **Input frame**,
**Snapshot**, **Prediction**, **Duelist**, **Tick**), [ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md),
[ADR-0007](../adr/0007-stateful-shared-movement-step.md), plans [movement-feel](movement-feel.md) (MF-),
[arena](arena.md) (collision D3), [hud](hud.md). Design: `docs/game-design.md` "Movement traits".
Qn = the grilling questions of #14 (all answered "yes" to the recommended answer).

## Goal

Each piece has one trait in duels, run inside the shared deterministic movement step so the server enforces it
(cooldowns included) and the client predicts it exactly; the HUD shows the trait and its cooldown.

## Out of scope

Visual effects or sounds for traits; any cue on the enemy beyond its movement; stamina; blink trails; rebinding keys;
changes to base movement, health, weapons or hitboxes.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Input** (Q1): `InputFrame` gains `ability: bool` (`#[serde(default)]`): "the ability key (Shift) is held in this frame". The client sends `held \|\| pressed since the last sample` (a `Latch`, so a tap shorter than a tick still counts as one held frame). Press-type traits trigger on the **press edge**, detected inside the step against `AbilityState.held` (the previous frame's `ability`). The rook's sprint uses the level (held). The knight ignores `ability` (its trait rides on `jump`). Neutral frames (`InputFrame::neutral`, non-finite inputs) have `ability: false`. |
| D2 | **State** (Q2): `MotionState` gains `ability: AbilityState { cooldown: u16, active: u8, dir: [f32; 2], air_jump_used: bool, held: bool }` (all zero/false at rest, `MotionState::at_rest` included). `cooldown` = ticks until the trait may start again; `active` = ticks of a running dash/charge still to apply; `dir` = its locked horizontal unit direction (x, z). Wire: `EntityState` gains `ability: AbilityState` (no serde default: server and client deploy together, as MF-D4); TS mirror `ability: { cooldown, active, dir, air_jump_used, held }` on the wire, `MotionState.ability` with the same snake_case-free fields in `movement.ts` (`cooldown, active, dir, airJumpUsed, held`). The owning client reconciles its full motion state, ability included: `main.ts`'s snapshot handler maps the wire `ability` (`air_jump_used` → `airJumpUsed`, `dir` as a `[x, z]` tuple) alongside today's `pos`/`vel`/`onGround`. `movement.ts`'s `atRest`, `cloneState` and `neutralFrame` (`ability: false`) are updated. The enemy's entity also carries `ability` (accepted: it is movement state; the HUD never shows it). Cooldowns and `active` count **input frames** (one per tick in normal play, MF-D11), like all movement. |
| D3 | **Trait type**: `shared::movement::Trait { Charge, DoubleJump, DiagonalDash, Sprint, Dash, Blink }` and `trait_for(PieceKind) -> Trait` (pawn Charge, knight DoubleJump, bishop DiagonalDash, rook Sprint, queen Dash, king Blink); TS mirror `traitFor(kind)`. `step(state, input, dt, boxes, trait: Option<Trait>)` (TS `Trait | null`; `None` = no trait, `ability` ignored; existing tests pass `None`) — every caller passes the duelist's trait: the server `Some(trait_for(piece))` stored on its seat struct (`Seat.trait_`, set at seat creation from the seat's piece, passed into `apply_inputs(.., trait)`), the client from its own piece: `ClientMatch`'s `enterDuel` effect gains `myPiece: PieceKind` (the `attacker`/`defender` piece of `myRole`, from the duel `PhaseView` every duel `MatchState` carries — start and rejoin both emit `enterDuel`), and `main.ts` calls `predictor.setTrait(traitFor(effect.myPiece))` next to `predictor.setArena` before any `apply`/`reconcile`. Until a trait is set the predictor uses `null` = no trait (ability ignored), never a wrong one. |
| D4 | **Numbers** (Q3, _tuning_, consts in `movement.rs`, mirrored): `CHARGE_SPEED = 14.0`, `CHARGE_TICKS = 15` (0.5 s), `CHARGE_COOLDOWN = 150` (5 s); `DASH_SPEED = 20.0`, `DASH_TICKS = 6` (0.2 s, 4 m), `DASH_COOLDOWN = 90` (3 s) for both the bishop's and the queen's dash; `SPRINT_SPEED = 13.0`, `SPRINT_TURN = 90°/s` (`PI / 2` rad/s); `BLINK_DISTANCE = 4.0` (one square), `BLINK_COOLDOWN = 300` (10 s), `BLINK_STEP = 0.1` m sweep (positions computed as `start + dir × (i × BLINK_STEP)`, never by repeated addition); double jump: upward speed `JUMP_SPEED`, no cooldown. `trait_cooldown(Trait) -> u16` (Charge 150, DiagonalDash 90, Dash 90, Blink 300, DoubleJump 0, Sprint 0), mirrored as `traitCooldown`. |
| D5 | **Step order** (additions to MF-D2's steps, ADR-0007): (0) `edge = input.ability && !held`; `held = input.ability`; `cooldown = cooldown.saturating_sub(1)`. Then the wish direction (1) as today. (T) **Trigger**: if `edge && cooldown == 0` and the trait is Charge/DiagonalDash/Dash/Blink, start it (D6) and set `cooldown` to its cooldown. (2) Horizontal velocity: if `active > 0`: `(vx, vz) = dir × speed` and `active -= 1` (input, friction and acceleration ignored); else if sprinting (D8) the sprint rule; else today's rule. (3) Jump: today's ground jump; else the knight's air jump (D9). (4) gravity, (5) per-axis collision as today. **A dash/charge slides along walls and ends only when fully blocked**: when this tick applied a dash velocity (the value of `active` before step 2's decrement was > 0) and, after collision, the horizontal speed is below 1e-3 m/s, `active = 0`. The check uses the post-collision velocity, in the same tick as step 2's decrement. A glancing or diagonal dash keeps going along the wall (the blocked axis is zeroed each tick, the other keeps its dash component); a head-on one stops. Finally `air_jump_used = false` when the step ends on the ground. A cooldown therefore allows the next start exactly `cooldown` ticks after the press tick (pressed at tick n, usable again at tick n + cooldown). |
| D6 | **Starts**: **Charge**: `dir` = facing (`(-sin yaw, -cos yaw)`, strafe/back input ignored), `active = CHARGE_TICKS`, speed `CHARGE_SPEED`. **Dash** (queen): `dir` = wish direction normalised; no movement input → facing. **DiagonalDash** (bishop): of the four facing-relative diagonals (forward-left, forward-right, back-left, back-right, each at 45°), the one with the largest dot product with the wish direction (ties: forward before back, left before right); no movement input → forward-left. Both dashes: `active = DASH_TICKS`, speed `DASH_SPEED`. **Blink**: immediate, no `active`: direction as the queen's dash; move the feet along it in `BLINK_STEP` increments up to `BLINK_DISTANCE`, stopping at the last position whose body overlaps no box (so it never crosses or enters a wall; vertical position unchanged); velocity kept. Starting a trait in the air is allowed. |
| D7 | **After** a dash or charge ends, velocity is left as it is; normal acceleration/friction (ground) or air control bring it back. |
| D8 | **Sprint** (rook): sprinting = `input.ability && on_ground && move_z > 0` (start-of-tick ground state). Then: target speed `SPRINT_SPEED`; heading = current horizontal velocity's heading if its speed ≥ 1 m/s, else the wish heading; the heading turns towards the wish heading by at most `SPRINT_TURN × dt`; velocity moves towards `heading × SPRINT_SPEED` with `GROUND_ACCEL × dt` max change (as the normal rule's gap clamp; already at the target → unchanged). Pseudocode: `h = speed >= 1 ? turn_towards(heading(v), heading(wish), SPRINT_TURN*dt) : heading(wish); v = approach(v, h*SPRINT_SPEED, GROUND_ACCEL*dt)`. Not sprinting → today's rule (which pulls speed back towards `MAX_SPEED`). No cooldown, no stamina. A wish heading exactly opposite (180°) turns clockwise (seen from above; the turn sign is taken as positive at a zero cross product). Jumping while sprinting: in the air the normal air rule applies to the sprint's momentum (kept, slowly pulled back by air control). |
| D9 | **Double jump** (knight): `input.jump && !on_ground && !air_jump_used` → `vy = JUMP_SPEED`, `air_jump_used = true`. A ground jump never uses it. Walking off a ledge and jumping in the air uses it. |
| D10 | **Server** (Q2): the duel keeps each seat's trait (from its piece) and passes it to `step` in `apply_inputs`; cooldowns are server state in the authoritative motion state, so a client cannot dash more often by sending `ability` on every frame. |
| D11 | **Client prediction**: `Predictor` gets the trait with `setTrait(t)` (idempotent, set with `setArena` on duel start/rejoin) and passes it to every `step`, including replays in `reconcile`. Reconcile copies the server's `ability` too. |
| D12 | **HUD** (Q4): a pure `traitHud(trait, ability): { name, ready, cooldown: number \| null, active }` in `client/src/ui/text.ts` (`name` from `traitName(trait)`: "Charge", "Double jump", "Diagonal dash", "Sprint", "Dash", "Blink"; `cooldown` = remaining fraction `ability.cooldown / traitCooldown(trait)` while `ability.cooldown > 0` (only traits with a non-zero cooldown ever set it), else `null`; `ready` = cooldown null and (knight) air jump unused; `active` = `ability.active > 0` or (rook) `ability.held`). The duel HUD shows the name and a cooldown ring (CSS conic like the reload ring) next to the ammo, fed from `predictor.state.ability` each frame. Markup by reading (no DOM tests). |
| D13 | **Docs**: `docs/game-design.md` "Movement traits" gets the numbers and the Shift key; CLAUDE.md's mirror line already covers `movement.rs` ↔ `movement.ts` (trait logic is inside it). |

## Expected behaviours (test cases)

Rust in `shared/src/movement.rs` (mirrored in `client/src/game/movement.test.ts`, same inputs and expectations;
positions with the existing tolerances), `dt = 1/30`, no boxes unless stated, yaw 0 (facing −z):

- T1. `trait_for`: pawn Charge, knight DoubleJump, bishop DiagonalDash, rook Sprint, queen Dash, king Blink.
- T2. Edge: holding `ability` for 10 frames as a queen dashes once (one start); releasing and pressing again before
  the cooldown does nothing; pressing on the first tick the cooldown allows starts a second dash.
- T3. Cooldown timing: queen dash pressed at tick 1 → `cooldown == 90` after tick 1; with releases in between,
  a press on tick 90 does not start (cooldown 1 after its decrement) and a press on tick 91 does (0).
- T4. Queen dash with forward input: 6 ticks at 20 m/s along −z → z moved 4.0 m over those ticks; `active` counts
  6→0; tick 7 obeys normal rules: with forward input speed 20 → 18.0 (accel clamp 60 × dt), with no input 20 → 18.33
  (friction 50 × dt).
- T5. Queen dash with no movement input → along the facing; with strafe-right input → along +x.
- T6. Bishop: strafe-right + forward → forward-right diagonal ((+x, −z)/√2); strafe-left only → forward-left
  (tie forward first); back + right → back-right; no input → forward-left.
- T7. Pawn charge with strafe input held → along the facing only, 15 ticks at 14 m/s, cooldown 150.
- T8b. A queen dash at 30° into the east wall (from x = 19.0, wish 30° off +x towards −z) slides: x pinned at 19.6,
  z keeps moving at the dash's z component, `active` keeps counting down.
- T8. Dash into a wall (`placeholder()` boxes): from (0, 0, −26) facing −z (towards the south wall at z = −28),
  queen dash → stops at the wall (z = −27.6), `active` becomes 0 that tick.
- T9. Blink: forward 4 m in the open (pos z −4.0, velocity unchanged, cooldown 300); towards a wall 2 m away
  (`placeholder()`, from z −25.6 facing −z) → stops at most at z −27.6 and its body overlaps no box; never
  crosses a 1 m-thick wall even with distance to spare; blinking in the air over a low cover lands the sweep where the
  body is clear (above it), then falls normally. From rest the blinked z is −4.0 within the step's gravity/collision
  of that tick (horizontal velocity 0), within 1e-3. Air case: from (12, 2.0, 19.0) in the air facing −z, blink → ends at z 15.0, above the low cover centred
  (12, 0.6, 16) (cover top 1.2 < feet 2.0, so no overlap), then falls onto it over later ticks.
- T10. Knight: on the ground `jump` → normal jump, `air_jump_used` false; in the air `jump` → `vy = JUMP_SPEED`,
  `air_jump_used` true; a third press in the air does nothing; after landing it is available again. Non-knights
  get no air jump (jump in the air does nothing, as today).
- T11b. Sprint below 1 m/s takes the wish heading directly; a 180° reversal at 13 m/s turns clockwise by 3° per tick.
- T11. Rook sprint: holding ability + forward from rest on the ground → speed rises past 8 and settles at 13; letting
  go of ability (forward still held) → the first tick takes speed 13 → 11 (accel clamp 2 m/s), then 9, then 8; with sprint at 13 m/s heading −z, turning the wish to +x → after
  1 tick the velocity heading turned by ≤ 3° (90°/s × dt), never more; sprint with no forward input (strafe only)
  → normal rule (cap 8); in the air → normal rule.
- T12. Non-triggering traits ignore `ability` presses' cooldown: a knight's or rook's `cooldown` stays 0.
- T13. Determinism: `step` is pure — the same state + input + trait gives the same result (existing pattern), and
  `MotionState::at_rest` has a zero `AbilityState`.

Protocol (`shared/src/protocol.rs` tests + `client/src/net/protocol` mirror where tested):
- P1. `InputFrame` without `ability` parses (`false`); `EntityState` round-trips `ability`.

Server (`server/src/game/duel/tests.rs`):
- S1. A queen duelist alternating `ability` true/false each frame for 4 s (a press every 2 frames) dashes exactly twice (ticks 1 and 91): positions show
  two dash bursts; the cooldown is server state.
- S2. A pawn's seat uses Charge and a king's uses Blink (the seat's piece decides the trait): the same input
  sequence moves them differently.

Client (`client/src/game/prediction.test.ts`, `client/src/ui/text.test.ts`):
- C1. `Predictor` with `setTrait("dash")`: applying a dash input then reconciling with the server's state after the
  first ack replays the dash identically (no correction when server and client agree).
- C2. `traitHud`: queen with `ability { cooldown: 90, active: 5 }` → `{ name: "Dash", ready: false, cooldown: 1, active: true }`;
  with `cooldown: 89, active: 0` → cooldown `89/90` (`toBeCloseTo`), `active: false`; at cooldown 0 → `ready: true, cooldown: null`; knight with
  `air_jump_used` → `ready: false, cooldown: null`; rook holding → `active: true`.

Manual: each piece's trait in a real duel; no rubber-banding at normal latency; HUD ring counts down.

## Edge cases and errors

- Ability pressed while paused/unlocked: dropped like R/Space (`dropPresses`), neutral frames send `false`.
- A press while a dash is still active: cooldown > 0 → ignored.
- Blink starting next to a wall facing it: may move 0 m; the cooldown is still spent (the press was valid).
- Dash/charge in the air off a ledge: allowed; gravity applies throughout.
- Rejoin / duel start: the body starts `at_rest` → ability state zeroed, cooldown 0.
- Non-finite input frames on the server keep becoming neutral frames (`ability: false`).
- Note (existing, accepted): the server applies every queued frame per tick (up to the input cap), so a client
  bursting frames advances cooldowns as fast as it advances movement; S1 sends one frame per tick. Not addressed here.
- Shift is cleared with the other keys on window blur (correct: held resets); `dropPresses` also drops the Shift latch.

## Affected files / interfaces

- `shared/src/movement.rs` (`AbilityState`, `Trait`, `trait_for`, consts, `step(.., trait)`), `shared/src/protocol.rs`
  (`InputFrame.ability`, `EntityState.ability`).
- `server/src/game/duel/mod.rs` (seat trait, `apply_inputs`, `entities()` ability), `components.rs` if needed.
- `client/src/net/protocol.ts`, `client/src/game/movement.ts` (+ tests), `prediction.ts` (`setTrait`),
  `client/src/input/controls.ts` (Shift latch), `client/src/main.ts` (trait wiring, HUD feed),
  `client/src/ui/text.ts` (`traitName`, `traitHud`), `client/src/ui/hud.ts` + `client/index.html` (trait widget).
- Docs: `docs/game-design.md`, `GLOSSARY.md` (**Cooldown**, **Motion state** now includes trait state), ADR-0007
  Consequences addendum (step signature gains `trait`, state gains `ability`).

## Slices

Rule: every behaviour slice changes the Rust step and its TS mirror together, with mirrored tests.

1. Wire + state, no behaviour: `AbilityState`, `Trait`, `trait_for`, `trait_cooldown`, `InputFrame.ability`,
   `EntityState.ability`, `step(.., trait)` everywhere (Rust + TS mirror; the server already passes
   `trait_for(seat piece)`, the client predictor `null` until slice 8) — T1, T13, P1 (TS: the client always sends
   `ability`; no parsing of old frames needed).
2. Edge + cooldown + queen Dash (T2–T5, T8) in Rust, then the TS mirror.
3. Bishop DiagonalDash (T6), Pawn Charge (T7), mirrored.
4. King Blink (T9), mirrored.
5. Knight DoubleJump (T10), mirrored.
6. Rook Sprint (T11, T12), mirrored.
7. Server: tests S1, S2 (wiring exists since slice 1).
8. Client: Shift latch, `enterDuel.myPiece`, predictor `setTrait` (C1), main wiring.
9. HUD: `traitHud` (C2), widget markup.
10. Docs: game-design numbers + Shift; remove the open-question bullet on trait numbers and "traits (#14)" from
    "Still to build"; ADR-0007 addendum.

Slice 1 also updates every fixture that builds `InputFrame`/`EntityState`/`MotionState` (Rust test helpers,
`prediction.test.ts`, `cameraFeel.test.ts`, `clientMatch.test.ts`, …).
