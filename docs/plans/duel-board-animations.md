# Plan: duel and board animations

Issue: #54. Builds on [body-animation](body-animation.md), [hitbox-pose](hitbox-pose.md) (ADR-0011: the **Body pose**
is server state and the hitbox takes it), [movement-feel](movement-feel.md) (`cameraFeel.ts`),
[reload-clips](reload-clips.md) and the board's 200 ms slides. Glossary: **Duel intro**, **Duel outro**,
**Elimination**.

## Goal

The duel and the board stop feeling static: each piece moves in its own style and breathes when still, the loser
of a duel falls, the own trait and the gun's draw have feedback, board moves lift and land, a captured piece tips
over, a checked king rocks, and the switch between board and arena is a short move instead of a cut.

## Out of scope

- The enemy's trait use (its trait state is not sent; showing it would change the protocol).
- Skeletal rigs for the chess set; sounds for the new animations.

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | All seven candidates, one slice each, in this order: per-piece style and idle, elimination, own-trait feedback, gun draw, board, duel intro and outro. |
| D2 (Q4, follow-up (a)) | **Per-piece movement style lives in the shared pose step** (`shared::pose`), not in the client, so the hitbox keeps taking the drawn pose (ADR-0011). `PoseState::for_piece(kind)` picks a `Style`: hop height, hop rate, lean, a forward pitch while moving, and how much landing squash and rising stretch it shows. Pawn: hop 0.10 m at 2.5 Hz, lean 10°, full squash (today's). Knight: 0.18 m at 1.8 Hz, lean 10°, +4° forward pitch at full speed. Bishop: 0.05 m at 2.5 Hz, lean 13°. Rook: a 0.015 m bob at 3 Hz (a glide), lean 8°. Queen: 0.08 m at 3.2 Hz, lean 15°. King: 0.06 m at 2 Hz, lean 10°, no squash or stretch. The **Target dummy** moves as a pawn. |
| D3 | **Wider encoding ranges**: the quantized pose keeps its 4 bytes, but the hop byte spans 0..0.2 m (was 0.1) and the leans ±15° (was ±10°); squash stays ±0.12. Mirrored in `client/src/game/pose.ts` (same literals asserted on both sides). |
| D4 (Q5) | **Idle**: on the ground, fading in as the speed drops under 15% of full speed, a duelist breathes: height ±1.5% and a 0–1 cm bob at 0.25 Hz. Part of the pose (the hitbox follows by up to 1–2 cm). |
| D5 (Q2) | **Elimination** (client only, after `duel_ended`): you win: the opponent's piece topples away from you over 0.3 s and sinks; you lose: your camera rolls and drops to the floor while the opponent hops once. |
| D6 (Q3, Q9) | **Duel outro**: 0.4 s in the arena, the elimination playing while the screen fades out, then the board, fading in over 0.25 s. The board takes clicks from the first frame of the outro (picking does not depend on what is drawn); the clocks are the server's, unchanged. |
| D7 (Q9) | **Duel intro**: on a duel's start the board camera swoops toward the capture square for 0.5 s while the captured piece tips over (D10), then the arena fades in. It plays inside the 3 s **Duel countdown** (aim only), so it never costs play. A rejoin into a running duel skips it. |
| D8 (Q6) | **Own-trait feedback**: when your own trait fires, +8° of field of view easing back over 250 ms and the gun swinging down and back; a double jump dips the camera instead of the field-of-view kick. |
| D9 (Q7) | **Gun draw**: at a duel's start (and a practice's) the gun rises from 0.25 m below over 0.5 s, eased; inside the countdown. |
| D10 (Q8) | **Board**: a moved piece lifts in an arc during its 200 ms slide (0.3 squares high, a knight 0.8) and lands with a 60 ms squash; the captured piece tips over in the intro; the king in check rocks ±8° at 1.5 Hz; a checkmated king topples. |
| D11 | Every animation is a pure function of elapsed time (or a pure stepped module), unit-tested, the same at any frame rate; none delays input, aim or the hitbox. |

## Expected behaviours (tests)

Shared pose (`shared/src/pose.rs`):

- P1 standing still breathes: no lean, the hop within 0..1 cm, the squash within ±1.5%, a 4 s period.
- P2 a walking pawn hops to 0.10 m 2.5 times a second and leans 10° (today's feel).
- P8 styles: a knight hops higher (0.18 m) and slower than a pawn and pitches forward; a rook never lifts more than its
  bob plus the breath; a queen leans more than a pawn; a king never squashes on landing.
- P5 the round trip at the new ranges; C1 the client mirror at the same literals.

Client (pure modules):

- E1–E3 `elimination.ts`: topple angle, sink and fade by elapsed time; the own death camera; the winner's hop.
- O1–O2 `duelTransition.ts`: the intro's swoop and fade, the outro's fade, both by elapsed time, ending at rest.
- T1–T2 `cameraFeel.ts`: a trait fire kicks the field of view and eases it back by 250 ms (a double jump dips instead).
- G1 the gun draw offset by elapsed time; the reload and kick still add on top.
- B1–B4 `boardAnim.ts`: the lift arc (knight higher), the landing squash, the check rock, the checkmate topple.

## Affected files

- `shared/src/pose.rs`, `client/src/game/pose.ts` (+ tests); `server/src/game/duel/mod.rs` (`for_piece`).
- New pure modules in `client/src/render/` (`elimination.ts`, `duelTransition.ts`, `boardAnim.ts`) and their use in
  `scene.ts`; `cameraFeel.ts` (trait kick); `meshes.ts` (gun draw); `main.ts` (wiring); `index.html` (the fade).
- `GLOSSARY.md` (Duel intro, Duel outro, Elimination); `docs/game-design.md` if a rule's wording changes.

## As built

- D10's "the captured piece tips over again after the duel if it lost" is left out: the outro's **Elimination**
  already shows the loss, and the board then shows the result at once.
- The duel state gains an optional `capture_square` (both mirrors, `shared/src/protocol.rs` ↔
  `client/src/net/protocol.ts`; absent in a practice) for the intro: during a duel the last move is still the one
  before the capture. En passant names the taken pawn's square.
- A duel state with less than 2.5 s of countdown left (a rejoin, a resend) cuts straight in, without the intro.
- The gun draw restarts when the intro hands over to the arena, so it is seen.
