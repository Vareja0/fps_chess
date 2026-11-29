# ADR-0014: The practice range runs on the server

Status: accepted (2026-11-28, plan [practice-range](../plans/practice-range.md), #73).

The **Practice range** lets a player try a piece's weapon and trait against a **Target dummy**. The issue proposed a
client-only mode. But the client cannot judge a hit. It has each weapon's timing and the shotgun pattern. It does not
have damage, falloff, the random spread (a seeded RNG on the server) or the shot-vs-hitbox test with the body pose.
The server decides every hit (ADR-0001).

## Considered options

- **Client-only**: works offline and costs the server nothing. It would need four new hand-mirrored pieces (damage
  and falloff, spread RNG, `hit_distance` with poses, the weapon table) to keep in step under ADR-0002. Even then it
  would feel different from a real duel wherever the RNG or lag compensation differ.
- **Server-side solo duel** (chosen): the server runs a real `Duel` in a practice mode, with the dummy's inputs made
  by the server, over the normal WebSocket. The client's whole first-person duel pipeline is reused (prediction,
  snapshots, HUD, tracers, sounds). Hits are exactly a duel's, and nothing new is mirrored.

## Consequences

- Practice needs a connection. Each session is one 60 Hz task like a duel's. There is no cap; revisit if sessions
  ever cost real load.
- `Duel` gains a practice mode: no countdown, no **Time limit**, and the dummy respawns instead of the duel ending.
- Practice sends no `match_started` or rejoin token, so a practice session cannot be rejoined. It is never rated or
  recorded.
