# Plan: a binary hot path (snapshots and inputs)

Issue: none (latency review item 5). Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Snapshot**, **Input frame**,
**Ack**, **View tick**, **NetId**), [ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md),
[ADR-0003](../adr/0003-websocket-json-first.md), [ADR-0007](../adr/0007-stateful-shared-movement-step.md); new ADR-0010.
Qn = the grilling questions of items 4+5 (all answered "yes" to the recommendation). Item 4 (60 Hz) follows in its
own plan.

## Goal

Snapshots (server → client, every tick) and input frames (client → server, every tick) travel as small binary
WebSocket frames instead of JSON text, so the tick rate can double (item 4) without doubling a ~650-byte JSON stream.

## Out of scope

Delta snapshots (Q4, recorded in ADR-0010 as a later option); WebTransport; quantization (Q3); any other message
(all stay JSON); the 60 Hz change.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Scope** (Q2): only `ServerMessage::Snapshot` and `ClientMessage::Input` get a binary form, sent as WebSocket binary frames. Every other message stays JSON text, unchanged. The server still accepts a JSON `input` (debugging, old clients) next to the binary one; the client sends binary. The in-memory types (`ServerMessage`, `InputFrame`, …) are unchanged; only the session's send/receive and the client's `Connection` encode/decode. |
| D2 | **Codec**: hand-written, little-endian, in `shared/src/wire.rs` (`encode_snapshot`, `decode_snapshot`, `encode_input`, `decode_input`) with a hand mirror in `client/src/net/wire.ts` (`decodeSnapshot`, `encodeInput`, plus `encodeSnapshot`/`decodeInput` for tests). The pair joins the CLAUDE.md mirror list. No new dependency. |
| D3 | **Layout** (every number exact, Q3; `f32` as IEEE-754 single): header `u8 version = 1`, `u8 kind` (1 snapshot, 2 input). **Snapshot**: `u32 tick`, `u32 ack_input_seq`, `u8 entity count`, entities, `u8 shot count`, shots. **Entity**: `u32 id`, `u8 kind` (0 player), `u8 name byte length` + UTF-8 bytes, `u16 health`, `u16 ammo`, `u8 flags` (bit 0 reloading, 1 on_ground, 2 air_jump_used, 3 ability held), `f32 ×3 pos`, `f32 ×3 vel`, `f32 yaw`, `u16 cooldown`, `u8 active`, `f32 ×2 ability dir`. **Shot**: `u32 shooter`, `u8 has hit`, `u32 hit` (0 when none), `f32 ×3 origin`, `f32 ×3 dir`, `u16 damage`, `f32 length`. **Input**: `u32 seq`, `f32 move_x, move_z, yaw, pitch`, `u8 flags` (bit 0 fire, 1 reload, 2 jump, 3 ability), `u32 view_tick`. Decoders reject set flag bits beyond those listed and an entity kind other than 0. Sizes: input 27 bytes; a snapshot with 2 players (5-byte names) and no shots ≈ 125 bytes. |
| D4 | **Narrowing**: `tick`, `view_tick` and `NetId` are `u64` in Rust but encoded as `u32` (a match would need 2 years at 60 Hz to overflow; NetIds are small counters); health, ammo, damage as `u16`; counts as `u8`. The encoder returns an error (`WireError::TooLarge`) instead of truncating when a value does not fit (more than 255 entities or shots, a name over 255 bytes, a value over the width); the session then sends that snapshot as JSON text (D6), so nothing is ever silently wrong. |
| D5 | **Golden fixtures** (Q5): `shared/wire/fixtures.json`: cases `{ name, kind, message, hex }` where `message` is the JSON form of the snapshot (`ServerMessage::Snapshot`) or the input (`InputFrame`), with floats exactly representable in f32 (no −0, NaN or infinity: JSON cannot carry them); the TS decoder emits `kind: { type: "player", … }` and `hit: null`, so decoded objects `toEqual` the fixture messages. Rust tests: encode(message) == hex and decode(hex) == message. TS tests: the same file, the same checks (`toEqual`). |
| D6 | **Errors** (Q5): a binary frame with an unknown version or kind, or truncated/extra bytes, is dropped and logged (`tracing::debug!` on the server, `console.warn` on the client); no reply, no disconnect. An encode error falls back to the JSON text form of that message (logged at `warn`). |
| D7 | **Client**: `Connection` sets `binaryType = "arraybuffer"`; an `ArrayBuffer` message is decoded with `decodeSnapshot` into the same `ServerMessage` object the JSON path produced (`{ type: "snapshot", … }`, `hit: null` when none); `send` encodes `{ type: "input" }` messages with `encodeInput`, every other message as JSON. Floats decoded from f32 are the exact f32 values (`Float32Array`/`DataView.getFloat32`), not the shortest-decimal reparse JSON gave: reconciliation is at least as exact (ADR-0007). |
| D8 | **ADR-0010** (Q8): "Binary hot path": the two messages, hand-written codec, golden fixtures, JSON for the rest, no deltas yet (with the measured sizes and why deltas wait), superseding ADR-0003's "switch to binary later" consequence. ADR-0003 gains a line pointing at it. |

## Expected behaviours (tests)

`shared/src/wire.rs` (unit):
- W1: every fixture encodes to its hex and decodes back to its message (snapshot with 2 players and 2 shots, one hit
  and one miss; snapshot with no entities and no shots; input with all flags set; input with none).
- W2: decoding fails (`Err`) for: an empty buffer, version 2, kind 3, a snapshot cut one byte short, a snapshot with
  one extra byte, a name with invalid UTF-8, an entity kind 1, an unknown flag bit (bit 4).
- W3: encoding fails (`TooLarge`) for a NetId above `u32::MAX`, a tick above `u32::MAX`, 256 shots, a 256-byte name, health 70 000.
- W4: a 2-player, no-shot snapshot (names "alice", "bob") encodes to ≤ 130 bytes; an input to 27.

`client/src/net/wire.test.ts`:
- T1: every fixture decodes to its message and encodes back to its hex (snapshot via `decodeSnapshot`/
  `encodeSnapshot`, input via `encodeInput`/`decodeInput`).
- T2: `decodeSnapshot` returns `null` for an unknown version, an unknown kind, a short buffer, extra bytes, an entity
  kind 1 and an unknown flag bit.
- T3: `decodeFrame(data)` (pure, used by `Connection`): a JSON string → `JSON.parse`; an `ArrayBuffer` holding a
  snapshot → the decoded snapshot; garbage bytes → `null`. A text `snapshot` (the server's fallback) still decodes.

Server session (`server/src/gateway/mod.rs` tests, through a real socket):
- S1: in a duel, snapshots arrive as binary frames that `shared::wire::decode_snapshot` reads (tick > 0, 2 entities).
- S2: a binary input frame reaches the match: after sending one (seq 1, move_z 1), a later snapshot's
  `ack_input_seq` is 1.
- S0 (unit, `session.rs`): `server_frame(&msg)` gives `Message::Binary` for a snapshot, `Message::Text` for a
  `match_state`, and `Message::Text` (the fallback) for a snapshot with 256 shots.
- S4: JSON `input` stays accepted: the existing match tests send `MatchCommand::Input` directly; S4 sends a JSON
  `input` over the socket in a duel and sees its ack, like S2.
- S3: a garbage binary frame (`[0xff, 0x00]`) gets no reply and the session keeps working (a following JSON `ping`
  gets its `pong`).
- Existing gateway and match tests stay green (they read text frames and skip binary ones; `next_of` already skips
  non-text frames).

## Edge cases

- Pausing, rejoin, `match_state` and every other message: JSON, unchanged.
- The vite dev proxy forwards binary frames like text ones.
- `Snapshot.shots` per tick is at most 16 today (two shotgun pulls of 8); the `u8` count leaves room for bursts
  (per-frame-fire) up to 255, beyond which the JSON fallback (D4) applies.

## Affected files

`shared/src/wire.rs` (new), `shared/src/lib.rs`, `shared/wire/fixtures.json` (new), `client/src/net/wire.ts` (new),
`client/src/net/wire.test.ts` (new), `client/src/net/connection.ts`, `server/src/gateway/session.rs`,
`server/src/gateway/mod.rs` (tests), `docs/adr/0010-binary-hot-path.md` (new), `docs/adr/0003-…`, `CLAUDE.md`
(mirror list), this plan.

## Slices

1. Rust codec + fixtures: W1–W4 red → green.
2. TS codec: T1, T2 red → green.
3. Wire it in: server session sends binary snapshots and accepts binary inputs (S1–S3 red → green); client
   `Connection` decodes/encodes (covered by T1/T2 + the build; manual check in the browser).
4. Docs: ADR-0010, ADR-0003 line, CLAUDE.md mirror list and summary, `docs/architecture/README.md` if it names JSON
   snapshots.
