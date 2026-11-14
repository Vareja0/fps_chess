## Summary

<!-- What changes and why, in a few lines. -->

Closes #

## Type

- [ ] Bug fix
- [ ] Feature
- [ ] Task (refactor, chore, docs, tuning)

## How to test

<!-- Steps a reviewer can follow, e.g. two browser tabs, capture a piece, check duel starts. -->

## Checklist

- [ ] `cargo test --workspace` passes
- [ ] `cd client && npm run build` passes (typecheck + bundle)
- [ ] Protocol / movement changes mirrored on both sides (`shared/` ↔ `client/src/net/protocol.ts`, `client/src/game/movement.ts`)
- [ ] Server stays authoritative (client sends inputs/moves only)
- [ ] Docs updated where relevant: `docs/game-design.md`, `GLOSSARY.md`, ADR in `docs/adr/`

## Screenshots / video

<!-- For rendering, UI or gameplay changes. -->
