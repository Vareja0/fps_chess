# ADR-0004: Turn-based chess; captures resolved by a real-time FPS duel

Status: accepted (2026-11-14)

## Context

The skeleton treated the game as free-roam FPS on a chessboard. The intended game is ordinary
chess between two players, where a capture triggers a 1v1 first-person gunfight and the piece's
value decides the gun. Full rules: [docs/game-design.md](../game-design.md).

## Decision

- A match is two players (white, black) and runs as a server-side state machine with phases:
  chess turn → duel (on capture) → chess turn … → game over.
- Chess phase is turn-based and validated by a chess rules engine on the server.
- Duel phase reuses the fixed-tick authoritative FPS loop from ADR-0001 (prediction, interpolation).
- Weapon is determined by the piece each player is playing in the duel, by tier of chess value.
- The duel winner decides the board result; the server applies it, then checks mate/draw.

## Consequences

- The free-roam lobby and "everyone joins one match" matchmaking were temporary; replaced by queue-paired two-player matches in #3.
- Protocol needs phase-aware messages; the client needs a board view and a first-person duel view.
- Weapons, hit detection (with lag compensation), and health become core server features.
- Chess clocks, disconnect rules and timeout rules interact with duels and must be specified (open questions in the design doc).
