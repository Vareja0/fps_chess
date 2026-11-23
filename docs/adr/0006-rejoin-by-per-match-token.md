# ADR-0006: Rejoin by a per-match token

Status: accepted (2026-11-15, #7); amended (2026-11-23, #15): a rejoin is accepted in any phase for the
whole match, not only during a duel (plan `docs/plans/reconnect.md`).

A disconnected duelist gets a 15 s grace period (docs/game-design.md), so a new socket must be able to
take back a seat. We give each player a random `rejoin_token` in `MatchStarted` (sent only to them);
a fresh socket's first message `{"type":"rejoin","token"}` takes the seat back. The server maps
tokens to match handles; the match accepts a rejoin for a seat in any phase until the match ends (#15;
duel-only before), whether the seat is already marked away or not (a client often sees its socket die before the server does, so a still-"present"
seat is taken over from its old session).

## Considered options

- **Reuse `session_id`** from `Welcome`: no new field, but it names a socket, not a seat, and would
  have to stay valid after its socket died.
- **Account auth** (#13): the right long-term identity, but accounts do not exist yet.
- **Per-match token** (chosen): opaque, scoped to one match and seat, dies with the match.

## Consequences

- Clients store the token (`sessionStorage`, so a page reload in the same tab can rejoin).
- Since #15 a rejoin works for the whole match, bounded by the player's 60 s **Away budget**; the wire
  shape stayed as planned.
- The token is a bearer secret: anyone holding it can take the seat at any point of the match.
