# Glossary

Terms used in code, issues and docs. Use these words; avoid the listed synonyms.

## Game

- **Match**: one running game instance on the server, with its own world and tick loop. _Avoid:_ room, game (ambiguous).
- **Lobby**: the single default match everyone joins until real matchmaking exists.
- **Player**: an entity controlled by a connected client's inputs.
- **Piece**: a chess piece standing in the arena as an entity (`ChessPiece` component). Has a color and a kind.
- **Board**: the 8x8 chess position (`shared::chess::Board`), and the arena floor it maps to.
- **Square**: one board cell, `file` 0..8 (a..h) and `rank` 0..8 (1..8). `SQUARE_SIZE` world units wide.

## Networking

- **Session**: one WebSocket connection on the server, identified by a `session_id`. _Avoid:_ connection (client-side only).
- **Tick**: one fixed step of the server simulation (`TICK_RATE_HZ` per second).
- **Input frame**: a client's controls for one tick (`InputFrame`), numbered by `seq`.
- **Ack**: the last input `seq` the server applied for a given player (`ack_input_seq`).
- **Snapshot**: server state of every networked entity after a tick, sent to each client.
- **NetId**: stable network id of an entity within a match.
- **Prediction**: client applying its own inputs immediately, then **reconciling** against snapshots.
- **Interpolation**: client drawing remote entities slightly in the past, between two snapshots.

## Open questions

Game rules mixing chess and FPS are not yet defined (turns vs. real time, what shooting a piece does,
whether players *are* pieces). Add terms here as those get decided.
