# ADR-0002: Three.js client in TypeScript; protocol mirrored by hand

Status: accepted (2026-11-14)

## Context

The diagram allows Three.js or Bevy (WASM) for rendering. The client needs the protocol types and the movement step the server uses.

## Decision

- Three.js + TypeScript, bundled with Vite. Smaller bundle and faster iteration than Bevy/WASM.
- Protocol types (`shared/src/protocol.rs`) and movement (`shared/src/movement.rs`) are mirrored by hand in `client/src/net/protocol.ts` and `client/src/game/movement.ts`.

## Consequences

- Any protocol or movement change must touch both sides. Rust tests pin the JSON shape.
- Revisit with code generation (e.g. `ts-rs`) or compiling `shared` to WASM once the protocol grows or drift bites.
