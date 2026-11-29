// Local player settings (plan interface D5): mouse sensitivity, invert Y,
// field of view, volume, and the **Board theme** (plan board-themes D5).
// Stored in the browser, validated per field on load so corrupt or edited
// storage can never produce garbage in the game.
import { DEFAULT_THEME_ID, themeById, type ThemeId } from "../render/theme";
import { DEFAULT_KEYS, loadKeys, type KeyBindings } from "./keyBindings";
import { parseLanguage, type Language } from "../i18n/i18n";

export interface Settings {
  /** Multiplier on the base look rate, 0.2..2.0. */
  sensitivity: number;
  invertY: boolean;
  /** First-person field of view in degrees, 60..100. */
  fov: number;
  /** Master volume 0..100: the gain of every sound cue (plan game-audio D4). */
  volume: number;
  /** The board's colours (plan board-themes). */
  theme: ThemeId;
  /** The duel actions' keys (plan key-bindings D6). */
  bindings: KeyBindings;
  /** The chosen **Language**; null follows the browser (plan translations D2). */
  language: Language | null;
}

export const DEFAULT_SETTINGS: Readonly<Settings> = Object.freeze({
  sensitivity: 1,
  invertY: false,
  fov: 75,
  volume: 80,
  theme: DEFAULT_THEME_ID,
  bindings: DEFAULT_KEYS as KeyBindings,
  language: null,
});

/** The defaults as a fresh object, bindings included (never shared, plan key-bindings S1). */
export function defaultSettings(): Settings {
  return { ...DEFAULT_SETTINGS, bindings: { ...DEFAULT_KEYS } };
}

export const SETTINGS_KEY = "fps-chess-settings";

const RANGES: Record<Exclude<keyof Settings, "invertY" | "theme" | "bindings" | "language">, readonly [number, number]> = {
  sensitivity: [0.2, 2],
  fov: [60, 100],
  volume: [0, 100],
};

function numberField(value: unknown, [min, max]: readonly [number, number], fallback: number): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return fallback;
  return Math.min(max, Math.max(min, value));
}

/** Parse stored settings; every field falls back or clamps on its own. */
export function loadSettings(raw: string | null): Settings {
  if (raw === null) return defaultSettings();
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return defaultSettings();
  }
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    return defaultSettings();
  }
  const obj = parsed as Record<string, unknown>;
  return {
    sensitivity: numberField(obj.sensitivity, RANGES.sensitivity, DEFAULT_SETTINGS.sensitivity),
    invertY: typeof obj.invertY === "boolean" ? obj.invertY : DEFAULT_SETTINGS.invertY,
    fov: numberField(obj.fov, RANGES.fov, DEFAULT_SETTINGS.fov),
    volume: numberField(obj.volume, RANGES.volume, DEFAULT_SETTINGS.volume),
    // Unknown or non-string ids are the default theme (D5).
    theme: themeById(typeof obj.theme === "string" ? obj.theme : DEFAULT_THEME_ID).id,
    bindings: loadKeys(obj.bindings),
    language: parseLanguage(obj.language),
  };
}

export function serializeSettings(settings: Settings): string {
  return JSON.stringify(settings);
}
