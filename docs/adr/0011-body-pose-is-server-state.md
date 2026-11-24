# ADR-0011: The body pose is server state, sent in snapshots

Status: accepted (2026-11-24, plan [hitbox-pose](../plans/hitbox-pose.md), #56)

The opponent's **Body animation** (hop, lean, squash/stretch) was cosmetic and computed by the client from its drawn
motion (plan body-animation D2), so the hitbox stayed upright and the drawn piece drifted up to ≈ 0.3 m off it. To make
shots hit what the shooter sees, the hitbox must take the same **Body pose** as the drawing. We step the pose on the
server once per tick from the duelist's authoritative motion (`shared/src/pose.rs`), quantize it to 4 bytes, use the
quantized pose for hits and the rewind, and send it in every snapshot; the client only draws it, interpolated like
positions.

## Considered options

- **Cap the animation** until the drift is negligible: no server change, but ≈ 1.6° of lean loses the feel.
- **Shared pose step mirrored in TypeScript** (no wire change): the client recomputes the pose from snapshots. The hop
  phase accumulates and never re-converges, so a rejoin or any mirror drift desyncs drawing and hitbox for good; and it
  adds another hand mirror (ADR-0002).
- **Server pose in snapshots** (chosen): one implementation, authoritative, exact by construction; +4 bytes per
  entity per snapshot (≈ +6%, ≈ 480 B/s per client at 60 Hz).

## Consequences

- The pose is simulation state: it moves the hitbox (`server/src/game/duel/combat.rs`) and is kept in the rewind
  history (extends ADR-0008's rewind to the pose).
- The binary snapshot gains 4 quantized bytes per entity and its version byte goes to 2. This is the first quantized
  field on the hot path (ADR-0010 kept numbers exact): the server quantizes before using the pose, so hitbox and
  drawing still use the same numbers.
- Dequantizing (bytes → hop, lean, scale) is a small hand mirror: `shared/src/pose.rs` ↔ `client/src/game/pose.ts`.
- Supersedes body-animation D2 ("cosmetic only"). The client keeps `BodyFeel` only for dust events.
