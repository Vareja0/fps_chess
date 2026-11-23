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
    text-transform: none; letter-spacing: normal; min-width: 0`). The splash and rejoining cards carry
    `m-screen` too, and `#gameover` gets the same reset, so their buttons look like the menu's. The game-over modal is restyled by id
    (`#gameover .box`), so the promotion modal (also `.modal`) is untouched. The old `.screen` rules stay
    for the in-match elements that still use them.
- **D1b Shell**: one menu container `#m-root` (class `m-screen`, `position: fixed; inset: 0`, its own
  vertical scroll, background `--m-bg`) holds, in flow: the Header (`position: sticky; top: 0`), the page
  sections (`#menu`, `#howto`, `#settings`, `#profile`, `#history`, each a `<section>` shown one at a
  time) and the footer. `#m-root` shows whenever the flow's screen is a menu page or `matchmaking`; no
  page pads for a fixed bar any more. The footer is on every Header page; its links are disabled in
  `matchmaking`. Splash and rejoining are separate elements outside `#m-root` (D6).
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
  - **Locked while searching** (D6): the wordmark, every nav item, Log in / Log out and the footer link
    are disabled. All of them are `<button>` elements (the wordmark and the footer's "New here? Learn the
    basics", which dispatches `openPage howto`, included), so `disabled` applies. The flow already ignores
    `openPage` and `logout` outside the `menu` stage; disabling shows it.
  - **Model**: `header(screen: Screen, account: AccountSummary | null): { visible: boolean; items:
    HeaderItem[]; current: HeaderItem | null; locked: boolean }` with `HeaderItem = "play" | "profile" |
    "history" | "howto" | "settings"`; `"play"` is the page the flow calls `menu` (`openPage menu`).
    `menu.ts` reapplies the Header on every render where the screen, the account or `locked` changed.
  - Log in in slices 3–5 only dispatches `openPage menu`; the focus arrives in slice 6. A guest's Log in
    outside the `menu` stage is a no-op (the flow ignores it; the focus flag clears, D17).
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
    centred menu-style card over a translucent dark backdrop; no Header. The in-match `#status` line stays
    hidden under it, as under every screen (`showOnly` keeps hiding `#status` whenever the screen is not
    `null`).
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
  - `squares[r * 8 + c]` is the logical square `(c, r)`, flipped or not (the flip changes the points,
    not the index; squares are not sorted by screen position).
  - Square `(col, row)`: its four corners, the projections of `(c, r)`, `(c + 1, r)`, `(c + 1, r + 1)`,
    `(c, r + 1)` in that order (after the flip, so a flipped square's first point is the screen bottom;
    the order is not tied to the screen). Exact numbers (the constants make every point an integer or a
    half), compared with `toEqual`; `dark` when `(col + row)` is odd
    (drawn in the dark colour). `PieceKind` from `../net/protocol`.
  - Pieces: black on rows 0 (back row) and 1 (pawns), white on rows 6 (pawns) and 7 (back row), so
    unflipped white is nearest the viewer (largest `y`). Back rows in col order rook, knight, bishop,
    queen, king, bishop, knight, rook. A piece stands at its square's centre `(col + .5, row + .5)`.
    Heights: pawn 31, rook / knight / bishop 49, queen / king 62. Pieces are returned back to front
    (ascending `y`, ties by ascending `x`). "White nearest the viewer" holds unflipped only.
  - Drawing (`menu.ts`, not tested): squares light `#c5c9a7` / dark `#627a4c`, a base edge and a soft
    shadow; each piece one SVG path per kind (a base, a body, a head that tells the kind apart) filled
    flat light `#e8e5cf` or dark `#3c4337` with a thin outline. Gradients are left for later. Written
    fresh, not copied from the export.
  - The turn button toggles `flipped` (local UI state, not in the flow). Captions: "The board" with "Plan
    here. Fight in first person." `role="img"`, `aria-label="Chess board preview"`.
- **D9b Palette (changed after implementation, user request)**: the menu uses the game's colours, not
  the design's warm greys and green: `--m-bg #0b0a10`, `--m-header`/`--m-card #15121c`, `--m-card-2
  #1f1a29`, `--m-field #0e0c14`, `--m-line #3a3349`, `--m-text #e6e0ee`, `--m-muted #9a90ad`; actions
  crimson (`--m-accent #ff2a4a`, hover `#ff5068`, ink `#050408`, edge `#a3142c`); selection, focus and
  the eyebrow cyan `#2ad8ff`; rating and draws gold `#ffa62b`. The Board preview uses `palette.ts`
  (squares `#4a4560` / `#1c1924`, pieces bone `#d8cfbd` / crimson obsidian `#6e2a3a`). Layout, type and
  shapes stay the design's. The token values in D9 below are superseded.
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
  Every page's title block carries the same eyebrow "A DIFFERENT KIND OF CHESS". The Settings card is
  headed "Game preferences" / "Saved on this device and applied at once." (the design's line said session-only;
  ours persist). Implementation adds these two; noted after the code review.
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
- **D14 Old bar removed** (slice 3b, together with moving every page into `#m-root`, so no page is ever
  left without the padding it relied on): `#hub-bar`, `#hub-play`, the guest-only How to play / Settings
  buttons, `hubBar()`, `HUB_PAGES`, `body.hub`, `--hub-h`, `measureBar`, the `ResizeObserver` and the
  `body.hub .screen` padding CSS go; "hub bar" comments in `hub.ts` / `menu.ts` are updated.
- **D14b Old page CSS in the shell** (slice 3): the sections keep their `.screen` class (and its content
  rules), and `#m-root .screen` overrides `position: static; display: block; background: none; padding:
  0; z-index: auto; place-items: normal`; `.screen.hidden` still hides. The `body.hub .screen > .panel`
  rule goes. Slice 12 deletes whatever `.screen` / `.panel` CSS no element uses any more.
- **D14c Stacking**: `#m-root`, the splash and the rejoining cards use `z-index: 10` (as the old screens);
  `#gameover` and `#promotion` stay above them as today. The rejoining backdrop is `rgba(20, 19, 17, .72)`.
- **D15 `showing()`**: returns `this.last?.screen ?? null`; `render` sets `this.last` first, so everything
  it calls (Header, layout) sees the new screen. `null` before the first render.
- **D16 Name kept on Cancel**: `play` persists the valid name and the return to `menu` re-prefills it
  (`enterMenu(true)` → `prefill`); `openPage menu` from another page (`enterMenu(false)`) keeps the field
  as typed but re-fetches Home for an account. Unchanged flow behaviour, relied on by M2/M3.
- **D17 Pending Log in focus**: `main.ts` renders synchronously at the end of every `dispatch`, so the
  render right after Log in's `openPage` is the one that shows the page. The rule is a pure function in
  `hub.ts`, `loginFocus(pending: boolean, screen: Screen, account: AccountSummary | null): boolean` (focus
  now?): true only when `pending` and `screen === "menu"` and no account. `menu.ts` calls it in every
  render and then clears the flag whatever it returned, so an ignored dispatch never leaves it set. A
  guest already on the Play page focuses at once without dispatching.
- **D18 Header rating**: `view.account.rating` is the cached summary; it refreshes when Home's profile
  answers (flow `cacheProfile`), so right after a match it may lag until Home is fetched. Accepted.
- **D19 Settings ids**: the existing `set-sens`, `set-fov`, `set-invert`, `set-vol` (and `-val`) ids are
  kept. The design's "Done" notice and its restore values (50 / 70 / High) are not used; Restore uses
  `DEFAULT_SETTINGS`.
- **D20 Font link**: `https://fonts.googleapis.com/css2?family=Nunito+Sans:wght@400;500;600;700;800;900&display=swap`;
  `client/index.html` has no CSP (checked), so it loads.
- **D21 Why no `menuView()` model**: the DOM decisions beyond the Header (which Ready card state shows)
  are one-line conditions on `view.screen` / `view.account`, already covered by the flow's tests; a model
  for them would restate those conditions. They are checked by hand (M2, M3, M6).

## Expected behaviours (tests)

`client/src/ui/hub.ts` → the Header model:

- **H1** `header("menu", null)` → `{ visible: true, items: ["play", "howto", "settings"], current: "play",
  locked: false }`.
- **H2** `header("profile", account)` → items `["play", "profile", "history", "howto", "settings"]`,
  current `"profile"`, locked false.
- **H3** `header("matchmaking", null)` and with an account → visible, current `"play"`, locked true.
- **H4** `header("splash" | "rejoining" | null, account | null)` (both tested) → `{ visible: false,
  items: [], current: null, locked: false }`.
- **H5** `header("howto" | "settings" | "history", account)` → current is that page.
- **H8** `header("profile" | "history", null)` (a guest on an account page: only for an instant before the
  flow's own guard) → visible, the guest items, current `null`, locked false.
- Not visible always means `items: []` and `current: null`.
- **H6** `page(screen)`: `menu`, `matchmaking` → `"play"`; `profile`, `history`, `howto`, `settings` →
  themselves; `splash`, `rejoining`, `null` → `null`.
- **H7** `coversGame` behaviour unchanged (existing tests stay); its list becomes its own literal
  (`menu, profile, history, howto, settings, matchmaking, splash`) since `HUB_PAGES` goes.

`client/src/ui/boardPreview.ts`:

- **B1** 64 squares, 32 dark; squares `(c, r)` and `(c + 1, r)` differ in `dark`; 32 pieces, 16 white;
  each side has 8 pawns and the back row rook, knight, bishop, queen, king, bishop, knight, rook (by col).
- **B2** unflipped and flipped, the pieces' `y` never decreases (back to front).
- **B3** unflipped, the white pieces' mean `y` is greater than the black pieces' (white nearest); flipped
  it is smaller; counts unchanged.
- **B4** known points: unflipped, the white king (col 4, row 7) stands at `(259, 363)`, height 62;
  flipped at `(481, 211)`.
- **B5** flipped square `(c, r)` has the same points as unflipped square `(8 - c - 1, 8 - r - 1)` with its
  corners rotated by two (top ↔ bottom, right ↔ left), and the same `dark`.

`client/src/ui/text.ts`:

With the profile `{ rating 1234, matches_played 10, matches_won 6, matches_drawn 2 }` and the cached
summary `{ rating 1200, matches_played 9, matches_won 5 }`:

- **T1** ok → `{ rating: "1234", record: "6 W · 2 L · 2 D", winRate: "60%", played: "10", note: "" }`.
- **T2** loading → `{ rating: "1200", record: "—", winRate: "—", played: "9", note: "" }` (the summary has
  no draws, so no record).
- **T3** error `"Couldn't load"` → as T2 with `note: "Couldn't load"`.
- **T4** ok with no matches (`{ rating 1200, 0, 0, 0 }`) → `{ rating: "1200", record: "0 W · 0 L · 0 D",
  winRate: "—", played: "0", note: "" }`.

`client/src/ui/hub.ts` → the Log in focus rule:

- **L1** `loginFocus(true, "menu", null)` → true.
- **L2** `loginFocus(true, "howto", null)` → false; `loginFocus(true, "menu", account)` → false.
- **L3** `loginFocus(false, "menu", null)` → false.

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

Every slice ends with the client building, the tests green, and every menu page reachable and usable.
Old menu elements stay in place until the slice that replaces them, and each slice deletes what it
replaces (listed).

1. Pure: `header()`, `page()` (H1–H8), `loginFocus()` (L1–L3); `coversGame` gets its literal list (H7).
   Nothing uses them yet.
2. Pure: Board preview geometry (B1–B5); Home tiles (T1–T4).
3. **The shell** (one slice): tokens, font link, `#m-root` with the Header (unlocked) and footer; the five
   pages become sections inside it, content unchanged (old markup, restyled only enough to sit in the
   column: the old `.screen` centring and padding are not applied to sections). `showing()` from the view
   (D15). Deleted: `#hub-bar`, `#hub-play`, the guest How to play / Settings buttons, the bar CSS and JS
   (D14), with the `hubBar` tests and imports. **Interim** until slice 8: `#m-root` is hidden for `matchmaking`, `splash` and `rejoining`, and
   the old `#matchmaking`, `#splash`, `#rejoining` overlays work unchanged; the Header is never locked yet.
4. Ready card for guests and accounts (name field or read-only username, chips, Enter arena, note) and
   the title block; `layoutAccount` rewritten. Deleted: the old name field, picker and Play button (M2).
5. Board preview drawn and turnable (M1).
6. Guest cards below the columns: steps, Save your progress, Header Log in focus (M1, M2). Deleted: the
   old login form and nudge.
7. Home for accounts: tiles and last matches (M6 partial). Deleted: the old `#home-*` blocks.
8. Searching: `#m-root` now shows for `matchmaking` with the Ready card's searching state; Header and
   footer locked. Deleted: `#matchmaking` (M3).
9. Splash, rejoining and game-over styles (M4, M5, M8).
10. How to play and Settings pages with Restore defaults (M7).
11. Profile and History pages (M6).
12. Docs: `CLAUDE.md` and `AGENTS.md` (both, identical: check with `diff`).
