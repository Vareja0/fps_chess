# Plan: the trait row resets outside a duel and writes only on change

Issue: #35. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Trait**), plans [traits](traits.md) D12, [hud](hud.md).
Qn = the grilling questions of #35 (all answered "yes").

## Goal

The HUD's trait row never shows a previous duel's state, and touches the DOM only when what it shows changes.

## Out of scope

Showing the trait row anywhere new; the rest of the HUD; `traitHud` (the pure view, `client/src/ui/text.ts`).

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Clearing** (Q1): `set(null)` after a shown view resets the row once: name `""`, `ready` and `active` classes off, ring `hidden` on. |
| D2 | **Write guards** (Q2): the row remembers what it last applied (initially "nothing applied"); each field is written only when it differs from the remembered value: the name's `textContent`, the `ready` class (`ready && !active`), the `active` class, the ring's `hidden` class (`cooldown === null`), and `--p` (only while the cooldown is not null). `set(null)` when already cleared writes nothing. |
| D3 | **Shape** (Q3): `client/src/ui/traitRow.ts` exports `class TraitRow` constructed from `{ name, row, ring }` elements typed by a minimal interface (`textContent`, `classList.toggle(token, force)`, `style.setProperty(name, value)`), with `set(view: TraitHudView \\| null)`. `Hud` builds it from `#trait-name`, `#trait-row`, `#trait-ring` and `setTrait` delegates to it. |
| D4 | **Docs** (Q5): this plan only. `Hud.reset()` is unchanged: the per-frame `setTrait(null)` outside a duel (`main.ts`) clears the row. The tests use fake elements, no DOM (consistent with plan traits D12's "no DOM tests"). |
| D5 | **Memory** (review): a "write" is any `textContent` assignment, `classList.toggle` call or `style.setProperty` call. `set(null)` forgets everything remembered (R5). A view with `cooldown: null` keeps the remembered `--p` (the DOM keeps it too), so cooldown 0.5 → null → 0.5 does not rewrite `--p`. |

## Expected behaviours (tests, `client/src/ui/traitRow.test.ts`, fake elements recording writes)

- R1 (Q4a): a ready view, then `set(null)`: name `""`, no `ready`/`active`, ring hidden.
- R2 (Q4b): the same view twice: the second `set` records no writes.
- R3 (Q4c): `set(null)` twice after a view: the second records no writes; `set(null)` on a fresh row records none.
- R4 (Q4d): a cooldown view (0.5) shows the ring and writes `--p` "0.5"; then the same view with cooldown 0.4 records
  exactly one write, `--p` "0.4".
- R5 (Q4e): view A, `set(null)`, view A again: every field of A is written again (the row was cleared).

## Affected files

`client/src/ui/traitRow.ts` (new), `client/src/ui/traitRow.test.ts` (new), `client/src/ui/hud.ts`, this plan.

## Slices

1. R1–R5 red → `TraitRow` → green; `Hud` delegates to it (build + manual check).
