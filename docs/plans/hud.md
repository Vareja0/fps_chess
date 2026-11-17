# Plan: HUD redesign — player cards, duel HUD, debug stats

Issue: #22. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Player card**, **Captured pieces**, **Matchup banner**,
**Debug stats**, **Duel HUD**, **Chess clock**, **Game over screen**). No wire or server change; client-only.
Supersedes the issue's "cartoon look (#16)" line — main is on the dark cel-shaded look (#32) and the redesign
targets that look.

## Goal

Replace the prototype HUD (one-line status, plain bars, always-on monospace debug block) with a dark-look HUD that
is readable at a glance: two **player cards** in the board view, a chunky **duel HUD** (glyph **matchup banner**,
health bars with damage chip-off, ammo with a reload ring), and **debug stats** hidden behind F3. All values keep
flowing through the pure seams (`client/src/ui/text.ts`, `ClientMatch.view`); the redesign is markup, CSS and
small pure helpers.

## Out of scope

New information the game does not already have (only captured pieces are added, derived client-side, D2); sounds;
the menu screens (#23 — unchanged except shared CSS); webfonts (D9); opponent gun models; any server, shared or
protocol change.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Layout** (Q2): board view gets two corner **player cards**: White top-left, Black top-right. Each card: display name + side dot, a row of captured-piece glyphs, the **Chess clock**. The resign/draw cluster stays a bottom-center group, restyled. Cards are HTML shell divs in `client/index.html` (the existing pattern: static ids, adapter sets `textContent`/classes — the XSS rule from `hud.ts`'s header comment is unchanged: no `innerHTML` with user strings). |
| D2 | **Captured pieces** (Q1): derived client-side, no wire change. New pure helper `client/src/game/captured.ts`: `capturedBy(board: Board): Record<Color, PieceKind[]>`, where `capturedBy.white` = the black pieces no longer on the board (what White has taken). Counting table (defined once in the helper): 8 pawns, 2 each of knight/bishop/rook, 1 queen — **kings are excluded** (a live position always has both; king capture ends the match). For each counted kind: `missing[k] = max(0, initial[k] − onBoard[k])`, `extra[k] = max(0, onBoard[k] − initial[k])`. Promotions absorb missing pawns: `promoted = min(Σ extra, missing.pawns)`; **result pawns = `missing.pawns − promoted`**, **result non-pawns = `missing[k]`** (never `extra` — an extra piece is alive). Sorting: piece value descending (value map in the helper: queen 9, rook 5, bishop 3, knight 3, pawn 1 — glossary **Piece value**), ties by kind order bishop before knight. Inherent limit, accepted: a promoted-then-captured piece reads as the pawn it came from (`P7 Q1` is also a plain pawn capture — no board-only rule distinguishes them; net material is identical). |
| D3 | **View shape**: `MatchView` grows (all fields computed in `ClientMatch.view`, unit-tested): `cards: { white: PlayerCardView; black: PlayerCardView } \| null` — chess phase only; `status: string \| null` survives **only** as the rejoin line (and `""` in a duel, both as today); `duelHud` gains `urgent`, a structured weapon (incl. `kind` for the crosshair class), and structured banner pieces. `PlayerCardView = { name, side, toMove, checked, lowTime, clockMs, captured }`; `lowTime` = that side's locally-counted clock `< 30_000` ms (crimson + pulse). `checked` comes from storing `match_state.check` (already on the wire, `protocol.ts:166`, filled by the server's `in_check`) in `shown` — main.ts's existing `current.check` for board highlights stays untouched; both derive from the same message. Own display name: `ClientMatch` gains `setName(name)`, called by `main.ts` in the `matchStarted` effect handler as `match.setName(auth ? auth.account.username : storedGuestName)` — an **Account**'s display name is its **Username**; `sendJoin` sends `name: ""` when authed, so the join payload is not a source. `DuelHudView = { banner: { attacker: Piece; defender: Piece }, timer, urgent, myHealth, enemyHealth, weapon: { kind, name, ammo, magazine, reloadProgress } }`; no names in the duel HUD (names live on the cards). |
| D4 | **Text fns**: `text.ts` keeps owning every string. `pieceGlyph(kind): "♚"\|"♛"\|"♜"\|"♝"\|"♞"\|"♟"` (filled glyphs; side colour is CSS, so one glyph set serves both). `bannerText(attacker: Piece, defender: Piece): "<glyph> vs <glyph>"` — used for the element's `title`/a11y label and unit-tested; the visible banner is two tinted spans set from `view.banner` (D8). `duelHud` returns the D3 shape: `urgent` = duel time left ≤ 10 s (never while the grace/waiting line shows); timer/health semantics unchanged. `weaponHud`'s `"Pistol 7/8"` string is superseded by the structured weapon: keep a `weaponName(kind)` helper and delete `weaponHud`; the `7/8` / `–/8` ammo composition moves into a small pure
`ammoText(ammo: number | null, magazine: number)` in `text.ts` (the adapter renders `ammoText` + `weaponName` so
the dash convention stays unit-tested). `clockText` is reused for card clocks. Cards themselves render from structured fields in the adapter — no card text-fn. |
| D5 | **Reload ring**: `WeaponModel.reloadProgress(): number \| null` (ticks, pure) — `null` when not reloading, else `1 − (reloadUntil − tick)/reload_ticks` clamped to 0..1; exposed through `duelHud.weapon.reloadProgress`. The ring is a `conic-gradient` whose angle is set from the view (CSS var on the element); hidden when `null`. |
| D6 | **Chip-off** (Q4): adapter-side memory, like the damage flash. Each health bar gains a `.chip` layer under the `.fill`; `Hud` remembers the last shown width per bar: on a decrease the chip is set to the old width and CSS-transitions down to the new one over 400 ms (crimson); on an increase or bar reset it jumps with no chip. `setDuelHud(null)` and `Hud.reset()` both clear the remembered widths, so a new duel never chips from a stale width. `null` health (pre-snapshot) shows the "–" dash as today, no chip. |
| D7 | **Check & low time**: check is a `CHECK` badge on the checked side's card (Q6) — the existing board king highlight stays the primary cue. Low time (`< 30 s`) paints that card's clock crimson with a pulse; at `0:00` it stays crimson (clockText already renders "0:00"). Duel timer ≤ 10 s pulses via `.urgent`. |
| D8 | **Duel HUD markup**: `#duel-banner` is three shell spans — attacker glyph, "vs", defender glyph — each glyph span tinted by its piece's side via a CSS class (bone vs crimson from the palette vars); the adapter sets span `textContent` from `pieceGlyph` and the class from `Piece.color`. Timer under the banner; enemy bar under the banner, own bar bottom-left — bigger, chunkier bars (thicker track, chamfered). Fill colours: own health mint `#3dffa0`, enemy health `--gold` (`#ffa62b`), chip crimson `--accent` (all tunable). Ammo counter `7/8` beside a reload ring; while `reloadProgress !== null` a small "Reloading…" label shows under the counter (replacing today's inline "Reloading…"); pre-snapshot `ammo: null` keeps the "–/8" dash. Weapon name as a small label. Crosshair: dot for every weapon except the shotgun, which gets a spread circle — a `weapon-<kind>` class on `#crosshair` from `view.weapon.kind`; hit marker and damage flash stay, recoloured only. |
| D9 | **Font & palette**: keep the `system-ui` stack (Q7). Palette stays mirrored: `index.html`'s CSS custom props gain `--side-white: #d8cfbd` and `--side-black: #6e2a3a` (mirroring `palette.ts`'s `whitePiece`/`blackPiece`; the existing "mirrors palette.ts" comment covers them). No other new colours except D8's health fills. |
| D10 | **Debug stats**: hidden by default; F3 toggles (global `keydown` in `main.ts`, `preventDefault`, ignored while an input is focused). While hidden, `Hud.setStats` skips the DOM write (the stats object itself is still built in the frame loop — the skip is the write). Toggle state is not persisted — a reload starts hidden. |
| D11 | **Scaling**: CSS `clamp()` on card/banner fonts and paddings so the HUD holds from 1280×720 to 2560×1440; verified manually (no DOM in unit tests). Long display names ellipsize (`text-overflow: ellipsis`). |
| D12 | **Status line**: retired in the chess phase — the cards carry its information (side, opponent, to-move, clocks). `view.status` is non-null only while rejoining, where `cards` is `null` and the old line shows. The duel's `""` (hide) behaviour is unchanged. Because the line is no longer rewritten every frame, `main.ts` switches to `hud.setStatus(view.status ?? "")` so a stale line from a finished match is cleared (`#status:empty` hides the element); `Hud.reset()` also clears it. Toasts, the promotion panel, the outcome panel and the **Game over screen** get an audit pass against the shared vars (any hardcoded colour aligned; panels already use the chamfer cuts) — no behaviour change. |

## Expected behaviours (test cases)

Pure (Vitest):

- C1. `capturedBy` on the initial setup → both lists empty (kings excluded — no phantom entries).
- C2. Plain captures: white down a knight and a pawn, nothing else → Black's card shows `[knight, pawn]`
  (value order); White's card per the actual black losses.
- C3. Promotion alive: white `P7 Q2` (rest unchanged) → Black's card shows `[]` — `promoted` absorbs the
  missing pawn.
- C4. Promotion then capture: the `P7 Q1` position → Black's card shows `[pawn]` (the inherent limit from
  D2; net material identical).
- C5. `WeaponModel.reloadProgress`: `null` when not reloading; near `0` just after a reload starts; climbs
  monotonically, ≈0.978 with one tick left (44/45). (The clamp at 1 is defensive code — `step()` clears the
  reload at `tick >= reloadUntil`, so the value is not observable past 1 through the public API.)
- C6. `pieceGlyph` maps each kind to the filled glyph; `bannerText` is `"<attackerGlyph> vs <defenderGlyph>"`.
- C7. `duelHud.urgent`: true at exactly 10 000 ms left, false above, never while the grace/waiting line shows.
- C8. `weaponName` per kind; `ammoText(null, 8)` → `"–/8"`, `ammoText(7, 8)` → `"7/8"`; `weaponHud` is gone
  (no remaining imports).
- V1. `view(now)` in the chess phase returns both cards: names placed by side (mine via `setName`, opponent via
  `match_started`), `toMove` on exactly one card, clocks counted down from `shown.clocks`, `lowTime` false at
  30 000 ms and true just below, `checked` on the side matching `match_state.check`, captured lists from the last
  board; `status` is `null`.
- V2. Rejoining: `status` = "Connection lost, rejoining…", `cards` null, buttons hidden (as today).
- V3. Duel phase: `cards` null, `status` "", duel HUD carries the banner pieces, `urgent`, and
  `weapon.reloadProgress` from the `WeaponModel`; after `reset()` no cards and empty captured lists on the next
  match.
- V4. Existing contracts keep passing where semantics survive: `clockText`, `elapsedText`, `drawButtons`,
  `resultText`, grace-line countdown — updated, not weakened.

Adapter / manual:

- Board view: two cards, to-move card highlighted, checked card badged, clocks red under 30 s; buttons
  bottom-center; no status line; a finished match's status text is gone in the next match. Rejoin shows only the
  status line.
- Duel: banner glyphs tinted per side, timer pulses in the last 10 s, health chips fade on damage, ammo ring fills
  during reload with the "Reloading…" label, pre-snapshot ammo shows the dash, shotgun crosshair shows the spread
  circle, hit marker and damage flash as before.
- F3 shows/hides the debug stats (and does not trigger browser find-next); hidden by default and after reload.
  Layout holds at 1280×720 and 2560×1440.

## Edge cases

- Promotion reconstruction: C3/C4 pin the convention; a promoted-then-captured piece reports as its origin pawn
  (material-equivalent).
- `lastBoard` is `null` until the first `match_state`: `capturedBy` only runs on a live board (cards exist only
  in the chess phase, which implies a state arrived).
- Captured row overflow: up to 15 glyphs per card — the row wraps and shrinks via CSS (no test; manual).
- Clock at zero: `clockText` → "0:00", `lowTime` stays true.
- Health `null` before the first snapshot: dash, no chip, no transition.
- Auto-reload on empty magazine and manual R share the same ring path.
- Resign two-click confirm, draw-offer state machine, outcome queue and duel tally are untouched.
- F3 while the name input is focused is ignored (no accidental toggles while typing).
- Stale status line after a finished match: cleared via `setStatus(view.status ?? "")` and `Hud.reset()`.

## Affected files

- `client/src/game/captured.ts` (new, D2) + `captured.test.ts` (C1–C4).
- `client/src/game/weapon.ts` (`reloadProgress`, D5) + its test (C5).
- `client/src/ui/text.ts` (`pieceGlyph`, `bannerText`, `weaponName`, `ammoText`, `duelHud` D3/D4 shape;
  `weaponHud` removed) + `text.test.ts` (C6–C8).
- `client/src/game/clientMatch.ts` (D3 view: `shown.check`, `setName`, cards, urgent/reloadProgress/banner
  passthrough) + `clientMatch.test.ts` (V1–V4).
- `client/src/ui/hud.ts` (`setCards`, chip-off memory D6, stats visibility guard D10, crosshair weapon classes
  D8, banner spans), `client/index.html` (cards markup + all CSS), `client/src/main.ts` (F3 listener,
  `setName` wiring, unconditional `setStatus`).
- Docs: `GLOSSARY.md` (**Player card**, **Captured pieces**, **Matchup banner**, **Debug stats** — done with this
  plan). No CLAUDE.md mirror change (no new hand-mirrored pair). No ADR (client-only, cosmetic, reversible).

## Implementation order

Each slice: tests first, all suites, `npm run build`, commit. Every slice leaves every suite green and the build
passing; the view-shape change lands in one slice with its ripple (tests + compiling adapter).

1. **Pure additions**: `captured.ts` (C1–C4), `WeaponModel.reloadProgress` (C5), `pieceGlyph` + `weaponName`
   (the per-kind parts of C6/C8, including `ammoText`). Nothing removed or re-shaped.
2. **View shape**: `DuelHudView` restructure + `duelHud` (C7, bannerText part of C6), `clientMatch` cards +
   `shown.check` + `setName` + status semantics (V1–V4), `weaponHud` removed (C8's no-imports assertion); the
   duel-adapter changes in `hud.ts` are the minimal ones to compile and keep current behaviour (full markup is
   slice 4).
3. **Board-view markup**: index.html cards/buttons/status CSS, `hud.setCards`, stale-status clearing (D1, D7,
   D9, D11, D12).
4. **Duel HUD markup**: banner spans + tinting, timer pulse, bars + chip, ammo + reload ring, crosshair classes
   (D5 ring, D6, D8).
5. **Debug stats + polish**: F3 toggle (D10), scaling pass, shared-vars audit for toasts/promotion/outcome/
   game over; manual verification list; full suite + build.
