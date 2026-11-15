# Plan: server-side chess rules

Issue: #4. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Move**, **Capture**, **Duel**, **Attacker**, **Defender**,
**Failed capture**, **Exposed king**, **King capture**, **Side**), [docs/game-design.md](../game-design.md)
(Capture → duel, Outcomes, King capture), [ADR-0005](../adr/0005-cozy-chess-rules-engine.md) (cozy-chess),
[ADR-0004](../adr/0004-captures-resolved-by-fps-duel.md) (captures resolved by duels).

## Goal

A server-side rules module that knows whose turn it is, lists legal moves, tells whether a move is a
quiet move, a capture (needs a duel) or a king capture, applies quiet moves and resolved captures
(either duel outcome), and reports the game result, including our additions to chess.

## Out of scope

- Protocol / wire messages for moves and board state (#5). `ChessMove` is added to `shared::chess`
  so #5 can send it, but nothing sends it yet.
- Wiring into `Match` / phases / clocks (#5); duels (#7).
- Resignation, flag fall, disconnect forfeits (#5).
- Move history, notation (SAN), undo, loading arbitrary positions in the real game (tests may load FEN).
- TypeScript mirrors of `ChessMove`, `GameResult`, `ResultReason` (ADR-0002): added with the protocol in #5.

## Decisions (from the planning interview)

| # | Decision |
| --- | --- |
| D1 | Engine: `cozy-chess` 0.3 (MIT), wrapped in a server module. ADR-0005. |
| D2 | Exposed king: when the side to move attacks the enemy king (only possible after the enemy's failed capture), its **only** legal moves are the captures of that king. A king capture is applied without a duel and wins. |
| D3 | Draws are automatic, no claims: stalemate; threefold repetition (same position by FIDE rules: pieces, side to move, castling rights, en passant availability, i.e. `cozy_chess::Board::same_position`); 50-move rule (halfmove clock reaches 100); insufficient material **only** when just the two kings remain ("bare kings"). |
| D4 | Every duel, either outcome, counts as a capture: resets the 50-move clock and clears repetition history. |
| D5 | Scope: server rules module only, no protocol change; `shared::chess::Board` unchanged. |
| D6 | Promotion: player chooses queen, rook, bishop or knight; a promotion move without a choice is illegal; no auto-queen. A non-promotion move with a promotion piece is illegal. |
| D7 | King attacks and loses its duel → game over, king's side loses (`king_lost_duel`). Reported by this module. |
| D8 | `ChessMove { from: Square, to: Square, promotion: Option<PieceKind> }` in `shared::chess` (serde). Castling is the king moving two squares (e1g1, e1c1, e8g8, e8c8). cozy-chess's internal king-takes-rook form is translated and never accepted from outside. Castling is never a capture. |
| D9 | `GameResult { winner: Option<Color>, reason: ResultReason }`; reasons: `checkmate`, `king_capture`, `king_lost_duel` (win); `stalemate`, `threefold_repetition`, `fifty_move_rule`, `bare_kings` (draw). |
| D10 | Out: move history, SAN, arbitrary start positions (standard start only; `#[cfg(test)]` FEN loader), undo. |
| D11 | A capture is **not** applied when proposed: the caller first learns it is a capture, runs the duel, then applies it with the duel winner. |
| D12 | When several results apply at once, priority: king capture / king lost duel / checkmate first, then stalemate, then bare kings, then threefold repetition, then 50-move rule (a mate on the 100th half-move is a mate). |

## Public interface (`server/src/rules/mod.rs`)

```rust
pub struct ChessGame { /* engine board or exposed-king board, repetition history, result */ }

pub enum MoveKind {
    Quiet,                                  // includes castling and non-capturing promotion
    Capture { attacker: Piece, defender: Piece }, // includes en passant; needs a duel
    KingCapture,                            // exposed king taken; no duel; wins
}

pub enum DuelWinner { Attacker, Defender }

pub enum MoveError {
    GameOver,          // result already decided
    Illegal,           // not in legal_moves()
    DuelResultMissing, // capture played without a DuelWinner
    UnexpectedDuelResult, // quiet move or king capture played with a DuelWinner
}

impl ChessGame {
    pub fn new() -> Self;                                  // standard start, white to move
    #[cfg(test)] pub fn from_fen(fen: &str) -> Self;
    pub fn side_to_move(&self) -> Color;
    pub fn board(&self) -> shared::chess::Board;           // current pieces
    pub fn legal_moves(&self) -> Vec<ChessMove>;           // empty once the game is over
    pub fn check_move(&self, mv: &ChessMove) -> Result<MoveKind, MoveError>; // no mutation
    pub fn play(&mut self, mv: &ChessMove, duel: Option<DuelWinner>) -> Result<(), MoveError>;
    pub fn result(&self) -> Option<GameResult>;
}
```

`shared::chess` gains `ChessMove`, `GameResult`, `ResultReason` (serde, snake_case reasons).

`play` errors leave the game unchanged. Error precedence: `GameOver`, then `Illegal`, then
`DuelResultMissing` / `UnexpectedDuelResult`.

Result evaluation (Normal position, after every applied move and on load), in D12 order: no legal moves
and in check → `checkmate` (winner = side that just moved); no legal moves and not in check → `stalemate`;
only two kings → `bare_kings`; current position `same_position` with two earlier history entries →
`threefold_repetition`; halfmove clock ≥ 100 → `fifty_move_rule`. (cozy's `status()` is not used: it does
not distinguish stalemate from the 50-move rule.) `check_move` and `play` validate a move by exact membership in
`legal_moves()` (from, to and promotion all equal).

## Internal state

```rust
enum Position {
    Normal(cozy_chess::Board),
    /// Only after a failed capture left the attacker's king attacked.
    Exposed { pieces: shared::chess::Board, side_to_move: Color },
    /// After `king_capture` or `king_lost_duel`: no king on one side, so no cozy board.
    Finished { pieces: shared::chess::Board, side_to_move: Color },
}
```

cozy types are imported under an alias (`use cozy_chess as cc;`) so `cc::Piece`, `cc::Color`, `cc::Square` never clash with `shared::chess` types.

After any result, `side_to_move()` returns the side that would have moved next, and `board()` the final placement.

- **Detecting "king attacked"** (step 5 below): on the post-duel piece placement, compute the attackers of
  the attacker's king square by the side to move with cozy's attack tables and the current occupancy:
  `get_pawn_attacks(king_sq, attacker_color)` ∩ side-to-move pawns, `get_knight_moves` ∩ knights,
  `get_bishop_moves(king_sq, occupied)` ∩ bishops/queens, `get_rook_moves(king_sq, occupied)` ∩ rooks/queens.
  (No king branch: the kings never stand adjacent, and a failed capture does not move either king.)
  Non-empty → `Exposed`; empty → rebuild `Normal` via `BoardBuilder`.
- **`Exposed` behaviour**: `side_to_move()` returns the stored side; `board()` returns `pieces`;
  `legal_moves()` returns one `ChessMove { from: attacker_square, to: king_square, promotion: None }` per
  attacking piece (a pawn attacker gets `promotion: None` even on the last rank). `check_move` of any of them
  = `KingCapture`; anything else = `Illegal`. No checkmate / stalemate / draw evaluation in this state.
- **After a king capture**: `board()` shows the capturing piece on the former king square (and nothing on its
  origin); result `king_capture`, winner = capturing side.
- **Repetition history** (D3/D4): a list of `cozy_chess::Board` positions since the last capture, pawn move or
  duel; the current position is its last entry; threefold = the current position is `same_position` with
  two earlier entries. After a duel it restarts with the post-duel position as its only entry.

## Failed capture (`play(mv, Some(DuelWinner::Defender))`)

1. Remove the attacking piece from `mv.from`. The defender stays (for en passant: the captured pawn stays).
2. If the removed piece is the **king** → result `king_lost_duel`, winner = the other side. Done.
3. Side to move passes to the defender's side; en passant square cleared; halfmove clock 0; fullmove
   number +1 if black was the attacker; if the removed piece is the **attacker's** rook on its original
   corner (a1/h1 for white, a8/h8 for black), remove the attacker's matching castling right **before**
   rebuilding (the builder rejects a right whose rook is missing). The defender's rights are untouched (its
   piece stays). On a won capture cozy already clears a captured rook's rights.
4. Repetition history cleared (D4).
5. If the attacker's king is now attacked by the side to move → **exposed** state (D2); else rebuild the
   engine board and evaluate results.

## Expected behaviours (test cases)

Unless stated, positions are FEN strings via `from_fen`; moves written `e2e4` mean `ChessMove` from/to (promotion suffix like `e7e8q`).

- R1. New game: white to move; 20 legal moves; `result()` is `None`.
- R2. `e2e5` from the start → `Err(Illegal)`; side to move still white; board unchanged.
- R3. `e2e4` from the start → `check_move` = `Quiet`; `play(None)` ok; black to move; pawn on e4.
- R4. Capture detection: `rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq d6 0 2`, `e4d5` → `Capture { attacker: white pawn, defender: black pawn }`; board unchanged after `check_move`.
- R5. Same, `play(e4d5, Some(Attacker))` → white pawn on d5, no piece on e4, black to move.
- R6. Same, `play(e4d5, Some(Defender))` → e4 empty, black pawn still on d5, black to move.
- R7. En passant: `rnbqkbnr/ppp1p1pp/8/3pPp2/8/8/PPPP1PPP/RNBQKBNR w KQkq f6 0 3`, `e5f6` → `Capture { attacker: white pawn, defender: black pawn }`. Attacker wins → white pawn on f6, f5 empty. Defender wins → e5 empty, black pawn still on f5.
- R8. Castling: `r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1`: legal moves include `e1g1` and `e1c1` (both `Quiet`); `e1h1` is `Illegal`; `play(e1g1)` → king g1, rook f1.
- R9. Failed rook capture loses castling right: `r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1`, `h1h8` (rook takes rook) with `Defender` → h1 empty; black plays `e8d8`; white `e1g1` is not legal, `e1c1` still is.
- R8b. Castling notation: in R8's position `e1a1` is `Illegal`; `e1f1` is an ordinary king step (`Quiet`), the king lands on f1 and the h1 rook stays.
- R9b. Black attacker, a-side corner: `r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1`, `a8a1` (rook takes rook) with `Defender` → a8 empty, white rook still on a1, white to move; white plays `h1h2`; black `e8c8` is not legal, `e8g8` is.
- R10. Promotion: `8/4P3/8/8/8/8/k7/4K3 w - - 0 1`: `e7e8` → `Illegal`; `e7e8q` → `Quiet`, plays a queen on e8; `e7e8n` → knight. `e2e4` from start with promotion `q` → `Illegal`.
- R11. Promotion capture failure: `3r4/4P3/8/8/8/8/k7/4K3 w - - 0 1`, `e7d8q` → `Capture { attacker: white pawn, defender: black rook }`; `Defender` wins → e7 empty, rook still on d8, no queen.
- R12. Checkmate: from start play `f2f3 e7e5 g2g4 d8h4` (all quiet) → result `{ winner: black, reason: checkmate }`; `legal_moves()` empty; any `play` → `Err(GameOver)`.
- R13. Stalemate: `7k/8/6K1/5Q2/8/8/8/8 w - - 0 1`, `f5f7` → draw `stalemate`. (Results are also evaluated on load: `7k/5Q2/6K1/8/8/8/8/8 b - - 0 1` loads as stalemate.)
- R14. Threefold: from start `g1f3 g8f6 f3g1 f6g8 g1f3 g8f6 f3g1 f6g8` → draw `threefold_repetition` after the 8th move (start position occurred 3 times), not before.
- R15. 50-move: `7k/8/8/8/8/8/8/R6K w - - 98 80`, `a1a2` → no result; `h8g8` → draw `fifty_move_rule`.
- R16. Bare kings: `7k/8/8/8/8/8/6p1/7K w - - 0 1`, `h1g2` captures, `Attacker` wins → draw `bare_kings`.
- R17. Duel resets counters: `7k/8/8/8/8/R5p1/8/7K w - - 98 80`, `a3g3` (rook takes pawn) with `Defender` → rook removed, no result; then `h8g8`, `h1g1` → still no result (without the reset the clock would have reached 100).
- R18. King lost duel: `k7/8/8/8/8/8/6p1/7K w - - 0 1` (white king in check from the g2 pawn), `h1g2` with `Defender` → result `{ winner: black, reason: king_lost_duel }`.
- R19. Exposed king after failed capture by a pinned piece: `4r2k/8/8/8/8/8/4R3/4K3 w - - 0 1` (white rook e2 pinned by the e8 rook), `e2e8` captures along the pin. `Defender` wins → white rook removed, white king on e1 attacked by black rook e8, black to move → exposed: `legal_moves()` == exactly `[e8e1]`; `check_move(e8e1)` = `KingCapture`; `check_move(h8h7)` = `Illegal`; `play(e8e1, None)` → result `{ winner: black, reason: king_capture }`.
- R20. Failing to escape check by capture:
  - King captures: `4k3/8/8/8/8/8/3q4/4K3 w - - 0 1`, `e1d2` with `Defender` → `{ winner: black, reason: king_lost_duel }`.
  - Other piece captures: `4k3/8/8/8/8/8/3q4/2B1K3 w - - 0 1`, `c1d2` (bishop takes the checking queen) with `Defender` → bishop removed, black to move, exposed: `legal_moves()` == exactly `[d2e1]`; playing it → `{ winner: black, reason: king_capture }`.
- R20b. Exposed by a knight: `4k3/8/8/8/8/3n4/8/3RK3 w - - 0 1` (knight d3 checks e1), `d1d3` (rook takes knight) with `Defender` → `legal_moves()` == exactly `[d3e1]`.
- R20c. Exposed by a pawn: `4k3/8/8/8/8/8/3p4/3RK3 w - - 0 1` (pawn d2 checks e1), `d1d2` (rook takes pawn) with `Defender` → `legal_moves()` == exactly `[d2e1]` with `promotion: None`.
- R21. `play(capture, None)` → `Err(DuelResultMissing)`; `play(quiet, Some(..))` → `Err(UnexpectedDuelResult)`; each leaves the game unchanged.
- R21b. In R19's exposed position, `play(e8e1, Some(..))` → `Err(UnexpectedDuelResult)`, game unchanged.
- (No R24.) Clearing repetition history after a duel (D4) is not observable: every duel removes a piece, so no position from before it can recur. It is kept as a cheap memory bound, without a test.
- R25. cozy facts pinned by tests: `same_position` ignores an en passant square with no legal capture (two FENs differing only in such a square count as the same position); a FEN with halfmove clock 100 loads; a mate delivered with the clock reaching 100 is `checkmate`, not `fifty_move_rule` (`7k/8/6K1/8/8/8/8/R7 w - - 99 80`, `a1a8`).
- R22. `board()` after R5 returns a `shared::chess::Board` with the white pawn on d5 (file 3, rank 4) and 31 pieces.
- R23. `ChessMove` JSON: `{"from":{"file":4,"rank":1},"to":{"file":4,"rank":3},"promotion":null}`; promotion serialises lowercase (`"queen"`). `GameResult` JSON: `{"winner":"black","reason":"king_lost_duel"}`, draw `{"winner":null,"reason":"stalemate"}`.


## Edge cases and errors

- `MoveKind::Capture { attacker, .. }` names the piece as it stands before moving: a pawn making a promoting
  capture is a pawn (the promotion is applied only if it wins). "A promoted pawn duels as the piece it
  promoted to" (design doc) refers to pawns promoted on an earlier move, which are already that piece.
- A king capture by a pawn landing on the last rank: listed and accepted with `promotion: None` only (game ends; no promotion happens).
- A failed capture by a piece whose removal discovers a check on the defender's side: the defender's side is in check on its turn, normal rules apply.
- In the exposed state, checkmate / stalemate / draws are not evaluated (the side to move always has a king capture).
- After any result, `legal_moves()` is empty and `play` / `check_move` return `GameOver`.
- `from_fen` panics on invalid FEN (test-only).

## Affected files

- `shared/src/chess.rs`: `ChessMove`, `GameResult`, `ResultReason` (+ JSON tests).
- `server/src/rules/mod.rs` (new): `ChessGame` and the types above; conversion to/from `cozy-chess`.
- `server/src/main.rs`: `mod rules;` (with `#[allow(dead_code)]` on the module until #5 uses it, noted in a comment).
- `server/Cargo.toml`: `cozy-chess = "0.3.4"` (already added).
- Docs: `docs/architecture/README.md` (server table: rules module row), ADR-0005 (done), glossary (done; **Result** added), `docs/game-design.md` "King capture" section: replace "may capture… If they don't (or can't), play continues" with D2 (king captures are the only legal moves).

## Implementation order (vertical slices)

Each slice: tests first, suite + clippy green, commit.

1. **Shared types**: `ChessMove`, `GameResult`, `ResultReason` + R23.
2. **Quiet play**: `ChessGame::new`, `#[cfg(test)] from_fen` (result evaluation on load arrives in slice 5), `side_to_move`, `board`, `legal_moves`, `check_move`, `play` for quiet moves; square/move conversion: R1–R3, R22 (partly).
3. **Castling and promotion translation**: R8, R8b, R10.
4. **Capture detection and resolution**: `MoveKind::Capture`, `DuelWinner`, attacker-wins path, failed-capture path (steps 1, 3, 4; step 5 rebuilds `Normal` only, no result evaluation yet; a failed capture by a king returns early to `Finished` without a result until slice 6, so no king-less board reaches the builder): R4–R7, R9, R9b, R11, R21, R22.
5. **Results**: checkmate, stalemate, threefold, 50-move, bare kings, priority, on-load evaluation: R12–R17, R25.
6. **King rules**: king lost duel, `Exposed` and `Finished` states, king capture: R18–R20c, R21b.
7. **Docs**: architecture row; `docs/game-design.md`: King capture section per D2, a line that draws are automatic per D3 (bare kings only as insufficient material), and the clarification that "a promoted pawn duels as the piece it promoted to" means pawns promoted on an earlier move.
