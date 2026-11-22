# Wall flicker (#46)

ADRs relied on: ADR-0007 (the client predicts with the same movement step and reconciles from the
server's motion state), ADR-0002 (hand-mirrored pairs: `shared/src/movement.rs` ↔ `client/src/game/movement.ts`).
Glossary: **Duel**, **Duelist**. No new terms.

## Goal

A duelist pushed against, standing at or sliding along an arena wall or pillar stays flush with it: no
jitter, no teleport, on the server and in client prediction.

## Root cause (found during planning)

- The step pushes a body out of a box to `b.min - BODY_HALF` / `b.max + BODY_HALF`. The box overlap test
  (`overlaps`) is strict with no tolerance.
- The server computes in f32, the client in f64. Starting a replay from the server's f32 flush position,
  the client finds the body overlapping the box by ~1e-7 m on **232 of 304** crypt faces and **208 of 272**
  courtyard faces. The server's own f32 rounding leaves the same sliver on 4 faces per arena.
- An overlapping axis with zero velocity (standing, or sliding along the wall) takes the push-out's
  `else` branch: the body goes to `b.max + BODY_HALF`, the far side of the box. The vertical axis (gravity
  always makes it negative) puts it on the box's top. The next snapshot snaps it back: the flick.
- The ramp test already has this tolerance (`OVERLAP_EPS`, "the push-back's rounding leaves a sliver"); the
  box test does not.

## Out of scope

- Moving the client step to f32 (`Math.fround`), rejected (D1).
- Corners and camera smoothing (the issue's other leads): only looked at if the D3 tests still fail after
  the fix.
- Ramps (already tolerant).

## Decisions

- **D1 Tolerance**: a box overlap thinner than `OVERLAP_EPS` (1e-4 m, the existing constant) on **any**
  axis counts as touching, not overlapping. `overlaps(feet, b)` becomes: each of the six strict
  comparisons gains the margin, e.g. `feet[0] - BODY_HALF < b.max[0] - OVERLAP_EPS` and
  `feet[0] + BODY_HALF > b.min[0] + OVERLAP_EPS`; the same for z, and for y (`feet[1] < b.max[1] -
  OVERLAP_EPS`, `feet[1] + BODY_HEIGHT > b.min[1] + OVERLAP_EPS`). Same change on both sides (ADR-0002).
  A body inside a box by less than 0.1 mm is not pushed at all.
- **D2 Nearer face at zero velocity**: on x and z, when the body overlaps a box on an axis where its
  velocity is exactly 0, it is pushed to the **nearer** face: the `min` side if the body's centre
  (`pos[axis]`) is below the box's centre (`(min + max) / 2`), else the `max` side (a tie goes to `max`).
  Moving bodies keep today's rule (pushed back against the way they moved). The vertical axis is
  unchanged. Both sides. With zero velocity the step cannot know which side the body came from;
  "nearer by centre" is the best guess and never worse than today's always-`max`. On a wall thinner than
  the body (0.8 m) whose middle the body's centre has passed, it lands on the far side, as today; no
  arena box is that thin in a way a body can reach at zero velocity, and D3 covers the real ones.
- **D3 Regression tests over the real arenas**: for every x/z face of every box of the crypt and the
  courtyard (`shared::arena::crypt()` / `courtyard()` on the server, `shared/arenas/<name>.json` in the
  client), a duelist starts flush against the face at the server's f32 position, on the floor or the
  box's bottom, at the face's middle along the other horizontal axis. Faces whose flush start overlaps
  another box or a ramp (with the tolerance), or whose box is entirely above head height or below the
  feet, are skipped. The filter reuses the new tolerant `overlaps` and the ramp test `in_ramp` (both
  private to the step's module: the server test lives in `movement.rs`'s test module; the client test
  copies the two small predicates in the test file, or the module exports them for tests). Skipped faces
  are counted, and more than a third of each arena's floor-reachable faces must be tested (no vacuous pass). (Planned as half; implementing showed the perimeter wall segments overlap their neighbours by 9 cm at both ends, so their end faces are buried and skipped: 140 of 304 crypt faces are tested.) Three inputs, each held for 1 s of ticks (60 ticks of `TICK_DT`):
  - standing (no movement input),
  - pushing into the face,
  - sliding along it (both directions), with no movement into the face,
  and after every tick the position on the face's normal axis stays within 1 cm of the flush position and
  the height never rises above the start (no pop onto the box). Server: the shared step in f32. Client:
  the client step starting from the server's f32 flush position (`Math.fround(Math.fround(face) ∓
  Math.fround(BODY_HALF))`), as a reconcile replay does. The client reads the arena JSON with
  `readFileSync` like the existing `ARENA` fixture in `movement.test.ts` (`{ boxes: Aabb[], ramps: Ramp[] }`,
  `min`/`max` arrays, the same shape as `Aabb`).
- **D4 Docs**: no glossary term, no ADR (a tolerance is easy to change). The movement step's doc comments
  name the tolerance; the plan is the record.

## Expected behaviours (tests)

Server, `shared/src/movement.rs` tests:

- **M1** A body at rest on the floor (y 0) whose footprint overlaps a box by 5e-5 m on x (less than
  `OVERLAP_EPS`), no input → after a step its x and z equal the start exactly, y is 0.
- **M1b** The same body overlapping by 2e-4 m (more than `OVERLAP_EPS`) is pushed out (x changes).
- **M2** A body overlapping a box deeply on x with zero x velocity, its centre on the box's `min` side
  (box x 0..2, body centre x 0.2, no input) → after a step its x is `0 - BODY_HALF` (today: `2 + BODY_HALF`).
  Mirror case on the `max` side (centre 1.8 → `2 + BODY_HALF`).
- **M2b** Thin wall (x 0..0.2), body centre at x 0.15 (past the middle), zero velocity → `0.2 + BODY_HALF`
  (the far side; documented, D2).
- **M3** (D3) every face of the crypt and the courtyard, standing / into / sliding, server f32 step.

Client, `client/src/game/movement.test.ts`:

- **M4** = M1, M1b in the client step.
- **M5** = M2, M2b in the client step.
- **M6** (D3) every face of both arenas, the client step from the server's f32 flush position. Today it
  fails on hundreds of faces. M3 (server) is expected to fail today too, on the few faces whose f32
  push-out leaves a sliver; if it passes before the fix, the test is checked against those faces.
  Result: M3 passed before the fix. The server's 4 sliver faces per arena are the end faces of perimeter
  wall segments (boxes 12–15), buried inside the neighbouring segment, so no body reaches them; the
  flicker is the client replay (M6 failed on 118 crypt and 101 courtyard cases before the fix).

Existing tests (walls stop a duelist, dashes slide and stop at walls, blink stops before walls, ramps)
stay green.

## Edge cases

- A face shared by two touching boxes (flush start overlaps the neighbour): skipped by D3's filter.
- Moving into a wall at speed: unchanged rule (back the way it came), now with the tolerance.
- A body landing on a box top: y unchanged except the tolerance (`feet[1] < b.max[1] - OVERLAP_EPS`); a
  body standing on a top at exactly `b.max[1]` already didn't overlap.

- Blink: its landing check uses `overlaps`, so a blink may now end up to 0.1 mm inside a box face;
  accepted. The existing blink tests stay green.

## Affected files

- `shared/src/movement.rs`: `overlaps` (tolerance), the x/z push-out (D2), tests M1–M3.
- `client/src/game/movement.ts`: the mirror; tests M4–M6 in `movement.test.ts`.
- Doc comments on `overlaps` and the push-out change on both sides. `CLAUDE.md` / `AGENTS.md` need no
  change (the mirrored pair is already listed).

## Slices

1. Arena-wide regression tests first (M3, M6): M6 fails today (red) and proves the bug; then the
   tolerance on both sides (M1, M4) turns them green. If any case still fails, stop and report.
2. Nearer face at zero velocity on both sides (M2, M5).
