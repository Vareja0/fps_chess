# Plan: move list in the board view

Issue: #74. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Move list**, **Duel mark**, **Failed capture**, **Exposed
king**, **Result**, **Capture**, **Duel**, **Attacker**, **Player card**), [ADR-0002](../adr/) (protocol mirrored by hand),
[ADR-0005](../adr/0005-cozy-chess-rules-engine.md) (cozy-chess, no notation in it), [plan chess-rules](chess-rules.md)
(failed captures, exposed king, D10 kept move history out, now added), [plan history-duels](history-duels.md) (D2: the
History screen's short capture notation, unchanged here), [plan hud](hud.md) (player cards), [plan
translations](translations.md). No new ADR: every choice here is cheap to reverse.

## Goal

The board view shows the **Move list**: every move of the match so far in short algebraic notation (SAN), numbered in
pairs (`1. e4 e5`), each capture with its **Duel mark**, and the score once the match is over. It survives a reload or
rejoin, scrolls to the newest move, and can be collapsed.

## Out of scope

- Clicking a move to see that position, PGN export, the list on the History screen, anything in practice.
- Changing the History screen's `duelNotation` (still English letters, plan history-duels D2).
- Figurine notation, move times, annotations, the result's reason (the game-over screen says it).

## Decisions

| # | Decision |
|---|---|
| D1 | **The server keeps the list.** `ChessGame` (`server/src/rules/mod.rs`) appends one `ListedMove` per successful `play` (never on an error). Every `MatchState` carries the whole list in a new field `moves: Vec<ListedMove>` (serde `default`, so an old message without it parses as empty). Reload, rejoin and the post-duel state all carry it; a rematch is a new `ChessGame`, so it starts empty. Practice's `MatchState` sends `moves: []`. The bot ignores the field. |
| D2 | **The server writes the notation** with English letters `K Q R B N` (pawn none). Standard SAN: piece letter; disambiguation for a non-pawn when another legal move of the same piece kind and side reaches the same square: the from-file if it tells them apart, else the from-rank, else both (`Nbd2`, `R1e2`, `Qh4e1`); a pawn capture starts with its from-file (`exd5`); `x` on a capture (en passant included: `exd6`); the target square; promotion `=` + letter (`e8=Q`, `exd8=Q`); castling `O-O` / `O-O-O` (also from the king's two-square move as the client sends it). |
| D2a | **Where it is computed**: in `ChessGame::play`, after `resolve` succeeds and before the position changes, the base SAN (D2, D5) is taken from the pre-move position (`Position::Normal` board and its legal moves, or the exposed state's attackers). After the branch has run (`record()`/`evaluate()` included, so `result` is set) the suffix (D3) is added and the entry pushed, on the shared success path next to `self.last_move = Some(*mv)`; an error returns before anything is pushed. Castling: the client sends the king's two-square move (`e1g1`), which `find` matches through `external` (engine form king-takes-rook); the SAN is `O-O` when the move is a castle by that test (king moving onto its own rook in engine form). |
| D3 | **Check suffix from the position after the move**: a normal position whose side to move is in check → `+`, or `#` when that is checkmate (the `Checkmate` result); a failed capture that leaves an **Exposed king** → `+`; a failed capture whose removal of the attacker uncovers a check on the defender → `+` (the normal-position rule); a king capture → `#`; a king that lost its own duel (`KingLostDuel`) → no suffix; stalemate and other draws → no suffix. A failed capture can produce `#` only through the normal-position rule (an uncovered checkmate); not tested specially. |
| D4 | **Duel mark**: `ListedMove { san: String, duel: Option<DuelMark> }`, `DuelMark` = `won` / `lost` (snake_case JSON, from the attacker's side: `won` = `DuelWinner::Attacker`). `duel` is `null` for a quiet move and for a king capture (no duel). JSON: `{"san":"exd5","duel":"won"}`; `null` is always sent (as `last_move`). A lost capture keeps the notation of the attempted move (`exd8=Q` stays as written, struck through on the client). |
| D5 | **Special moves**: a king capture of an **Exposed king** is written as a capture by the capturing piece (letter, or from-file for a pawn; disambiguated like D2 among the attackers of the same kind) + `x` + the king's square + `#` (`Qxe1#`, `dxe3#`). |
| D6 | **Score line**: after `match_ended` the list ends with `1-0` (white won), `0-1` (black won) or `½-½` (draw), for every reason (checkmate, resign, timeout, abandon, agreement…). Written by the client from `match_ended.result.winner`; no server change for it. |
| D7 | **Letters per language** on the client: the SAN's capitals `K Q R B N` are swapped with the catalogue's letters (en: unchanged; pt-BR: `K→R`, `Q→D`, `R→T`, `B→B`, `N→C`). Safe because SAN has no other capitals (`O-O` uses the letter O, kept). The swap is one pass over the characters (no chained replace: pt-BR maps `K→R` and `R→T`). |
| D8 | **Look of a mark**: won → the move text plus ` ⚔` in a green span (`.won`), `title` "Duel won"; lost → the move text struck through (`<s>`) plus ` ✗` in red (`.lost`), `title` "Duel lost: the attacker was removed". Colours: lost uses the existing `--danger` (fixed in every theme); won uses a new fixed `--good: #3ddc84` declared next to `--danger` (not per theme). |
| D9 | **Panel**: `#moves`, fixed on the right edge under the player cards (`top: 112px; right: 10px`, under the right card, which ends near 104 px; practice never shows it, so it never meets `#practice-hud`; `#toast` is centred, no overlap), 200 px wide, the list at most `40vh` high and scrolling. Header is a `<button id="moves-toggle" aria-expanded aria-controls="moves-list">` reading `Moves (n)` (n = moves played) that collapses/expands the list. Rows: an `<ol id="moves-list">` with one `<li>` per pair: number `1.`, white's move, black's move (empty until played); the score line is a last `<li class="score">`. |
| D10 | **Scrolling**: after a change the list scrolls to the bottom, unless the player had scrolled up (before the update the bottom was more than 4 px out of view); a collapsed list does nothing; expanding it scrolls to the bottom. |
| D11 | **Collapsed state** saved in localStorage key `fps-chess-moves-collapsed` (`"1"` / `"0"`), through `keyStorage`; a stored value always wins; with nothing stored, collapsed when the window is narrower than 800 px, decided once per page load (when `Hud` is built). Toggling stores the new value. Pure helper `startCollapsed(stored, width)`. |
| D12 | **When shown**: in a match's chess phase, and after `match_ended` on the game-over screen (`#gameover` is a `.modal` with no z-index; `#moves` gets `z-index: 8`, above it and `#practice-hud` (7), below the menu's `#m-root` / `.m-overlay` (10), so a menu page covers it) until Play again / Main menu / the rematch's `match_started` resets the match. Hidden in a duel (first person), while rejoining, in practice and outside a match. The panel takes pointer events (scroll, toggle); the cards stay `pointer-events: none`. |
| D13 | **Client state**: `ClientMatch` keeps `moves: ListedMove[]` (from each `match_state`) and `score: string \| null` (from `match_ended`), cleared by `reset()`. `MatchView.moveList: MoveListView \| null` with `MoveListView { rows: MoveRow[]; count: number; score: string \| null }`, `MoveRow { number: number; white: MoveCell \| null; black: MoveCell \| null }`, `MoveCell { text: string; mark: DuelMark \| null }` (text already with the language's letters). Pure builder `moveListView(moves, score)` in `client/src/game/moveList.ts`, with `localizeSan(san, letters)` and `scoreText(result)`. `Hud.setMoveList(view)` builds DOM (textContent only) and rebuilds only when the view's key changes: key = `count|score|language` plus the rows' text and marks joined (structural, so a rematch's reset to 0 or any change rebuilds); a `null` view hides the panel. |
| D14 | **Glossary**: **Move list**, **Duel mark** (added). |

## Interfaces

- `shared/src/chess.rs`: `pub struct ListedMove { pub san: String, pub duel: Option<DuelMark> }`, `pub enum DuelMark { Won, Lost }` (`#[serde(rename_all = "snake_case")]`, `Debug, Clone, PartialEq, Eq, Serialize, Deserialize`).
- `shared/src/protocol.rs`: `ServerMessage::MatchState { …, #[serde(default)] moves: Vec<ListedMove> }`.
- `client/src/net/protocol.ts`: `DuelMark = "won" | "lost"`, `ListedMove { san: string; duel: DuelMark | null }`, `match_state` gains `moves: ListedMove[]`. CLAUDE.md/AGENTS.md: the protocol pair already covers it.
- `server/src/rules/mod.rs`: `ChessGame::moves(&self) -> &[ListedMove]`; private `san(board, m) -> String` (D2), `king_capture_san(…)` (D5), the suffix (D3).
- `server/src/game/mod.rs` `state_for`: `moves: self.game.moves().to_vec()`; `server/src/game/practice.rs`: `moves: Vec::new()`.
- `client/src/game/moveList.ts` (new): `localizeSan`, `scoreText`, `moveListView`, `startCollapsed`.
- `client/src/game/clientMatch.ts`: `MatchView.moveList` (D13).
- `client/src/ui/hud.ts`: `setMoveList(view: MoveListView | null)`; `client/src/main.ts` calls it each frame.
- `client/index.html`: `#moves` markup and CSS (with `data-i18n` on static text).
- i18n `en.ts` / `ptBR.ts`: `moves: { title: (n) => …, won, lost, letters }`: en `Moves (n)`, "Duel won", "Duel lost: the attacker was removed", `{K:"K",Q:"Q",R:"R",B:"B",N:"N"}`; pt-BR `Lances (n)`, "Duelo vencido", "Duelo perdido: o atacante foi removido", `{K:"R",Q:"D",R:"T",B:"B",N:"C"}`.

## Expected behaviours (tests)

Rules (`server/src/rules/tests.rs`), playing on `ChessGame` and reading `moves()`:

- R1: `e2e4`, `e7e5`, `g1f3` → `["e4","e5","Nf3"]`, all `duel: None`.
- R2: a capture won (`e4d5` with `Attacker` after `e4 d5`) → `exd5`, `Won`; a capture lost (`Defender`) → `exd5`, `Lost`.
- R3: en passant won → `exd6`, `Won`.
- R4: promotion quiet → `e8=Q`; promoting capture won → `exd8=Q` `Won`; lost → `exd8=Q` `Lost` (the attempt as written).
- R5: castling king side and queen side, sent as the king's two-square move (`e1g1`, `e8c8`) → `O-O`, `O-O-O`.
- R6: disambiguation from FENs: two knights on b1/f1 to d2 → `Nbd2`; two rooks on e1/e3 to e2 → `R1e2`; queens on a1, a3 and c1 (`4k3/8/8/8/8/Q7/8/Q1Q1K3 w - - 0 1`), `a1b2` → `Qa1b2` (file and rank both shared); a second knight that is pinned (its move illegal) gives no disambiguation (`Nd2`).
- R7: check → `+` (`Bb5+`); checkmate (fool's mate `Qh4#`).
- R8: failed capture leaving an exposed king → that move ends `+` and `Lost`; the next move, the king capture, → `Qxe1#`-style with `duel: None`; the king capture's disambiguation uses D2's rule among the exposed state's attackers of the same kind (tested if the test can build a position with two same-kind attackers of the exposed king; otherwise covered by the shared helper's R6 tests).
- R9: a king that loses its own capture duel → `Kxd2`, `Lost`, no suffix.
- R10: a failed capture uncovering check on the defender: `4k3/8/3p4/8/4N3/8/8/4R1K1 w - - 0 1`, `e4d6` lost (the knight is removed, the e1 rook now checks e8) → `Nxd6+`, `Lost`.
- R11: an illegal move or a capture without a duel result adds nothing.

Match (`server/src/game/tests.rs`):

- M1: after `e2e4` both seats' `MatchState.moves == [{san:"e4", duel:null}]`; after a capture's duel the post-duel state carries the capture with its mark; during the duel the list does not yet include the capture.
- M2: a rejoined seat's first `MatchState` carries the whole list.
- M3: a rematch's first `MatchState` has `moves: []`.

Protocol (`shared/src/protocol.rs` tests): P1 `MatchState` with `moves` round-trips; JSON of a listed move is `{"san":"exd5","duel":"won"}` / `{"san":"e4","duel":null}`; a `match_state` without `moves` parses as empty.

Client (`client/src/game/moveList.test.ts`):

- L1: `localizeSan` pt-BR: `Nf3→Cf3`, `Kxe2→Rxe2`, `Rxe8→Txe8` (not `R` again), `Qh4#→Dh4#`, `exd8=Q→exd8=D`, `O-O` unchanged; en unchanged.
- L2: `scoreText`: white wins `1-0`, black `0-1`, draw `½-½`.
- L3: `moveListView` pairs: 3 moves → rows `1. e4 e5`, `2. Nf3 —` (black null); count 3; marks carried; an empty list → no rows, count 0; score passed through.
- L4: `startCollapsed`: stored `"1"` → true, `"0"` → false at any width; nothing stored: width 799 → true, 800 → false.

Client match (`client/src/game/clientMatch.test.ts`):

- C1: a chess `match_state` with moves → `view().moveList` rows from them, `score` null.
- C2: a duel-phase state → `moveList` null; back in chess → shown again.
- C3: `match_ended` → `moveList` still shown with the score (`1-0` etc.); `reset()` → null.
- C4: rejoining → null; practice → null.
- C5: a rematch's `match_started` (new id) clears the list and score.

i18n: catalogue parity tests cover the new keys; `index.html` keys test covers any `data-i18n`.

## Edge cases

- A long game (200+ moves): the whole list is resent each state; ~4 KB, fine.
- Draw offers, resign, timeout add no move; the score still appears at the end.
- A failed capture's struck-through move still takes its place in the pairing (the turn passed).
- Mid-duel reload: the list from the duel-phase state excludes the pending capture; it appears with its mark after the duel.
- Narrow screens: collapsed by default; the toggle stays reachable.
- The History screen keeps English letters in pt-BR (known inconsistency, out of scope).

## Files

Server/shared: `shared/src/chess.rs`, `shared/src/protocol.rs`, `server/src/rules/mod.rs` (+ `tests.rs`), `server/src/game/mod.rs`, `server/src/game/practice.rs`, `server/src/game/tests.rs`, any test helper constructing `MatchState`.
Client: `client/src/net/protocol.ts`, `client/src/game/moveList.ts` (+ test), `client/src/game/clientMatch.ts` (+ test), `client/src/ui/hud.ts`, `client/src/main.ts`, `client/index.html`, `client/src/i18n/en.ts`, `ptBR.ts`.
Docs: GLOSSARY (done), `docs/game-design.md` (a line on the move list), CLAUDE.md = AGENTS.md (one sentence).

## Slices

1. Shared types + protocol field (`ListedMove`, `DuelMark`, `moves`), server fills it empty in `state_for` (`server/src/game/mod.rs`) and practice (`server/src/game/practice.rs`); test helpers that build `MatchState`; client protocol type. (P1)
2. Rules: SAN for quiet moves, captures, en passant, promotion, castling, duel marks. (R1–R5, R11)
3. Rules: disambiguation. (R6)
4. Rules: check / mate suffixes and the variant cases. (R7–R10)
5. Match: `state_for` sends `game.moves()`. (M1–M3)
6. Client pure module `moveList.ts`. (L1–L4)
7. Client match view. (C1–C5)
8a. i18n keys (en, pt-BR) and `index.html` markup/CSS for `#moves` (catalogue parity and `index.html` keys tests).
8b. `Hud.setMoveList` and the `main.ts` wiring; `startCollapsed` storage.
8c. Docs: `docs/game-design.md` line, CLAUDE.md = AGENTS.md sentence.

## As built

- D8: `--good` is `#3dffa0`, the page's existing fixed green (health bars, online dot), declared in `:root` next to
  `--danger`.
- The i18n keys (`moves.title`, `won`, `lost`, `letters`) came with slice 7, since the view needs the letters; the
  title is set by `Hud` (it carries the count), so it has no `data-i18n`.
- R8's two same-kind attackers of an exposed king: no position was built; the king capture uses the same
  `disambiguation` helper as R6.
- The panel itself (`Hud.setMoveList`, DOM) has no unit test, like the rest of `hud.ts`; the view it draws is tested
  through `ClientMatch` (C1–C5) and `moveList.ts` (L1–L4).
