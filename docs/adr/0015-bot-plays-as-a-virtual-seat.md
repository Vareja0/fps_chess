# ADR-0015: The bot plays as a virtual seat

Status: accepted (2026-11-29, plan [bot](../plans/bot.md), #89).

A player alone needs an opponent for a whole match: chess with clocks and a duel at every capture. The bot must not
cheat: it moves and shoots by the same server rules as a player (ADR-0001), and it must not need special cases in
`Match` or `Duel`.

## Considered options

- **Built into `Match` / `Duel`** (as the **Target dummy** is built into a practice `Duel`, ADR-0014): the bot reads
  the true world state directly. Every match path (moves, clocks, duels, rematch, away budget) would need a "this seat
  is a bot" branch, and nothing stops the bot from reading state a player cannot see.
- **A virtual seat** (chosen): a bot task behind an ordinary `Seat`. Its `tx` receives the same `SessionEvent`s a
  player's session gets (`MatchStarted`, `MatchState`, snapshots, `DuelEnded`, rematch messages), and it answers with
  the same `MatchCommand`s (`ProposeMove`, `Input`, `AcceptRematch`, `DeclineDraw`). `Match` and `Duel` do not know it
  is a bot.
- **A client-side bot**: breaks the authoritative server rule.

## Consequences

- The bot sees exactly what a client sees (snapshots already hide the enemy's ammo, reload and trait state). Snapshots
  still carry the enemy's position, so the bot also limits itself to line of sight (plan D7). That rule is ours to keep,
  not enforced by the server.
- The chess search runs on a blocking thread (`spawn_blocking`). The bot's thinking time comes off its own clock like
  a player's, so a slow search can flag it.
- Duel inputs are made once per received snapshot. Snapshots are skipped when a queue is full; the bot then sends no
  input that tick, as a lagging player would.
- A bot match runs one more task per match and the chess search costs CPU on the server: no cap, revisit under real
  load.
- Bot matches are built with no storage (`recording_to(None)`), so they can never be rated or recorded.
