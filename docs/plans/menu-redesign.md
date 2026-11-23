# Menu redesign (#47)

Glossary: **Menu**, **Header** (was Hub bar), **Ready card**, **Board preview**, **Player hub**, **Home**,
**Profile page**, **History screen**, **Display name**, **Time control**, **Game over screen**, **Client stage**.
ADRs: none new; the menu keeps rendering `ClientFlow`'s view (plan client-flow D20).
Source design: Figma Make export "Chess.com-Inspired FPS Chess Interface" (React + Tailwind, one `App.tsx`),
ported by hand; not copied into the repo. Every constant the port needs is written in this plan.

## Goal

The menu looks like the design: a site-style **Header**, a Play page with the **Board preview** and the
**Ready card**, How to play and Settings pages, a footer; warm dark greys, green accent, Nunito Sans. Every
menu function of today stays reachable.

## Out of scope

- Side choice (White / Random / Black) and the "FPS Chess" mode tile (D4); side preference would be its
  own issue (matchmaking change).
- The in-match HUD, player cards, duel HUD, promotion picker and toast keep their current neon look (D1).
- A live Three.js board as the preview (D8).
- Any `ClientFlow` change: stages, screens, events and commands stay as they are.

## Decisions

- **D1 Scope of the look**: menu pages (Play, How to play, Settings, Profile, History) and the overlays
  splash, rejoining and the game-over modal use the new look; the in-match UI keeps `--accent` etc.
  - **CSS scoping**: every new menu element uses the class `m-screen` (not `.screen`/`.page`/`.panel`),
    and all new rules are written under `.m-screen` (or `#gameover`). Tokens are `--m-*` on `:root`. The
    global `button` rule (cut corners) is reset inside `.m-screen` (`clip-path: none; border-left: 0;
    text-transform: none; letter-spacing: normal; min-width: 0`). The game-over modal is restyled by id
    (`#gameover .box`), so the promotion modal (also `.modal`) is untouched. The old `.screen` rules stay
    for the in-match elements that still use them.
- **D2 Header** (glossary **Header**, replacing the **Hub bar**): on every menu page, guests and accounts.
  - Left: the `♟ fps chess` wordmark with a `3D` tag. Nav: Play, How to play, Settings; an **Account**
    also gets Profile and History, in the order Play, Profile, History, How to play, Settings. The current
    item is underlined green with `aria-current="page"`.
  - **Navigation only**: the wordmark and every nav item dispatch `openPage` for their page and never
    queue; clicking the page already shown is a no-op (no dispatch: re-entering `menu` would reset the
    typed name). The old `#hub-play` (which queued) is removed. The only queue triggers are **Enter
    arena** and Enter in the name field.
  - Right: a guest sees a green dot, "Guest player" and **Log in**; an account sees its **Username**,
    `Rating N` (the cached `view.account.rating`, which the flow already refreshes when Home's profile
    answers) and **Log out** (`logout`). The right side is at most 240 px wide; a long name ends in an
    ellipsis.
  - **Log in** (guest): if `view.screen !== "menu"` it dispatches `openPage menu` and sets a pending-focus
    flag; on the render that shows the guest `menu` page (or at once if already there) `menu.ts` scrolls
    the login card into view and focuses the username field, then clears the flag. It works while the
    login is busy (the field just gets focus). Checked by hand (M2).
  - One breakpoint, **800 px**: below it the nav wraps under the wordmark and the Play page's columns
    stack.
  - **Locked while searching** (D6): the wordmark, every nav item, Log in / Log out and the footer links
    are disabled (`openPage` is ignored by the flow then anyway; disabled shows it).
- **D3 Play page**: title block (eyebrow "A DIFFERENT KIND OF CHESS", headline, subline, D10), then two
  columns: the **Board preview** (left) and the **Ready card** (right, 320 px).
  - **Ready card**: heading "Ready to play?" and "One game. All the action."; a guest's **Display name**
    field (label "Your name", today's validation and error text, Enter starts) or an account's username
    shown read-only; the time-control chips (D5); **Enter arena** (disabled while a guest's name is
    invalid; dispatches `play` as today's Play); the note line (`view.note`).
  - Below the columns, **guests**: the three step cards (01 "Plan your move" — "Read the board and choose
    your next move in 3D."; 02 "Fight for the capture" — "A capture takes you into a first-person duel.";
    03 "Earn your checkmate" — "Win the fight, claim the square. Strategy meets skill.") and a "Save your
    progress" card: "Log in to keep your rating and match history", username, password, Log in / Sign up,
    the login error (today's form and behaviour; busy disables both buttons).
  - Below the columns, **accounts** (**Home**): four stat tiles (Rating, Record, Win rate, Played) from
    `homeTiles()` (D13), and "Last matches" (today's list, status lines, **See all** → History).
  - The flow's `menu` screen is this page for both; no new screen.
- **D4 No side choice, no mode tile.**
- **D5 Time control chips**: the seven presets in three labelled rows Bullet / Blitz / Rapid (today's
  picker, `category()`), the selected chip green with `aria-pressed="true"`; a click dispatches
  `timeControl` as today.
- **D6 Searching, splash, rejoining, game over**:
  - **DOM ↔ screen**: `#menu` (the Play page) shows for the flow screens `menu` **and** `matchmaking`; the
    old `#matchmaking` element is removed. `menu.ts` stops deriving the screen from the DOM: `showing()`
    returns the last rendered `view.screen`, and `coversGame()` uses it (the list is unchanged: pages,
    `matchmaking`, `splash` cover the game; `rejoining` and `null` do not).
  - **Searching** (`matchmaking`): the Ready card shows "Searching for an opponent…" (`aria-live="polite"`),
    the control (`view.searching`), the elapsed time `m:ss` from 0:00 (today's `tick`; `aria-live="off"`)
    and **Cancel** (`cancel`); name, chips and Enter arena are hidden; the Header is locked (D2).
  - **Splash**: covers the game (as today): a centred menu-style card ("vs <opponent>" text from
    `view.splash`) on the plain menu background (`--m-bg`); no Header.
  - **Rejoining**: does not cover the game (as today, on purpose: the frozen match stays behind it): a
    centred menu-style card over a translucent dark backdrop; no Header.
  - **Game over** (`#gameover`, a modal over the game): the same content and buttons, menu card style.
- **D7 Settings**: the game's four settings in the design's style, labels kept: Mouse sensitivity (slider
  0.2–2, step 0.05, value `1.00×`), Field of view (slider 60–100, `75°`), Invert Y (toggle), Volume
  (slider 0–100, `80%`). **Restore defaults** calls `fillSettings(DEFAULT_SETTINGS)` then
  `onSettings(DEFAULT_SETTINGS)` (setting inputs from code fires no `input` event). **Done** → Play
  (`openPage menu`). No graphics quality.
- **D8 Board preview**: a pure function owns the geometry; `menu.ts` draws it.
  - Signature: `boardPreview(flipped: boolean): { squares: { points: [number, number][]; dark: boolean }[];
    pieces: { kind: PieceKind; white: boolean; x: number; y: number; height: number }[] }`, in a
    `0 0 740 570` view box.
  - Projection of board coordinates (col, row in 0..8): `x = 370 + (c - r) * 37`, `y = 135 + (c + r) * 19`.
    Flipped, `(c, r)` becomes `(8 - c, 8 - r)` before projecting: the board turns 180° through the
    projection (pieces stay upright; not a CSS rotate).
  - Square `(col, row)`: its four corners; `dark` when `(col + row)` is odd.
  - Pieces: black on rows 0 (back row) and 1 (pawns), white on rows 6 (pawns) and 7 (back row), so
    unflipped white is nearest the viewer (largest `y`). Back rows in col order rook, knight, bishop,
    queen, king, bishop, knight, rook. A piece stands at its square's centre `(col + .5, row + .5)`.
    Heights: pawn 31, rook / knight / bishop 49, queen / king 62. Pieces are returned back to front
    (ascending `y`).
  - Drawing (`menu.ts`, not tested): squares light `#c5c9a7` / dark `#627a4c`, a base edge and soft
    shadow, each piece a simple silhouette by kind (base ellipse, body, a head shape per kind) in light or
    dark gradients. Written fresh, not copied from the export.
  - The turn button toggles `flipped` (local UI state, not in the flow). Captions: "The board" with "Plan
    here. Fight in first person." `role="img"`, `aria-label="Chess board preview"`.
- **D9 Stack**: vanilla TS + plain CSS in `index.html`; tokens `--m-bg #302e2b`, `--m-header #292824`,
  `--m-card #282723`, `--m-card-2 #2b2a25`, `--m-field #35342e`, `--m-line #45423c`, `--m-text #f1f0e9`,
  `--m-muted #c5c0b6`, `--m-green #a3c96e`, `--m-green-hi #b5da83`, `--m-green-ink #233215`,
  `--m-green-edge #577934`, `--m-focus #abd177`, `--m-eyebrow #b5cc95`. Font: Nunito Sans (400–900) from
  Google Fonts via `<link>`, fallback `system-ui, sans-serif`. Each slice's definition of done: touch
  targets ≥ 44 px and a visible 2 px `--m-focus` focus ring on every new control.
- **D10 Text**: headlines and sublines:
  - Play: "Small board. Big battles." / "Your next move is only the beginning. Step into 3D FPS chess."
  - How to play: "Think like a king. Aim like a pawn." / "Classic strategy, with a first-person twist."
  - Settings: "Make it feel like your game." / "A few simple preferences for your next match."
  - Profile: "Your game, in numbers." / "Rating, record and how it moved."
  - History: "Every match you played." / "Newest first."
  Footer: "fpschess · Strategy meets instinct." and "New here? Learn the basics" (→ How to play). The
  design's placeholder lines are dropped. How to play: the three steps large, then today's rules text
  (better piece better gun with the weapon list, 100 health and 60 s, the 3 s countdown, cover, controls),
  then **Back to play**.
- **D11 Profile and History**: today's content (Profile: name, member since, rating, record, win rate,
  rating graph and statuses; History: the list and status) in menu cards under the title block; the graph
  stroke green. Their Back buttons go (the Header navigates).
- **D12 Testing**: pure parts are unit-tested (Vitest): the Header model, the board geometry and the Home
  tiles. DOM is checked by hand (M-list), as for every menu change so far.
- **D13 Home tiles**: `homeTiles(stats: Half<Profile>, cached: AccountSummary): { rating: string; record:
  string; winRate: string; played: string; note: string }` (in `text.ts`), keeping today's rules: ok → the
  fresh values (`String(rating)`, `accountRecordText`, `winRateText`, `String(matches_played)`), note "";
  loading → the cached rating and played, record and win rate "—", note ""; error → as loading, note the
  error text.
- **D14 Old bar removed** (slice 3): `#hub-bar`, `hubBar()`, `HUB_PAGES` as the bar's list, `body.hub`,
  `--hub-h`, `measureBar`, the `ResizeObserver` and the `body.hub .screen` padding CSS go.

## Expected behaviours (tests)

`client/src/ui/hub.ts` → the Header model:

- **H1** `header("menu", null)` → `{ visible: true, items: ["play", "howto", "settings"], current: "play",
  locked: false }`.
- **H2** `header("profile", account)` → items `["play", "profile", "history", "howto", "settings"]`,
  current `"profile"`, locked false.
- **H3** `header("matchmaking", null)` and with an account → visible, current `"play"`, locked true.
- **H4** `header("splash" | "rejoining" | null, any)` → visible false.
- **H5** `header("howto" | "settings" | "history", account)` → current is that page.
- **H6** `page(screen)`: `menu`, `matchmaking` → `"play"`; `profile`, `history`, `howto`, `settings` →
  themselves; `splash`, `rejoining`, `null` → `null`.
- **H7** `coversGame` unchanged (existing tests stay).

`client/src/ui/boardPreview.ts`:

- **B1** 64 squares, 32 dark; squares `(c, r)` and `(c + 1, r)` differ in `dark`; 32 pieces, 16 white;
  each side has 8 pawns and the back row rook, knight, bishop, queen, king, bishop, knight, rook (by col).
- **B2** unflipped and flipped, the pieces' `y` never decreases (back to front).
- **B3** unflipped, the white pieces' mean `y` is greater than the black pieces' (white nearest); flipped
  it is smaller; counts unchanged.
- **B4** a known point: unflipped, the white king (col 4, row 7) stands at `x = 370 + (4.5 - 7.5) * 37`,
  `y = 135 + (4.5 + 7.5) * 19`, height 62.

`client/src/ui/text.ts`:

- **T1** `homeTiles` ok → the fresh rating, record, win rate, played; note "".
- **T2** loading → cached rating and played; record and win rate "—"; note "".
- **T3** error → as loading, note = the error text.

Manual checks (M):

- **M1** Guest at 1280 px and 375 px: Header (wordmark, nav, Guest player, Log in), title block, Board
  preview + Ready card side by side then stacked, step cards, Save your progress card, footer; no
  horizontal scroll at 375 px; the board turns with its button.
- **M2** Guest: an invalid name disables Enter arena and shows the error; a valid name and Enter starts
  the search; the chips select and persist; Header Log in from How to play opens Play and focuses the
  username field; clicking Play while on Play keeps the typed name.
- **M3** Searching: the Ready card shows the search with a timer from 0:00 and Cancel; the Header and
  footer links are disabled; Cancel returns to the Play page with the name intact.
- **M4** Splash, then the match: the menu disappears and the in-match HUD looks as before (neon, cut
  corners), the promotion picker too.
- **M5** Game over: the modal in the new style; Play again and Main menu work.
- **M6** Account: Header shows Profile, History, username, rating and Log out; Home tiles (loading then
  fresh) and last matches; See all → History; Profile with the green graph; Log out returns to the guest
  layout and clears the password field; an expired login on Profile lands on the guest Play page.
- **M7** How to play and Settings: content per D7/D10; settings apply at once; Restore defaults resets
  the sliders and applies; Done and Back to play → Play.
- **M8** Rejoining after a dropped connection mid-match shows the new-style card over the frozen match.

## Edge cases

- Font fails to load (offline): `system-ui` fallback, layout intact.
- Header while splash / rejoining / in game: hidden (H4).
- Logging in from the guest Play page: the layout switches to the account one (Home under the columns),
  the password field is cleared (client-flow D9, kept).
- An expired login while on Profile or History: the flow returns to the guest `menu`; the Header follows
  the actual screen (H1).
- Enter only starts a match from the name field (no global key binding); an account starts with Enter
  arena.

## Affected files

- `client/index.html`: new menu markup and CSS (Header, Play page, Ready card, Home, guest cards, How to
  play, Settings, Profile, History, splash, rejoining, game-over restyle, footer); the font link; the old
  menu markup, `#hub-bar`, `#matchmaking` and their CSS removed. In-match markup and CSS untouched.
- `client/src/ui/menu.ts`: renders the new markup from the same `FlowView`.
- `client/src/ui/hub.ts` (+ test): `header()`, `page()`; `hubBar()` removed in slice 3; `coversGame` kept.
- `client/src/ui/boardPreview.ts` (+ test): new.
- `client/src/ui/text.ts` (+ test): `homeTiles()`.
- `client/src/main.ts`: no change expected (Restore defaults uses the existing `onSettings`).
- Docs: `GLOSSARY.md` (done), `CLAUDE.md` + `AGENTS.md` (the hub sentence: "a hub bar over Home" → "the
  Header over the Play page with Home").

## Slices

1. Header model: `header()`, `page()` (H1–H6), pure; nothing uses them yet.
2. Board preview geometry (B1–B4); Home tiles (T1–T3).
3. Tokens, font, Header (unlocked) and footer markup + CSS; `menu.ts` renders the Header; old bar removed
   (D14); `showing()` from the view.
4. Play page for guests, Ready card: title block, name, chips, Enter arena (M2).
5. Board preview drawn and turnable (M1).
6. Guest cards below the columns: steps, Save your progress, Header Log in focus (M1, M2).
7. Home for accounts: tiles and last matches (M6 partial).
8. Searching in the Ready card, Header and footer locked; `#matchmaking` removed (M3).
9. Splash, rejoining and game-over styles (M4, M5, M8).
10. How to play and Settings pages with Restore defaults (M7).
11. Profile and History pages (M6).
12. Docs.
