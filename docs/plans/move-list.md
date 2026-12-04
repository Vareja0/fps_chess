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

- Clicking a move to see that position, PGN export, the list on the History screen, anything in practice (Q6).
- Changing the History screen's `duelNotation` (still English letters, plan history-duels D2).
- Figurine notation, move times, annotations, the result's reason (the game-over screen says it).

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **The server keeps the list.** `ChessGame` (`server/src/rules/mod.rs`) appends one `ListedMove` per successful `play` (never on an error). Every `MatchState` carries the whole list in a new field `moves: Vec<ListedMove>` (serde `default`, so an old message without it parses as empty). Reload, rejoin and the post-duel state all carry it; a rematch is a new `ChessGame`, so it starts empty. Practice's `MatchState` sends `moves: []`. The bot ignores the field. |
| D2 (Q2) | **The server writes the notation** with English letters `K Q R B N` (pawn none). Standard SAN: piece letter; disambiguation for a non-pawn when another legal move of the same piece kind and side reaches the same square: the from-file if it tells them apart, else the from-rank, else both (`Nbd2`, `R1e2`, `Qh4e1`); a pawn capture starts with its from-file (`exd5`); `x` on a capture (en passant included: `exd6`); the target square; promotion `=` + letter (`e8=Q`, `exd8=Q`); castling `O-O` / `O-O-O` (also from the king's two-square move as the client sends it). |
| D3 (Q3) | **Check suffix from the position after the move**: a normal position whose side to move is in check → `+`, or `#` when that is checkmate (the `Checkmate` result); a failed capture that leaves an **Exposed king** → `+`; a failed capture whose removal of the attacker uncovers a check on the defender → `+` (the normal-position rule); a king capture → `#`; a king that lost its own duel (`KingLostDuel`) → no suffix. |
| D4 (Q3) | **Duel mark**: `ListedMove { san: String, duel: Option<DuelMark> }`, `DuelMark` = `won` / `lost` (snake_case JSON, from the attacker's side: `won` = `DuelWinner::Attacker`). `duel` is `null` for a quiet move and for a king capture (no duel). JSON: `{"san":"exd5","duel":"won"}`; `null` is always sent (as `last_move`). A lost capture keeps the notation of the attempted move (`exd8=Q` stays as written, struck through on the client). |
| D5 (Q4) | **Special moves**: a king capture of an **Exposed king** is written as a capture by the capturing piece (letter, or from-file for a pawn; disambiguated like D2 among the attackers of the same kind) + `x` + the king's square + `#` (`Qxe1#`, `dxe3#`). |
| D6 (Q4) | **Score line**: after `match_ended` the list ends with `1-0` (white won), `0-1` (black won) or `½-½` (draw), for every reason (checkmate, resign, timeout, abandon, agreement…). Written by the client from `match_ended.result.winner`; no server change for it. |
| D7 (Q2) | **Letters per language** on the client: the SAN's capitals `K Q R B N` are swapped with the catalogue's letters (en: unchanged; pt-BR: `K→R`, `Q→D`, `R→T`, `B→B`, `N→C`). Safe because SAN has no other capitals (`O-O` uses the letter O, kept). The swap is one pass over the characters (no chained replace: pt-BR maps `K→R` and `R→T`). |
| D8 (Q3) | **Look of a mark**: won → the move text plus ` ⚔` in a green span (`.won`), `title` "Duel won"; lost → the move text struck through (`<s>`) plus ` ✗` in red (`.lost`), `title` "Duel lost: the attacker was removed". Colours from the UI theme variables (`--good`/`--bad` style, whichever `index.html` already has for win/loss; else new ones in every board theme). |
| D9 (Q5) | **Panel**: `#moves`, fixed on the right edge under the player cards (`top` below the cards, `right: 10px`), 200 px wide, the list at most `40vh` high and scrolling. Header is a `<button id="moves-toggle" aria-expanded aria-controls="moves-list">` reading `Moves (n)` (n = moves played) that collapses/expands the list. Rows: an `<ol id="moves-list">` with one `<li>` per pair: number `1.`, white's move, black's move (empty until played); the score line is a last `<li class="score">`. |
| D10 (Q5) | **Scrolling**: after a change the list scrolls to the bottom, unless the player had scrolled up (before the update the bottom was more than 4 px out of view); a collapsed list does nothing. |
| D11 (Q5) | **Collapsed state** saved in localStorage key `fps-chess-moves-collapsed` (`"1"` / `"0"`), through `keyStorage`; with nothing stored, collapsed when the window is narrower than 800 px at the time the panel is first shown. Pure helper `startCollapsed(stored, width)`. |
| D12 (Q5) | **When shown**: in a match's chess phase, and after `match_ended` on the game-over screen (above its overlay: `z-index` 11) until Play again / Main menu / the rematch's `match_started` resets the match. Hidden in a duel (first person), while rejoining, in practice and outside a match. The panel takes pointer events (scroll, toggle); the cards stay `pointer-events: none`. |
| D13 | **Client state**: `ClientMatch` keeps `moves: ListedMove[]` (from each `match_state`) and `score: string \| null` (from `match_ended`), cleared by `reset()`. `MatchView.moveList: MoveListView \| null` with `MoveListView { rows: MoveRow[]; count: number; score: string \| null }`, `MoveRow { number: number; white: MoveCell \| null; black: MoveCell \| null }`, `MoveCell { text: string; mark: DuelMark \| null }` (text already with the language's letters). Pure builder `moveListView(moves, score)` in `client/src/game/moveList.ts`, with `localizeSan(san, letters)` and `scoreText(result)`. `Hud.setMoveList(view)` builds DOM (textContent only) and rebuilds only when the view's key changes. |
| D14 (Q7) | **Glossary**: **Move list**, **Duel mark** (added). |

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
- R5: castling king side and queen side → `O-O`, `O-O-O`.
- R6: disambiguation from FENs: two knights on b1/f1 to d2 → `Nbd2`; two rooks on e1/e3 to e2 → `R1e2`; queens on a1, a3 and c1 (`4k3/8/8/8/8/Q7/8/Q1Q1K3 w - - 0 1`), `a1b2` → `Qa1b2` (file and rank both shared); a second knight that is pinned (its move illegal) gives no disambiguation (`Nd2`).
- R7: check → `+` (`Bb5+`); checkmate (fool's mate `Qh4#`).
- R8: failed capture leaving an exposed king → that move ends `+` and `Lost`; the next move, the king capture, → `Qxe1#`-style with `duel: None`.
- R9: a king that loses its own capture duel → `Kxd2`, `Lost`, no suffix.
- R10: a failed capture uncovering check on the defender → `+`, `Lost`.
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

- A long game (200+ moves): the whole list is resent each state; ~4 KB, fine (Q1).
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

1. Shared types + protocol field (`ListedMove`, `DuelMark`, `moves`), server fills it empty; client protocol type. (P1)
2. Rules: SAN for quiet moves, captures, en passant, promotion, castling, duel marks. (R1–R5, R11)
3. Rules: disambiguation. (R6)
4. Rules: check / mate suffixes and the variant cases. (R7–R10)
5. Match: `state_for` sends `game.moves()`. (M1–M3)
6. Client pure module `moveList.ts`. (L1–L4)
7. Client match view. (C1–C5)
8. HUD panel, CSS, i18n, main wiring; docs.
