// **Board themes** (plan board-themes): the colour sets the player picks in
// Settings for the board's squares and frame, both sides' pieces, and the
// UI's surface and brand colours (extension D9–D14). The highlights keep
// their colours in every theme (D1), so each theme's colours are chosen to
// keep them readable (D6, D12, checked in theme.test.ts). Pure, no Three.js:
// the settings module reads the ids too.

export type ThemeId = "crypt" | "classic" | "forest" | "green" | "contrast";

/** A theme's UI colours (D11), `0xRRGGBB`; each drives CSS variables (`uiVars`). */
export interface UiColors {
  bg: number;
  panel: number;
  panel2: number;
  line: number;
  text: number;
  muted: number;
  /** The action (buttons, wordmark), its hover, the text on it and its edge. */
  accent: number;
  accentHi: number;
  accentInk: number;
  accentEdge: number;
  /** Selection and keyboard focus. */
  focus: number;
  hover: number;
  /** Text field background. */
  field: number;
  /** The sides as shown in the UI (dots, captured pieces, banner glyphs): readable on the panels. */
  sideWhite: number;
  sideBlack: number;
}

/** A board theme's colours, `0xRRGGBB`. */
export interface BoardTheme {
  id: ThemeId;
  name: string;
  whitePiece: number;
  blackPiece: number;
  lightSquare: number;
  darkSquare: number;
  frame: number;
  ui: UiColors;
}

/** One UI row of the plan's D11 table, in its column order. */
function ui(row: string): UiColors {
  const [bg, panel, panel2, line, text, muted, accent, accentHi, accentInk, accentEdge, focus, hover, field, sideWhite, sideBlack] =
    row.split(" ").map((h) => parseInt(h, 16));
  return { bg, panel, panel2, line, text, muted, accent, accentHi, accentInk, accentEdge, focus, hover, field, sideWhite, sideBlack };
}

/** The presets, in Settings order (D1). */
export const THEMES: readonly BoardTheme[] = [
  // Today's dark look (#32): bone vs crimson obsidian on violet-black squares.
  { id: "crypt", name: "Crypt", whitePiece: 0xd8cfbd, blackPiece: 0x6e2a3a, lightSquare: 0x4a4560, darkSquare: 0x1c1924, frame: 0x121018,
    ui: ui("0b0a10 15121c 1f1a29 3a3349 e6e0ee 9a90ad ff2a4a ff5068 050408 a3142c 2ad8ff 2a1f2e 0e0c14 d8cfbd 6e2a3a") },
  { id: "classic", name: "Classic", whitePiece: 0xf2ead8, blackPiece: 0x1e1712, lightSquare: 0x73675c, darkSquare: 0x664729, frame: 0x2e2015,
    ui: ui("1b1510 261d16 33271d 5a4632 f0e6d6 b3a08a c8832a dc9a45 120c06 8a5a1c f0d68a 3a2c20 140f0b f2ead8 8a6a52") },
  { id: "forest", name: "Forest", whitePiece: 0xf0ecd8, blackPiece: 0x4a1d0f, lightSquare: 0x39734d, darkSquare: 0x364c3d, frame: 0x1a2a1e,
    ui: ui("0c140f 14201a 1c2c23 36503f e4efe6 94ab9b e07a3a ee9358 0c0804 9c4f22 9fe07a 233629 0a110d f0ecd8 b0563a") },
  // The familiar green-and-cream online board (user request).
  { id: "green", name: "Green", whitePiece: 0xf9f9f9, blackPiece: 0x312e2b, lightSquare: 0xebecd0, darkSquare: 0x739552, frame: 0x302e2b,
    ui: ui("312e2b 262421 3c3a37 4b4845 ffffff bababa 81b64c 95c95f 0e1a05 5d8a32 f6e65a 45423e 211f1d f9f9f9 8b8987") },
  { id: "contrast", name: "High contrast", whitePiece: 0xffffff, blackPiece: 0xffb000, lightSquare: 0x5a5a5a, darkSquare: 0x1a1a1a, frame: 0x0a0a0a,
    ui: ui("000000 111111 1e1e1e ffffff ffffff d6d6d6 ffb000 ffc640 000000 b37b00 00e5ff 2a2a2a 000000 ffffff ffb000") },
];

export const DEFAULT_THEME_ID: ThemeId = "crypt";

/** The theme `id` names; anything unknown is the default (D5). */
export function themeById(id: string): BoardTheme {
  return THEMES.find((t) => t.id === id) ?? THEMES[0];
}

/** `0xRRGGBB` as CSS `#rrggbb`, for the Board preview (D7). */
export function cssHex(color: number): string {
  return `#${color.toString(16).padStart(6, "0")}`;
}

/** Which CSS custom properties each UI colour drives (D11): the in-game (`--…`) and menu (`--m-…`) names. */
const UI_VARS: Record<keyof UiColors, readonly string[]> = {
  bg: ["--bg", "--m-bg"],
  panel: ["--panel", "--m-header", "--m-card"],
  panel2: ["--panel-2", "--m-card-2"],
  line: ["--line", "--m-line"],
  text: ["--text", "--m-text"],
  muted: ["--muted", "--m-muted"],
  accent: ["--accent", "--m-accent"],
  accentHi: ["--m-accent-hi"],
  accentInk: ["--m-accent-ink"],
  accentEdge: ["--m-accent-edge"],
  focus: ["--accent-2", "--m-focus", "--m-eyebrow"],
  hover: ["--hover"],
  field: ["--input-bg", "--m-field"],
  sideWhite: ["--side-white"],
  sideBlack: ["--side-black"],
};

/** Apply `theme`'s UI colours to a style declaration (the page's root, D13). */
export function applyUiVars(style: { setProperty(name: string, value: string): void }, theme: BoardTheme): void {
  for (const [name, value] of Object.entries(uiVars(theme))) style.setProperty(name, value);
}

/** The CSS variables to set for `theme`'s UI (D13): name → `#rrggbb`. */
export function uiVars(theme: BoardTheme): Record<string, string> {
  const vars: Record<string, string> = {};
  for (const [key, names] of Object.entries(UI_VARS) as [keyof UiColors, readonly string[]][]) {
    for (const name of names) vars[name] = cssHex(theme.ui[key]);
  }
  return vars;
}
