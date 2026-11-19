# ADR-0010: Binary hot path for snapshots and inputs

Status: accepted (2026-11-18, plan [binary-wire](../plans/binary-wire.md))

Snapshots (server → client) and input frames (client → server) are sent every tick; as JSON a 2-player snapshot was
~650 bytes, and the tick rate is about to double. We send just these two messages as hand-written little-endian
binary WebSocket frames (`shared/src/wire.rs` ↔ `client/src/net/wire.ts`, version byte first); every other message
stays JSON. Numbers stay exact (f32, no quantization), so reconciliation is unchanged (ADR-0007).

## Considered options

- **MessagePack / CBOR via serde**: one derive, but field names still travel and both sides gain a dependency.
- **Hand-written codec for the hot path** (chosen): ~122 bytes per 2-player snapshot, 27 per input; guarded by golden
  byte fixtures (`shared/wire/fixtures.json`, generated from the layout independently of both codecs).
- **Delta snapshots**: would save ~60 more bytes but need the client to ack snapshot ticks; deferred until entity
  counts grow.

## Consequences

- The codec pair is hand-mirrored (ADR-0002) and test-guarded by the shared fixtures.
- A value that does not fit the layout (e.g. a NetId over u32) sends that snapshot as JSON instead; malformed binary
  frames are dropped and logged. The server still accepts JSON inputs.
- Supersedes ADR-0003's "switch to binary later" consequence for these two messages.
