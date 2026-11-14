# Game design

Status: draft (2026-11-14). Rules marked **(proposed)** are defaults pending a decision; see [Open questions](#open-questions).

## Pitch

A normal 3D chess game between two players, except captures are not automatic:
when a piece tries to take another, both players drop into a first-person **duel** and fight it out with guns.
The more valuable the piece, the better its gun.

## Core loop

```
            ┌──────────────────────────────────────────┐
            ▼                                          │
   Chess phase (turn-based)                            │
   player to move picks a legal move                   │
            │                                          │
     ┌──────┴────────┐                                 │
  quiet move      capture move                         │
     │               │                                 │
     │               ▼                                 │
     │        Duel phase (real-time FPS, 1v1)          │
     │        attacker vs defender, guns by piece      │
     │               │                                 │
     │        winner decides the square                │
     │               │                                 │
     └───────┬───────┘                                 │
             ▼                                         │
   apply result, check mate / draw ──── game goes on ──┘
             │
          game over
```

## Chess phase

- Standard chess rules: legal moves, check, checkmate, stalemate, castling, en passant, promotion, draw rules.
- Server validates every move; clients only propose moves.
- Played on the 3D board (`chess-set.glb`). Camera is a free/orbit view over the board, not first person.
- Move clock per player **(proposed:** optional chess clock, paused during duels).

## Capture → duel

A move that would capture a piece does not resolve immediately. It starts a duel:

- **Attacker**: the player whose piece moved, playing as that piece.
- **Defender**: the owner of the piece being taken, playing as that piece.
- Both players are moved into a duel arena in first person. Same FPS controls for both.
- Each side gets the weapon of the piece they are playing (see [Weapon tiers](#weapon-tiers)).
- Both start with the same health **(proposed)**; the piece's power comes from the gun, not extra HP.

### Outcomes

| Result | Board effect |
| --- | --- |
| Attacker wins | Capture happens as in normal chess: defender's piece removed, attacker's piece takes the square. |
| Defender wins **(proposed)** | Capture fails: attacking piece is removed, defending piece stays on its square. Turn passes to the defender's side. |
| Time runs out **(proposed)** | Player with more health remaining wins; exact tie = defender wins. |

### King

- The king is never captured in chess (checkmate ends the game first), so a king is never a **defender**.
- A king can be an **attacker** when it captures an adjacent piece.
- If a duel result leaves a player in an illegal position (e.g. the attacking piece was pinned and is removed), standard legality still applies to the *proposed* move only; the post-duel board is accepted as-is. **(proposed)**

## Weapon tiers

Better piece = better gun, tied to standard chess value. Weapon categories are generic; exact stats are tuning, not design.

| Piece | Value | Tier | Weapon (proposed) |
| --- | --- | --- | --- |
| Pawn | 1 | 1 | Pistol |
| Knight | 3 | 2 | Shotgun (strong close range) |
| Bishop | 3 | 2 | SMG |
| Rook | 5 | 3 | Assault rifle |
| Queen | 9 | 4 | Heavy weapon (e.g. LMG or high-damage rifle) |
| King | ∞ | 3 **(proposed)** | Assault rifle; strong but not best, so the king does not dominate attacks |

Design intent: a pawn taking a queen should be possible but hard; a queen taking a pawn should be likely but not guaranteed.

## Duel arena

- Small enclosed map, short time limit **(proposed: 60 s)**, first to drop the other's health to 0 wins.
- **(proposed)** One arena to start; later, arena theme/layout may depend on the square or the pieces involved.
- No respawns inside a duel.

## Match structure

- A match is exactly two players: white and black.
- Matchmaking pairs two players and creates the match.
- Spectating and rematch are later features.

## Open questions

1. Defender wins: should the attacker lose its piece (proposed) or just bounce back to its origin square?
2. Duel time limit and timeout rule.
3. Does health carry over between duels for the same piece (wounded pieces)?
4. King's weapon tier.
5. One arena or arena-per-square/piece pairing?
6. Chess clock: on/off, paused during duels?
7. Disconnect during a duel: forfeit the duel, or the whole game?

## Implications for the code

The current skeleton is a free-roam lobby: everyone walks the board in first person. Target shape:

- **Server match = state machine**: `ChessTurn { side }` → `Duel { attacker, defender, move }` → back to `ChessTurn` or `GameOver`.
- **Chess rules engine** on the server (move generation, check/mate); a crate such as `shakmaty` is a candidate.
- **Duel** reuses the existing fixed-tick FPS loop, prediction and interpolation, with weapons, hits and health added.
- **Client modes**: board view (pick moves) and first-person duel view.
- **Protocol** grows chess messages (propose move, board state, turn) and duel messages (start, hit, health, end).

See [ADR-0004](adr/0004-captures-resolved-by-fps-duel.md).
