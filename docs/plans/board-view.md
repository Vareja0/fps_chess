# Plan: client board view and move input

Issue: #6. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Board view**, **First-person view**, **Move**, **Chess phase**,
**Duel**, **Draw offer**, **Result**, **Side**), [ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md)
(TS mirror of the protocol), `docs/plans/match-phases.md` (#5: `MatchState`, `ProposeMove`, `MoveRejected`, draw/resign
messages, rejoin).

## Goal

Make the game playable as chess in the browser: orbit camera over the board, click to select a piece and
move it using the server's legal moves, promotion choice, check / last-move / turn indicators, animated
moves, resign and draw buttons, and a game-over screen with "Play again". Two tabs can play a full game
(captures resolved by the stand-in duel until #7).

## Out of scope

- The real duel (#7) and its UI; the first-person view stays as in #5.
- Move history list, notation, sounds, hover highlight, premoves, drag-and-drop, mobile / touch.

## Decisions

| # | Decision |
| --- | --- |
| D1 | Add **Vitest** (dev dependency). Testable logic lives in pure TS modules with no three.js / DOM: selection, board diff, promotion options, status / result text. `npm test` (`vitest run`) runs it; CI runs it before the build. Vitest **3.x** (works with Vite 6); tests are colocated `*.test.ts` files in `client/src` and import `describe/test/expect` explicitly from `"vitest"` (no globals), so `tsc --noEmit` typechecks them as normal files. Rendering, ray casting and DOM wiring are manual checks. |
| D2 | Board view camera: `OrbitControls` (target `(0,0,0)`), starting behind own side (white `(0,25,-30)`, black `(0,25,30)`); zoom distance 20–70; polar angle 10°–80°; **no pan**. Duel → controls disabled and not updated, first person; after the duel the camera returns to the position it had before the duel and controls are re-enabled. The per-frame `scene.setOverview()` call in `main.ts` is removed (it would fight the controls). |
| D3 | Clicking (chess phase, your turn only): click own piece → select it (square highlight + markers on its legal destinations); click a marked square → propose the move; click another own piece → reselect; click anything else or press Escape → deselect. Not your turn / not chess phase / a move pending (D14) → clicks do nothing and nothing can be selected. |
| D4 | Protocol: `MatchState` gains `check: Option<Color>` and `last_move: Option<ChessMove>`. Client tints the checked king's square red and the last move's two squares yellow. |
| D5 | Promotion: if the clicked destination has promotion moves, a panel offers Queen / Rook / Bishop / Knight (only those present in the legal moves for that from/to, in that order). Escape or clicking outside the panel cancels and keeps the selection. |
| D6 | Animation (`diffMoves(old, new)`): a **source** is a square that held a piece and is now empty; a **destination** is a square whose piece is new (it was empty or held a different piece). Returns `[]` unless the change is explained by **exactly one** source/destination pair with an identical piece (same colour and kind), or **castling** (one side's king and rook each form such a pair); any other sources (e.g. an en-passant victim) may only disappear. Captured pieces just disappear. Anything else (promotion, failed capture, several moves, `old = null`, reset) → `[]` and snap. Moved pieces slide over **200 ms**; the displayed board always equals the server's board at the end. |
| D7 | HUD buttons (HTML, `pointer-events: auto`), chess phase only, hidden during duels and outside a match: **Resign** (D10), draw buttons (D11). |
| D8 | Game-over panel: centred, result text and **Play again**, which sends `join` and resets the client (D13). "reload to play again" is no longer shown anywhere. |
| D9 | `MoveRejected` → a 2 s HUD toast: `illegal` "Illegal move", `not_your_turn` "Not your turn", `wrong_phase` "Wait for the duel to end"; the selection is cleared and the pending flag (D14) released. |
| D10 | Resign: first click turns the button into "Confirm resign?" for 3 s; a second click within 3 s sends `resign`; otherwise it reverts. |
| D11 | Draw buttons: `drawButtons({ inMatch, phase, drawOffer, mySide })` → `hidden` (not in a match or not chess phase) / `offer` (no offer open: "Offer draw") / `pending` (own offer open: disabled "Draw offered…") / `answer` (opponent's offer: "Accept draw" + "Decline"). |
| D12 | `last_move` = last move applied to the board (during a duel still the previous one; after the duel resolves, the capture). `check` = side to move if it is in check on the current board (`Position::Normal` with checkers, checkmate included); `None` otherwise, including exposed-king and finished positions (unreachable until #7; no tint). During a duel `check` can be `Some` (a capture made to escape check leaves the attacker in check while the duel runs). |
| D13 | Play again resets: board meshes, selection, pending flag, highlights, promotion panel, buttons, resign-confirm and toast timers, game-over panel, `last` board for diffing (`null`), status "Waiting for opponent…". No hover highlight; pointer cursor only. Board-view clicks never request pointer lock. |
| D14 | Pending move: after sending `propose_move` the client sets `pending`; it blocks selection and proposals until a `MatchState` for which `stateChanged(prev, next)` is true (D15), or a `MoveRejected`. |
| D15 | Selection, promotion panel and pending flag are cleared only when a `MatchState` changes the board, the side to move, the phase or `last_move` (a draw-offer-only `MatchState` keeps them). |
| D16 | Clicks vs orbit drags: listen on the canvas (`pointerdown` / `pointerup`), primary button (0) only; it is a click only if the pointer moved < 4 px between down and up. Ray-cast first against piece meshes (→ the piece's square), then against an invisible `y = 0` plane (→ the square under the point; outside the board → nothing). |
| D18 | Before `match_started` and between Play again and the next `match_started` the camera keeps its current position (orbit enabled, no clicks act). The `#crosshair` is shown only in the first-person view. Layout: `#status` top centre; buttons in a row under it; toast under the buttons; promotion and game-over panels centred. Orbit camera save / restore lives in `GameScene`. |
| D17 | Highlights: flat translucent squares 0.02 above the board surface, one per marked square; priority when overlapping: check (red `#d33`) > selected (blue `#39f`) > last move (yellow `#fc3`); legal destinations are small green (`#3c6`) discs, drawn on top of any square tint. |

## Wire / server changes

- `shared/src/protocol.rs` `ServerMessage::MatchState` adds `check: Option<Color>` and `last_move: Option<ChessMove>`
  (JSON `"check":"white"|"black"|null`, `"last_move":ChessMove|null`); TS mirror.
- `server/src/rules/mod.rs`: `ChessGame::in_check() -> Option<Color>` per D12; `ChessGame::last_move() -> Option<ChessMove>`
  (set by every successful `play`, including a king capture; for a failed capture the attempted move — unreachable until #7).
- `server/src/game/mod.rs` `state_for` fills both.

## Client modules

- `client/src/game/selection.ts` (pure):
  `type Ctx = { mySide: Color; myTurn: boolean; pending: boolean; board: Board; legalMoves: ChessMove[] }`;
  `type Selection = { from: Square } | null`;
  `type ClickResult = { sel: Selection; propose?: ChessMove; promotion?: { from: Square; to: Square; options: PieceKind[] } }`;
  `click(sel, square, ctx): ClickResult`; `escape(sel): Selection`; `targets(sel, legalMoves): Square[]`;
  `choosePromotion(choice, kind): ChessMove`; `stateChanged(prev, next): boolean` (D15: board, side to move, phase type,
  last move; `prev = null` → `true`).
- `client/src/game/boardDiff.ts` (pure): `diffMoves(old: Board | null, next: Board): { piece: Piece; from: Square; to: Square }[]` (D6).
- `client/src/game/promotion.ts` (pure): `promotionOptions(legalMoves, from, to): PieceKind[]` (D5 order).
- `client/src/ui/text.ts` (pure): `resultText(result, mySide)` (moved from `main.ts`, same strings as #5),
  `rejectText(reason)` (D9), `drawButtons(input)` (D11).
- `client/src/render/scene.ts`: orbit controls; persistent piece meshes keyed by square with animation (keeps the
  `userData.pieceKey` template swap in `loadChessSet`); highlights (D17); `pick(ndcX, ndcY): Square | null` (D16).
- `client/src/ui/hud.ts` + `client/index.html`: buttons, promotion panel, game-over panel, toast.
- `client/src/main.ts`: wiring; remove the per-frame `setOverview`.
- `client/package.json` (`vitest`, `"test": "vitest run"`); `.github/workflows/ci.yml` client job renamed
  "Client (test, typecheck, build)" with `npm test` before `npm run build`.

## Expected behaviours (test cases)

Server / protocol (Rust):

- P1. `MatchState` JSON has `"check":null` and `"last_move":null`; with values: `"check":"white"`, `"last_move"` a `ChessMove` object.
- R1. `in_check()`: start → `None`; after fool's mate `f2f3 e7e5 g2g4 d8h4` → `Some(White)` (checkmate is check); `e2e4 e7e5 d1h5 b8c6`, then `h5f7` played with `Attacker` (check, not mate: `Kxf7` possible) → `Some(Black)`; after a failed capture leaving an exposed king (`4r2k/8/8/8/8/8/4R3/4K3 w - - 0 1`, `e2e8` with `Defender`) → `None`.
- R2. `last_move()`: new game → `None`; after `e2e4` → `Some(e2e4)`; after `e4d5` resolved with `Attacker` (from `rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq d6 0 2`) → `Some(e4d5)`; castling from `r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1` `e1g1` → `Some(e1g1)`.
- G1. Match: the first `MatchState` has `check: None, last_move: None`; after `e2e4` both seats get `last_move: Some(e2e4)`; after `d7d5` and white's capture `e4d5`, the duel-start `MatchState` has `last_move: Some(d7d5)`; after the duel `Some(e4d5)`.
- G2. `e2e4 e7e5 d1h5 b8c6 h5f7` → the last `MatchState` (both seats) has `check: Some(Black)`. (`h5f7` is a capture → duel → the post-duel state carries it.)

Client pure modules (Vitest):

- S1. `myTurn: false` → `click` on own piece returns `sel: null`, no proposal.
- S1b. `pending: true` → same as S1.
- S2. My turn, click own piece with legal moves → `sel = {from}`; `targets` = exactly its legal destinations.
- S3. Click own piece with no legal moves → `sel: null`.
- S4. With a selection, click a non-promotion target → `propose` = that move, `sel: null`.
- S5. With a selection, click another own piece → `sel` = that piece.
- S6. With a selection, click a non-target, non-own square (or `null` square) → `sel: null`, no proposal.
- S7. `escape(sel)` → `null`.
- S8. With a selection, click a promotion target → `promotion = { from, to, options }`, `sel` kept, no proposal; `choosePromotion(that, "knight")` → the knight-promotion `ChessMove`.
- S9. `stateChanged`: identical except `draw_offer` → `false`; different board / side to move / phase type / last move → `true`; `prev = null` → `true`.
- PR1. `promotionOptions` → `["queen","rook","bishop","knight"]` filtered to those in `legalMoves` for that from/to, in that order; `[]` for a non-promotion target.
- B1. Quiet move e2→e4 → `[{white pawn, e2, e4}]`.
- B2. Capture: white pawn e4 → d5 replacing a black pawn → `[{white pawn, e4, d5}]`.
- B3. Castling e1g1 → king e1→g1 and rook h1→f1 (2 entries).
- B4. En passant (white pawn e5→f6, black pawn on f5 vanishes) → `[{white pawn, e5, f6}]`.
- B5. Promotion (pawn e7 gone, queen on e8) → `[]`.
- B6. Failed capture (attacker gone, nothing appears) → `[]`.
- B7. `old = null` → `[]`; identical boards → `[]`; start position vs a mid-game board → `[]`.
- T1. `resultText` per reason × win / loss / draw (same strings as #5).
- T2. `rejectText` per D9.
- T3. `drawButtons`: not in match → `hidden`; duel phase → `hidden`; no offer → `offer`; own offer → `pending`; opponent's → `answer`.

Manual (two tabs, `npm run dev`):

- M1. Each tab starts behind its own side; orbit with drag, zoom with wheel within limits, no pan; a drag never selects.
- M2. On your turn, clicking your piece shows its targets; clicking a target moves it (both tabs update, the piece slides); clicking on the opponent's turn does nothing; clicking a tall piece selects its own square, not the one behind.
- M3. Promotion shows the panel; picking a knight promotes to a knight; Escape keeps the pawn selected.
- M4. Last-move squares tinted yellow; a checked king's square red.
- M5. Capture → first person for 5 s → back to the same orbit view, capture applied.
- M6. Offer draw → other tab shows Accept / Decline, and its own selection is kept; accept → both see the game-over panel; Play again re-queues with a clean board.
- M7. Resign needs the confirm click; the other tab shows "You win — resignation".
- M8. Fool's mate ends with the game-over panel in both tabs.

## Edge cases and errors

- A `MatchState` arriving mid-animation: the running animation jumps to its end; the next diff starts from the previous server board.
- While the promotion panel is open, a click outside it cancels the panel and does not reach the board.
- The promotion panel and selection close when D15 says the state changed, on a duel start, and on `match_ended`.
- `match_ended` and Play again clear the resign-confirm and toast timers.
- Window resize keeps the orbit target at the board centre.

## Implementation order (vertical slices)

Each slice: tests first where there is a test seam, `cargo test`, clippy, `npm test`, `npm run build` green, commit.

1. **Server check / last move**: rules `in_check`, `last_move`; `MatchState` fields + TS mirror (existing Rust tests destructuring `MatchState`, e.g. `server/src/game/tests.rs`, get the new fields or `..`): P1, R1, R2, G1, G2.
2. **Vitest**: add Vitest with one smoke test, `npm test`, CI step and job rename.
3. **Text module**: move result text into `ui/text.ts`; reject text; draw-button state: T1–T3.
4. **Selection + promotion logic**: S1–S9, PR1.
5. **Board diff**: B1–B7.
6. **Orbit camera** (D2, D18), restore after duels; the board keeps rendering through the existing `setBoard`: M1, M5.
7. **Persistent meshes + animation** using `diffMoves`.
8. **Highlights, picking, move input wiring** (D3, D14, D15, D17): M2, M4.
9a. **Promotion panel and toast** (D5, D9): M3.
9b. **Buttons, game-over panel, Play again** (D7, D8, D10, D11, D13): M6–M8.
10. **Docs**: README (how to play), architecture doc (client modules), CLAUDE.md (`npm test`).
