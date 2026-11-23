// **Board themes** (plan board-themes): the colour sets the player picks in
// Settings for the board's squares and frame and both sides' pieces. The
// highlights keep their colours in every theme (D1), so each theme's colours
// are chosen to keep them readable (D6, checked in theme.test.ts). Pure, no
// Three.js: the settings module reads the ids too.

export type ThemeId = "crypt" | "classic" | "forest" | "green" | "contrast";

/** A board theme's colours, `0xRRGGBB`. */
export interface BoardTheme {
  id: ThemeId;
  name: string;
  whitePiece: number;
  blackPiece: number;
  lightSquare: number;
  darkSquare: number;
  frame: number;
}

/** The presets, in Settings order (D1). */
export const THEMES: readonly BoardTheme[] = [
  // Today's dark look (#32): bone vs crimson obsidian on violet-black squares.
  { id: "crypt", name: "Crypt", whitePiece: 0xd8cfbd, blackPiece: 0x6e2a3a, lightSquare: 0x4a4560, darkSquare: 0x1c1924, frame: 0x121018 },
  { id: "classic", name: "Classic", whitePiece: 0xf2ead8, blackPiece: 0x1e1712, lightSquare: 0x73675c, darkSquare: 0x664729, frame: 0x2e2015 },
  { id: "forest", name: "Forest", whitePiece: 0xf0ecd8, blackPiece: 0x4a1d0f, lightSquare: 0x39734d, darkSquare: 0x364c3d, frame: 0x1a2a1e },
  // The familiar green-and-cream online board (user request).
  { id: "green", name: "Green", whitePiece: 0xf9f9f9, blackPiece: 0x312e2b, lightSquare: 0xebecd0, darkSquare: 0x739552, frame: 0x302e2b },
  { id: "contrast", name: "High contrast", whitePiece: 0xffffff, blackPiece: 0xffb000, lightSquare: 0x5a5a5a, darkSquare: 0x1a1a1a, frame: 0x0a0a0a },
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
