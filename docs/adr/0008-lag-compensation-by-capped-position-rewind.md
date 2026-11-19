# ADR-0008: Lag compensation by capped position rewind

Status: accepted (2026-11-15, #11)

Shooters with latency aim at an interpolated view of the opponent, but the server decided hits against the present
position, so a lagging player had to lead targets by their ping. The server now keeps a short per-duelist position
history (1 s of ticks) and checks each shot against the target rewound to the shooter's reported view tick.
Rewind is capped at 300 ms (9 ticks at 30 Hz; 200 ms / 6 ticks until plan
[adaptive-interpolation](../plans/adaptive-interpolation.md)): a request older than that clamps to the cap; the shot is never
rejected, just rewound less. Garbage (a zero, missing or future `view_tick`, e.g. from an old client) clamps into
`[present, 9 ticks back]` the same way.

## Considered options

- **No compensation** (status quo): no protocol or server change, but every player with non-trivial ping must lead
  targets by eye; what you see is not what the server checks. Unfair in a game whose duels are decided in seconds.
- **Uncapped rewind**: fully trusts the client's claim of what it saw. A modified client could rewind arbitrarily
  far, registering hits on positions long gone — unlimited aim assist after the fact.
- **Capped rewind** (chosen): what the shooter saw counts, but only up to 200 ms back. The cap bounds how wrong a
  lying or lagging client can be; inside it, hits match the shooter's screen.

## Consequences

- `InputFrame` gains `view_tick` (the `Snapshot.tick` the client's interpolated view showed when the frame was
  sampled). It is client-supplied and untrusted: every value is clamped, never validated by rejection.
- Only the target rewinds; the shot starts at the shooter's present eye (since plan
  [per-frame-fire](../plans/per-frame-fire.md): its eye after the firing frame's movement step), because the client predicts its own
  position (it never sees itself in the past). Rewinding the shooter too (the first version) shifted every shot
  fired while moving by speed × rewind, up to 1.6 m, so moving shots missed. The checked geometry is what the
  shooter saw; cover and the floor are static and need no rewind.
- The cap is a tuning value. It was 200 ms (~2× the fixed 100 ms interpolation delay). Since plan
  [adaptive-interpolation](../plans/adaptive-interpolation.md) the interpolation delay adapts to the connection
  (50–150 ms) and the cap is 300 ms: a rewind is about one-way input latency + the delay + up to a tick, so 300 ms
  covers ≈ 150 ms one-way at the largest delay and more at the usual ≈ 50 ms. The cost: a 50 % wider window in which
  a hit can land on a target that has since moved behind cover, and in which a lying client can claim an older
  view. Changing the cap needs no protocol change, only the constant — the 1 s history has headroom.
- Damage still applies at processing time; health, magazines and duel end are unchanged. Only hit *detection* moves
  into the past.
- Client-side hit prediction (drawing a hit before the server confirms) stays out of scope: the client still only
  learns outcomes from snapshots.
- Since plan [per-frame-fire](../plans/per-frame-fire.md) every applied input frame steps the shooter's weapon, and
  each pull rewinds the target to its own frame's view tick, so a catch-up burst loses no shot and no aim.
