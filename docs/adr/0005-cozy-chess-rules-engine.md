# ADR-0005: cozy-chess as the server's chess rules engine

Status: accepted (2026-11-14, #4)

## Context

The server must enforce standard chess (legal moves, check, mate, stalemate, castling, en passant,
promotion, draw rules) and our additions: every capture is a duel, failed captures remove the
attacker, and an exposed king can be captured (docs/game-design.md).

Candidates:

| Crate | Licence | Notes |
| --- | --- | --- |
| `shakmaty` 0.30 | GPL-3.0-or-later | Most complete and actively maintained (outcomes, insufficient material, notation). |
| `cozy-chess` 0.3 | MIT | Fast legal move generation, check/mate/stalemate, 50-move clock, FIDE position comparison, board builder, attack tables. |
| `chess` 3.2 | MIT | Older, less maintained. |
| Own move generator | ours | Full control; large effort and high risk of rule bugs. |

## Decision

Use `cozy-chess`, wrapped in a server-side rules module. `shared::chess` stays our wire/board
representation; the module converts at its boundary.

## Consequences

- MIT keeps licensing open: the server can be distributed or sold without GPL obligations.
  `shakmaty` would have required releasing the server under the GPL if it were ever distributed.
- We implement ourselves what `cozy-chess` lacks or what our rules change: threefold repetition
  tracking, "bare kings" draw, failed-capture board edits, and the exposed-king position (which no
  standard engine accepts), using `cozy-chess` attack tables.
- `cozy-chess` encodes castling as king-takes-own-rook; the module translates to/from the
  two-square king move used on the wire.
- Swapping engines later only touches the rules module.
