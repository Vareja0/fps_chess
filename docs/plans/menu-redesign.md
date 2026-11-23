# Menu redesign (#47)

Glossary: **Menu**, **Header** (was Hub bar), **Ready card**, **Board preview**, **Player hub**, **Home**,
**Profile page**, **History screen**, **Display name**, **Time control**, **Game over screen**, **Client stage**.
ADRs: none new; the menu keeps rendering `ClientFlow`'s view (plan client-flow D20).
Source design: Figma Make export "Chess.com-Inspired FPS Chess Interface" (React + Tailwind, one `App.tsx`),
ported by hand; not copied into the repo.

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

- **D1 Scope of the look**: menu pages (Play, How to play, Settings, Profile, History) and the overlays shown
  over them (searching, splash, rejoining, the game-over modal) use new menu tokens; the in-match UI keeps
  `--accent` etc. Menu tokens are prefixed `--m-` so they never change the HUD.
- **D2 Header** (glossary **Header**, replacing the **Hub bar**): on every menu page, for guests and
  accounts. Left: `♟ fps chess` wordmark with a `3D` tag, a button to Play. Nav: Play, How to play,
  Settings; an **Account** also gets Profile and History (order: Play, Profile, History, How to play,
  Settings). The current page's item is underlined green and `aria-current="page"`. Right: a guest sees a
  green dot, "Guest player" and a **Log in** button; an account sees its **Username**, `Rating N` and **Log
  out**. **Log in** opens the Play page (if elsewhere) and focuses the login username field. On narrow
  screens (< 800 px) the nav wraps under the wordmark. While searching (D6) the nav, wordmark and Log in /
  Log out are disabled.
- **D3 Play page**: page title block (eyebrow "A DIFFERENT KIND OF CHESS", headline, subline), then two
  columns (stacked < 1024 px): the **Board preview** (left) and the **Ready card** (right, 320 px).
  - **Ready card**: heading "Ready to play?" and "One game. All the action."; a guest's **Display name**
    field (label "Your name", today's validation and error text, Enter starts) or an account's username
    shown read-only; the time-control chips (D5); the **Enter arena** button (disabled while a guest's name
    is invalid; dispatches `play` as today); the guest/account note line (`view.note`).
  - Below the columns, **guests**: the three step cards (01 Plan your move / 02 Fight for the capture /
    03 Earn your checkmate, the design's texts) and a "Save your progress" card: "Log in to keep your
    rating and match history", username, password, Log in / Sign up, the login error (today's form and
    behaviour, `auth` events, busy disables both buttons).
  - Below the columns, **accounts** (**Home**): four stat tiles (Rating, Record, Win rate, Played) with
    today's loading / cached / error rules (player-hub D6, D10, D11), and "Last matches" (today's list,
    status lines and **See all** → History).
  - The flow's `menu` screen is this page for both; no new screen.
- **D4 No side choice, no mode tile.**
- **D5 Time control chips**: the seven presets in three labelled rows Bullet / Blitz / Rapid (today's
  picker, `category()`), the selected chip green with `aria-pressed="true"`; a click dispatches
  `timeControl` as today.
- **D6 Searching, splash, rejoining, game over**:
  - The flow's `matchmaking` screen renders as the Play page with the Ready card in its searching state:
    "Searching for an opponent…", the control (`view.searching`), the elapsed time (`m:ss`, from 0:00, as
    today's `tick`), and **Cancel** (`cancel`). Name, chips and Enter arena are hidden; Header locked (D2).
  - `splash` and `rejoining`: a centred card over a dimmed full-screen backdrop, the menu card style.
  - The game-over modal: the same content and buttons, the menu card style.
  - Which screens cover the game (the scene need not render) is unchanged (`coversGame`).
- **D7 Settings**: the game's four settings in the design's style: Mouse sensitivity (slider, value
  `1.00×`), Field of view (slider, `75°`), Invert Y (toggle), Master volume (slider, `80%`); **Restore
  defaults** sets `DEFAULT_SETTINGS` (applied and persisted like any change); **Done** → Play. No graphics
  quality.
- **D8 Board preview**: the design's isometric board, built by a pure function: 64 squares (light
  `#c5c9a7`, dark `#627a4c`), a base and shadow, 32 pieces (white rows nearest the viewer by default) drawn
  back to front; a turn button flips it 180° (local UI state, not in the flow). Captions: "The board" with
  "Plan here. Fight in first person." on top, nothing else. `role="img"`, `aria-label` "Chess board
  preview".
- **D9 Stack**: vanilla TS + plain CSS in `index.html`; tokens `--m-bg #302e2b`, `--m-header #292824`,
  `--m-card #282723`, `--m-card-2 #2b2a25`, `--m-field #35342e`, `--m-line #45423c`, `--m-text #f1f0e9`,
  `--m-muted #c5c0b6`, `--m-green #a3c96e`, `--m-green-hi #b5da83`, `--m-green-ink #233215`,
  `--m-green-edge #577934`, `--m-focus #abd177`, `--m-eyebrow #b5cc95`. Font: Nunito Sans (400–900) from
  Google Fonts via `<link>`, fallback `system-ui, sans-serif`. Touch targets ≥ 44 px; visible focus rings
  (2 px `--m-focus`).
- **D10 Text**: page headlines and sublines:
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
- **D12 Testing**: pure parts are unit-tested (Vitest): the Header model and the board geometry. DOM is
  checked by hand (M-list below), as for every menu change so far.

## Expected behaviours (tests)

`client/src/ui/hub.ts` → the Header model (`header(screen, account)` replaces `hubBar`):

- **H1** guest on `menu` → items `[play, howto, settings]`, current `play`, locked false, visible true.
- **H2** account on `profile` → items `[play, profile, history, howto, settings]`, current `profile`.
- **H3** `matchmaking` → page `play`, current `play`, locked true (guest and account).
- **H4** `splash`, `rejoining`, `null` (in game) → visible false.
- **H5** `howto`, `settings`, `history` → current is that page; `history` as a guest (cannot happen) still
  maps to `history` and is not in the items.
- **H6** `page(screen)`: `menu` and `matchmaking` → `play`; `profile`, `history`, `howto`, `settings` →
  themselves; `splash`, `rejoining`, `null` → `null`.

`client/src/ui/boardPreview.ts` (pure geometry):

- **B1** 64 squares; the colour alternates (a square and its right neighbour differ); 32 pieces: 16 white,
  16 black; 8 kings-and-queens row pieces per side in order rook, knight, bishop, queen, king, bishop,
  knight, rook; pawns on the second rows.
- **B2** pieces are ordered back to front: their screen `y` never decreases.
- **B3** flipped: the white pieces are drawn on the far side (their mean screen `y` is above the black
  pieces'; unflipped it is below); the square count and the piece count are unchanged.

Manual checks (M):

- **M1** Guest at 1280 px and 375 px: Header (wordmark, nav, Guest player, Log in), title block, Board
  preview + Ready card side by side then stacked, step cards, Save your progress card, footer; no
  horizontal scroll at 375 px.
- **M2** Guest: an invalid name disables Enter arena and shows the error; a valid name and Enter starts
  the search; the chips select and persist; Log in in the Header focuses the username field.
- **M3** Searching: Ready card shows the search with a running timer from 0:00 and Cancel; the Header is
  locked; Cancel returns to the Play page.
- **M4** Splash, then the match: the menu disappears and the in-match HUD looks as before.
- **M5** Game over: the modal in the new style; Play again and Main menu work.
- **M6** Account: Header shows Profile, History, the username, rating and Log out; Home tiles and last
  matches load; See all → History; Profile with the green graph; Log out returns to the guest layout and
  clears the password field.
- **M7** How to play and Settings pages: content per D7/D10; Settings changes apply at once, Restore
  defaults resets them, Done → Play.
- **M8** Keyboard: every control reachable by Tab with a visible focus ring.
- **M9** Rejoining after a dropped connection mid-match shows the new-style card.

## Edge cases

- Font fails to load (offline): `system-ui` fallback, layout intact.
- Header while splash / rejoining / in game: hidden (H4), as the hub bar was.
- Logging in from the guest Play page: the layout switches to the account one (Home under the columns),
  the password field is cleared (client-flow D9, kept).
- Long usernames: the Header's right side truncates with an ellipsis; history rows wrap.

## Affected files

- `client/index.html`: menu markup and CSS rewritten (Header, Play page, Ready card, Home, guest cards,
  How to play, Settings, Profile, History, overlays, footer); the font link. The in-match markup and its
  CSS are untouched.
- `client/src/ui/menu.ts`: renders the new markup from the same `FlowView`; Header from `header()`; Board
  preview from `boardPreview()`; Restore defaults; the Log in focus.
- `client/src/ui/hub.ts` (+ test): `header()` and `page()` replace `hubBar()`; `coversGame` unchanged.
- `client/src/ui/boardPreview.ts` (+ test): new.
- `client/src/main.ts`: only if a handler signature changes (Restore defaults goes through
  `onSettings`).
- Docs: `GLOSSARY.md` (done: Header, Ready card, Board preview, Menu, Player hub, Home), `CLAUDE.md` +
  `AGENTS.md` (the hub sentence: "a hub bar over Home" → the Header), `docs/plans/player-hub.md` is
  history and stays.

## Slices

1. Header model: `header()` / `page()` (H1–H6), `hubBar` callers switched; old markup still works.
2. Board preview geometry (B1–B3).
3. Tokens, font, Header and footer markup + CSS; menu.ts renders the Header (M1 partial).
4. Play page for guests: title block, Board preview, Ready card (name, chips, Enter arena), step cards,
   Save your progress card (M1, M2).
5. Play page for accounts: Home tiles and last matches (M6 partial).
6. Searching in the Ready card; splash, rejoining and game-over styles (M3, M4, M5, M9).
7. How to play, Settings (Restore defaults), Profile, History pages (M6, M7).
8. Docs and the keyboard pass (M8).
