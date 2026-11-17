# Plan: HUD redesign — player cards, duel HUD, debug stats

Issue: #22. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Player card**, **Captured pieces**, **Matchup banner**,
**Debug stats**, **Duel HUD**, **Chess clock**). No wire or server change; client-only. Supersedes the issue's
"cartoon look (#16)" line — main is on the dark cel-shaded look (#32) and the redesign targets that look.

## Goal

Replace the prototype HUD (one-line status, plain bars, always-on monospace debug block) with a dark-look HUD that is
readable at a glance: two **player cards** in the board view, a chunky **duel HUD** (glyph **matchup banner**, health
bars with damage chip-off, ammo with a reload ring), and **debug stats** hidden behind F3. All values keep flowing
through the pure seams (`client/src/ui/text.ts`, `ClientMatch.view`); the redesign is markup, CSS and small pure
helpers.

## Out of scope

New information the game does not already have (only captured pieces are added, derived client-side, D2); sounds;
the menu screens (#23 — unchanged except shared CSS); webfonts (D9); opponent gun models; any server, shared or
protocol change.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Layout** (Q2): board view gets two corner **player cards**: White top-left, Black top-right. Each card: display name + side dot, a row of captured-piece glyphs, the **Chess clock**. The resign/draw cluster stays a bottom-center group, restyled. Cards are HTML shell divs in `client/index.html` (the existing pattern: static ids, adapter sets `textContent`/classes — the XSS rule from `hud.ts`'s header comment is unchanged: no `innerHTML` with user strings). |
| D2 | **Captured pieces** (Q1): derived client-side, no wire change. New pure helper `captured.ts` next to `clientMatch.ts`: `capturedBy(board: Board): Record<Color, PieceKind[]>` where `capturedBy.white` = the black pieces no longer on the board (what White has taken). Naive multiset diff misreads promotions, so: `missing[k] = max(0, initial[k] − onBoard[k])`, `extra[k] = max(0, onBoard[k] − initial[k])` for non-pawn kinds; `promoted = min(Σextra, missing.pawns)`; result pawns = `missing.pawns − promoted`, result non-pawns = `missing[k] + extra[k]`. (A promoted piece that is later captured counts as its promoted kind — the material truth.) Each list is sorted by piece value descending. `initial` is the standard setup (8 pawns, 2 each of rook/knight/bishop, 1 queen), defined once in the helper. |
| D3 | **View shape**: `MatchView` grows (all fields computed in `ClientMatch.view`, unit-tested): `cards: { white: PlayerCardView; black: PlayerCardView } \| null` — chess phase only; `status: string \| null` survives **only** as the rejoin line (and `""` in a duel, both as today); `duelHud` gains `urgent: boolean` and a structured weapon. `PlayerCardView = { name, side, toMove, checked, lowTime, clockMs, captured }`; `lowTime` = that side's locally-counted clock `< 30_000` ms (crimson + pulse). `checked` comes from storing `match_state.check` (already on the wire, `protocol.ts:166`) in `shown`. Own display name: `ClientMatch` gains `setName(name)`; `main.ts` calls it where it already handles the `matchStarted` effect (it knows the name it sent in `join`). `DuelHudView` becomes `{ banner, timer, urgent, myHealth, enemyHealth, weapon: { name, ammo, magazine, reloadProgress } }`; no names in the duel HUD (names live on the cards). |
| D4 | **Text fns**: `text.ts` keeps owning every string. `pieceGlyph(kind): "♚"\|"♛"\|"♜"\|"♝"\|"♞"\|"♟"` (filled glyphs; side colour is CSS, so one glyph set serves both). `duelHud` returns the D3 shape: banner `"♝ vs ♟"` (attacker first, as today), `urgent` = duel time left ≤ 10 s (never during the waiting-grace line), timer/health semantics unchanged. `weaponHud`'s `"Pistol 7/8"` string is superseded by the structured weapon: keep a `weaponName(kind)` helper and delete `weaponHud`. `clockText` is reused for card clocks. Cards themselves render from structured fields in the adapter — no card text-fn. |
| D5 | **Reload ring**: `WeaponModel.reloadProgress(): number \| null` (ticks, pure) — `null` when not reloading, else `1 − (reloadUntil − tick)/reload_ticks` clamped to 0..1; exposed through `duelHud.weapon.reloadProgress`. The ring is a `conic-gradient` whose angle is set from the view (CSS var on the element); hidden when `null`. |
| D6 | **Chip-off** (Q4): adapter-side memory, like the damage flash. Each health bar gains a `.chip` layer under the `.fill`; `Hud` remembers the last shown width per bar: on a decrease the chip is set to the old width and CSS-transitions down to the new one over 400 ms (crimson); on an increase or `reset()` it jumps with no chip. `null` health (pre-snapshot) shows the "–" dash as today, no chip. |
| D7 | **Check & low time**: check is a `CHECK` badge on the checked side's card (Q6) — the existing board king highlight stays the primary cue. Low time (`< 30 s`) paints that card's clock crimson with a pulse; at `0:00` it stays crimson (clockText already renders "0:00"). Duel timer ≤ 10 s pulses via `.urgent`. |
| D8 | **Duel HUD markup**: banner top-center with large glyphs tinted by each piece's side (CSS `color`, bone vs crimson from the palette vars); timer under it; enemy bar under the banner, own bar bottom-left — bigger, chunkier bars (thicker track, chamfered). Fill colours: own health mint `#3dffa0`, enemy health `--gold` (`#ffa62b`), chip crimson `--accent` (all tunable). Ammo counter `7/8` beside a reload ring; weapon name as a small label. Crosshair: dot for every weapon except the shotgun, which gets a spread circle (a CSS class per weapon kind on `#crosshair`); hit marker and damage flash stay, recoloured only. |
| D9 | **Font & palette**: keep the `system-ui` stack (Q7). Palette stays mirrored: `index.html`'s CSS custom props gain `--side-white: #d8cfbd` and `--side-black: #6e2a3a` (mirroring `palette.ts`'s `whitePiece`/`blackPiece`; the existing "mirrors palette.ts" comment covers them). No other new colours except D8's health fills. |
| D10 | **Debug stats**: hidden by default; F3 toggles (global `keydown` in `main.ts`, ignored while typing in an input). `Hud.setStats` no-ops while hidden, so hidden costs nothing per frame. Toggle state is not persisted — a reload starts hidden. |
| D11 | **Scaling**: CSS `clamp()` on card/banner fonts and paddings so the HUD holds from 1280×720 to 2560×1440; verified manually (no DOM in unit tests). Long display names ellipsize (`text-overflow: ellipsis`). |
| D12 | **Status line**: retired in the chess phase — the cards carry its information (side, opponent, to-move, clocks). `view.status` is non-null only while rejoining, where `cards` is `null` and the old line shows. The duel's `""` (hide) behaviour is unchanged. Toasts, promotion panel, outcome panel and the game over modal are restyled to match (chamfered panels, shared vars) with no behaviour change. |

## Expected behaviours (test cases)

Pure (Vitest):

- C1. `capturedBy` on the initial setup → both lists empty. After plain captures → correct kinds per side, sorted by
  value descending (e.g. White took a knight and a pawn → `[knight, pawn]` on White's card).
- C2. Promotion, promoted piece still on board: white `P7 Q2` (rest unchanged) → Black's card shows `[]` — the
  `promoted` adjustment absorbs the missing pawn, so no white pawn is reported captured.
- C3. Promotion, promoted piece later captured: `P7 Q2 R2 B2 N2` minus one queen → Black's card shows `[queen]`,
  not `[pawn]`.
- C4. `WeaponModel.reloadProgress`: `null` when not reloading; `0` just after `startReload`; approaches `1` as the
  tick nears `reloadUntil`; clamps at `1` if stepped past.
- C5. `pieceGlyph` maps each kind to the filled glyph; `duelHud` banner is `"<attackerGlyph> vs <defenderGlyph>"`.
- C6. `duelHud.urgent`: true at exactly 10 000 ms left, false above, never while the grace/waiting line shows.
- C7. `weaponName` per kind; `weaponHud` is gone (no remaining imports).
- V1. `view(now)` in the chess phase returns both cards: names placed by side (mine via `setName`, opponent via
  `match_started`), `toMove` on exactly one card, clocks counted down from `shown.clocks`, `lowTime` false at
  30 000 ms and true just below, `checked` on the side matching `match_state.check`, captured lists from the last
  board; `status` is `null`.
- V2. Rejoining: `status` = "Connection lost, rejoining…", `cards` null, buttons hidden (as today).
- V3. Duel phase: `cards` null, `status` "", duel HUD carries `urgent` and `weapon.reloadProgress` from the
  `WeaponModel`; after `reset()` no cards and empty captured lists on the next match.
- V4. Existing contracts keep passing where semantics survive: `clockText`, `elapsedText`, `drawButtons`,
  `resultText`, grace-line countdown — updated, not weakened.

Adapter / manual:

- Board view: two cards, to-move card highlighted, checked card badged, clocks red under 30 s; buttons bottom-center;
  no status line. Rejoin shows only the status line.
- Duel: banner glyphs, timer pulses in the last 10 s, health chips fade on damage, ammo ring fills during reload,
  shotgun crosshair shows the spread circle, hit marker and damage flash as before.
- F3 shows/hides the debug stats; hidden by default and after reload. Layout holds at 1280×720 and 2560×1440.

## Edge cases

- Promotion double-counting: covered by C2/C3's `promoted` adjustment; a promoted-then-captured piece reports as its
  promoted kind (material truth).
- `lastBoard` is `null` until the first `match_state`: `capturedBy` only runs on a live board (cards exist only in
  the chess phase, which implies a state arrived).
- Captured row overflow: up to 15 glyphs per card — the row wraps and shrinks via CSS (no test; manual).
- Clock at zero: `clockText` → "0:00", `lowTime` stays true.
- Health `null` before the first snapshot: dash, no chip, no transition.
- Auto-reload on empty magazine and manual R share the same ring path.
- Resign two-click confirm, draw-offer state machine, outcome queue and duel tally are untouched.
- F3 while the name input is focused is ignored (no accidental toggles while typing).

## Affected files

- `client/src/game/captured.ts` (new, D2) + `captured.test.ts` (C1–C3).
- `client/src/game/weapon.ts` (`reloadProgress`, D5) + its test (C4).
- `client/src/ui/text.ts` (`pieceGlyph`, `weaponName`, `duelHud` D3/D4 shape; `weaponHud` removed) + `text.test.ts`
  (C5–C7).
- `client/src/game/clientMatch.ts` (D3 view: `shown.check`, `setName`, cards, urgent/reloadProgress passthrough) +
  `clientMatch.test.ts` (V1–V4).
- `client/src/ui/hud.ts` (`setCards`, chip-off memory D6, stats visibility guard D10, crosshair weapon classes D8),
  `client/index.html` (cards markup + all CSS), `client/src/main.ts` (F3 listener, `setName` wiring).
- Docs: `GLOSSARY.md` (**Player card**, **Captured pieces**, **Matchup banner**, **Debug stats** — done with this
  plan). No CLAUDE.md mirror change (no new hand-mirrored pair). No ADR (client-only, cosmetic, reversible).

## Implementation order

Each slice: tests first, all suites, `npm run build`, commit.

1. **Pure data**: `captured.ts` (C1–C3), `WeaponModel.reloadProgress` (C4), `text.ts` glyph/name/duelHud shape
   (C5–C7).
2. **View assembly**: `clientMatch` cards + duel fields (V1–V4).
3. **Board-view markup**: index.html cards/buttons/CSS, `hud.setCards`, status retirement (D1, D7, D9, D11, D12).
4. **Duel HUD markup**: banner/timer/bars/chip/ammo ring/crosshair (D5 ring, D6, D8).
5. **Debug stats + polish**: F3 toggle (D10), scaling pass, toast/promotion/outcome/game-over restyle; manual
   verification list; full suite + build.
