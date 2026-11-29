# Plan: translations

Issue: #88. Every visible string becomes translatable; English and Brazilian Portuguese ship.

## Goal

A player whose browser prefers Portuguese (or who picks it in Settings) sees the whole client in pt-BR: menu pages,
HUD, toasts, How to play, game over, History, errors.

## Out of scope

- Languages other than English and pt-BR (D1). Server text: none reaches the player (D5).
- Translating player names, arena names, key labels (from the keyboard layout), time-control numbers (D6).

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | English (`en`) and Brazilian Portuguese (`pt-BR`); one catalogue file per language, so another language is one more file. |
| D2 (Q2) | **Starting language**: a saved choice (the Settings field `language`, stored with the other settings; absent = follow the browser) wins; else the first of `navigator.languages` that matches (`pt*` → pt-BR, `en*` → en); else English. |
| D3 (Q3) | No library. `client/src/i18n/`: `en.ts` is the catalogue (`export const en = {...}`; text that varies is a function), `Catalogue = typeof en`; `ptBR.ts` is `const ptBR: Catalogue`, so a missing or extra key fails the typecheck; a test checks key parity too. `i18n.ts` holds the current language: `language()`, `setLanguage(lang)`, `tr()` (the current catalogue), `locale()` (for `Intl`), `detectLanguage(saved, navigatorLanguages)`. Tests run in English unless they set pt-BR (and reset it). |
| D4 (Q3, Q4) | `index.html` marks static text with `data-i18n="key"` (text content) and `data-i18n-attr="attr:key;attr:key"` (placeholder, title, aria-label); `applyStatic(root)` fills them from `tr().static`. It runs at startup and on a language change. |
| D5 (Q5) | No server or protocol change. REST errors already map by status in `client/src/net/*`; those texts come from the catalogue. The one server text shown (the auth 400 for an invalid username) is replaced by the client's own `validateName` message (the rules are mirrored). |
| D6 (Q6) | Player names, arena names (Crucible, Crossroads, Monolith, Split), key labels, notation (`Nxd5`, the K/Q/R/B/N letters) and time-control numbers stay as they are. Category names Bullet / Blitz / Rapid stay (used in Brazilian chess too). Pieces, sides, chess terms, weapons and traits are translated. |
| D7 (Q7) | Dates and numbers use `Intl` with `locale()` (`en-US` or `pt-BR`): History's short date, member-since month, decimals (`1,24 s`, percentages). |
| D8 (Q8) | pt-BR wording by the assistant, reviewed by the owner in the game. Terms: Partida, Fila, Duelo, Arena, Contagem regressiva, Revanche, Partida privada, Convite, Treino, Ranking, Peão / Cavalo / Bispo / Torre / Dama / Rei, Brancas / Pretas, xeque / xeque-mate / afogamento. |
| D9 (Q4) | **Language** setting in Settings (a select: English, Português (Brasil)). A switch saves it, re-applies the static text and re-renders the menu at once; HUD texts are computed per frame or per update, so they follow on their next update. Notes already shown (a toast, a menu note) keep the language they were made in. |
| D10 (Q9) | `<html lang>` and `document.title` follow the language. |

## Expected behaviours (tests)

- L1 `detectLanguage`: saved `pt-BR` → pt-BR; saved junk → ignored; `["pt-PT","en"]` → pt-BR; `["fr","en-GB"]` → en; `["fr"]` → en; `[]` → en.
- L2 catalogue parity: every key path of `en` exists in `ptBR` with the same kind (string / function / object), and no extra keys; every `data-i18n` and `data-i18n-attr` key used in `index.html` exists in `en.static`.
- L3 `text.ts` in pt-BR: `resultText` (`Você venceu — xeque-mate`), `duelEndedText`, `weaponName`, `traitName`, `fightPrompt`, `practicePieceText`, `historyRow` date (`21 de nov., 14:30`), `memberSinceText`, `practiceStatsText` (`1,24 s`), `playedText` plural.
- L4 net error texts in pt-BR (`authErrorText` 401, 429 with minutes; one REST client's network failure).
- L5 the auth 400 shows the `validateName` reason, not the server's text.
- L6 `applyStatic`: fills text and attributes from the catalogue, in both languages (DOM-free fake elements, as other UI tests do).
- L7 the Settings switch: `setLanguage` saves to storage and the next `tr()` is the new catalogue.
- Existing tests keep passing in English.

## Affected files

- New `client/src/i18n/` (`i18n.ts`, `en.ts`, `ptBR.ts`, `static.ts`, tests).
- `client/src/ui/text.ts`, `outcome.ts`, `menu.ts`, `hud.ts`, `boardSvg.ts`; `client/src/game/clientFlow.ts`, `clientMatch.ts`,
  `name.ts`, `keyBindings.ts` (action names), `connectionMeter.ts`; `client/src/net/auth.ts`, `account.ts`, `history.ts`,
  `profile.ts`, `leaderboard.ts`; `client/src/main.ts`; `client/index.html`.
- `GLOSSARY.md` (**Language**), `CLAUDE.md` = `AGENTS.md`.

## Slices

1. The i18n core: detection, catalogues (en + pt-BR skeleton), parity test (L1, L2 core).
2. `text.ts`, `outcome.ts` and the HUD texts through `tr()` (L3).
3. Net and flow texts (L4, L5); name rules; key action names; connection toast.
4. `index.html` static text and `applyStatic` (L2 html, L6); title and `lang`.
5. The Settings select and live switch (L7); docs.

## As built

- D2: the choice is the Settings field `language` (null = follow the browser), stored with the other settings, not
  a key of its own; the select also offers "Automatic (browser)".
- D7: month names and date/decimal formats are catalogue entries (`date`, `decimal`); `Intl` gives only the numeric
  parts in the player's time zone, so output never depends on the runtime's ICU data.
- D5: a refused signup (400) is explained from the attempt itself: a password outside 8–128 characters, else the
  username rules.
- Board theme names are translated too (`theme`); key labels and Bullet / Blitz / Rapid stay as they are.
- Elements whose text the code rewrites (the overlay, How to play's controls line, the practice dummy mode, the
  trait key) carry no `data-i18n`; on a language change `Menu.relabel()` redraws the menu's built-once texts and the
  whole view.
