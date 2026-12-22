import { reactive } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { Locale } from "./i18n";

export const CURRENT_SCHEMA_VERSION = 2;

export const COLOR_KEYS = [
  "background",
  "panel",
  "bar",
  "barText",
  "button",
  "buttonText",
  "text",
  "accent",
] as const;

export type ColorKey = (typeof COLOR_KEYS)[number];
export type Preset = "concept" | "light" | "ocean" | "amoled" | "custom";

export interface GeneralSettings {
  startupBehavior: "empty" | "restoreLast";
  restoreAutosave: boolean;
}

export interface Theme {
  preset: Preset;
  colors: Record<ColorKey, string>;
  frostedGlass: boolean;
  blurIntensity: number;
  panelOpacity: number;
  animations: boolean;
  fontSize: number;
  compactMode: boolean;
  /** Subtle frosted-glass flashlight glow around cursor (off by default). */
  cursorSpotlight: boolean;
}

export interface Workspace {
  trackPanel: boolean;
  pianoRoll: boolean;
  terminal: boolean;
  pxPerSec: number;
  trackPanelWidth: number;
  bottomHeight: number;
  terminalWidth: number;
  uiScale: number;
  defaultSnap: boolean;
  snapDivision: number;
  zoomWheelStep: number;
  noteColorMode: "track" | "accent";
  rememberLayout: boolean;
}

export interface AudioSettings {
  outputDevice: string | null;
  inputDevice: string | null;
  bufferSize: number;
  sampleRate: number;
}

export interface PerformanceSettings {
  onnxThreads: number;
  onnxProvider: "cpu" | "dml";
  waveformCacheLimit: number;
  singingCacheEnabled: boolean;
  lowPowerMode: boolean;
}

export interface FilesSettings {
  projectsDir: string;
  exportsDir: string;
  autosaveIntervalSec: number;
  maxBackups: number;
}

export interface PrivacySettings {
  allowCloudProviders: boolean;
  allowUpdateChecks: boolean;
  verboseDiagnosticsLog: boolean;
}

export interface VoiceProviderSettings {
  /** Azure AI Speech region (e.g. "westeurope"); API keys are kept in the OS vault. */
  azureRegion: string | null;
}

export interface Settings {
  schemaVersion: number;
  language: Locale;
  general: GeneralSettings;
  theme: Theme;
  workspace: Workspace;
  audio: AudioSettings;
  performance: PerformanceSettings;
  files: FilesSettings;
  privacy: PrivacySettings;
  shortcuts: Record<string, string>;
  recentProjects: string[];
  voiceProviders: VoiceProviderSettings;
}

export const DEFAULT_GENERAL: GeneralSettings = {
  startupBehavior: "empty",
  restoreAutosave: true,
};

export const PRESETS: Record<Exclude<Preset, "custom">, { colors: Record<ColorKey, string> }> = {
  concept: {
    colors: {
      background: "#101010",
      panel: "#181818",
      bar: "#252525",
      barText: "#EEEEEE",
      button: "#292929",
      buttonText: "#EEEEEE",
      text: "#EEEEEE",
      accent: "#F2CD65",
    },
  },
  light: {
    colors: {
      background: "#E6E6E6",
      panel: "#FFFFFF",
      bar: "#F5F5F5",
      barText: "#111111",
      button: "#DCDCDC",
      buttonText: "#111111",
      text: "#111111",
      accent: "#1565C0",
    },
  },
  ocean: {
    colors: {
      background: "#07121F",
      panel: "#0E2236",
      bar: "#1B3A5C",
      barText: "#E6F1FF",
      button: "#2A5079",
      buttonText: "#E6F1FF",
      text: "#E6F1FF",
      accent: "#5BC0EB",
    },
  },
  amoled: {
    colors: {
      background: "#000000",
      panel: "#0B0B0D",
      bar: "#141418",
      barText: "#EEEEEE",
      button: "#1C1C22",
      buttonText: "#EEEEEE",
      text: "#EEEEEE",
      accent: "#F2CD65",
    },
  },
};

export const ACCENT_SWATCHES = [
  "#F2CD65",
  "#3B82F6",
  "#7C3AED",
  "#E11D48",
  "#10B981",
  "#EA580C",
  "#5BC0EB",
];

export const DEFAULT_THEME: Theme = {
  preset: "concept",
  colors: { ...PRESETS.concept.colors },
  frostedGlass: true,
  blurIntensity: 26,
  panelOpacity: 68,
  animations: true,
  fontSize: 14,
  compactMode: false,
  cursorSpotlight: false,
};

export const DEFAULT_WORKSPACE: Workspace = {
  trackPanel: true,
  pianoRoll: true,
  terminal: false,
  pxPerSec: 60,
  trackPanelWidth: 300,
  bottomHeight: 420,
  terminalWidth: 511,
  uiScale: 1,
  defaultSnap: true,
  snapDivision: 16,
  zoomWheelStep: 1.25,
  noteColorMode: "track",
  rememberLayout: true,
};

export const DEFAULT_AUDIO: AudioSettings = {
  outputDevice: null,
  inputDevice: null,
  bufferSize: 512,
  sampleRate: 48000,
};

export const DEFAULT_PERFORMANCE: PerformanceSettings = {
  onnxThreads: 4,
  onnxProvider: "cpu",
  waveformCacheLimit: 256,
  singingCacheEnabled: true,
  lowPowerMode: false,
};

export const DEFAULT_FILES: FilesSettings = {
  projectsDir: "",
  exportsDir: "",
  autosaveIntervalSec: 60,
  maxBackups: 3,
};

export const DEFAULT_PRIVACY: PrivacySettings = {
  allowCloudProviders: true,
  allowUpdateChecks: false,
  verboseDiagnosticsLog: false,
};

export const DEFAULT_VOICE_PROVIDERS: VoiceProviderSettings = {
  azureRegion: null,
};

export const settings = reactive<Settings>({
  schemaVersion: CURRENT_SCHEMA_VERSION,
  language: "en",
  general: { ...DEFAULT_GENERAL },
  theme: { ...DEFAULT_THEME, colors: { ...PRESETS.concept.colors } },
  workspace: { ...DEFAULT_WORKSPACE },
  audio: { ...DEFAULT_AUDIO },
  performance: { ...DEFAULT_PERFORMANCE },
  files: { ...DEFAULT_FILES },
  privacy: { ...DEFAULT_PRIVACY },
  shortcuts: {},
  recentProjects: [],
  voiceProviders: { ...DEFAULT_VOICE_PROVIDERS },
});

/** Plain copy; structuredClone cannot clone Vue reactive proxies. */
export function cloneSettings(source: Settings): Settings {
  return JSON.parse(JSON.stringify(source));
}

/** Updates in place so components holding references to settings.workspace keep working. */
function replaceSettings(next: Partial<Settings>) {
  settings.schemaVersion = next.schemaVersion ?? CURRENT_SCHEMA_VERSION;
  if (next.language) settings.language = next.language;
  Object.assign(settings.general, DEFAULT_GENERAL, next.general ?? {});
  Object.assign(settings.theme, { ...DEFAULT_THEME }, next.theme ?? {});
  settings.theme.colors = { ...PRESETS.concept.colors, ...(next.theme?.colors ?? {}) };
  Object.assign(settings.workspace, DEFAULT_WORKSPACE, next.workspace ?? {});
  Object.assign(settings.audio, DEFAULT_AUDIO, next.audio ?? {});
  Object.assign(settings.performance, DEFAULT_PERFORMANCE, next.performance ?? {});
  Object.assign(settings.files, DEFAULT_FILES, next.files ?? {});
  Object.assign(settings.privacy, DEFAULT_PRIVACY, next.privacy ?? {});
  settings.shortcuts = { ...(next.shortcuts ?? {}) };
  settings.recentProjects = Array.isArray(next.recentProjects) ? next.recentProjects : [];
  Object.assign(settings.voiceProviders, DEFAULT_VOICE_PROVIDERS, next.voiceProviders ?? {});
}

/** Writes the theme into CSS variables, motion/glass/density flags, UI scale, and document language/dir. */
export function applySettings(source: Settings) {
  const root = document.documentElement;
  for (const key of COLOR_KEYS) {
    const name = key.replace(/[A-Z]/g, (letter) => `-${letter.toLowerCase()}`);
    root.style.setProperty(`--${name}`, source.theme.colors[key]);
  }
  const glassOn = source.theme.frostedGlass !== false;
  const blur = glassOn ? Math.max(0, Math.min(40, source.theme.blurIntensity ?? 26)) : 0;
  const opacity = glassOn ? Math.max(45, Math.min(100, source.theme.panelOpacity ?? 68)) : 98;
  root.style.setProperty("--m3-blur", `${blur}px`);
  root.style.setProperty("--m3-blur-dialog", `${glassOn ? Math.min(48, blur + 6) : 0}px`);
  root.style.setProperty("--m3-panel-opacity", `${opacity}%`);
  root.style.setProperty("--m3-panel-elevated-opacity", `${Math.min(100, opacity + 14)}%`);
  root.style.setProperty("--eve-font-size", `${Math.max(12, Math.min(18, source.theme.fontSize ?? 14))}px`);

  root.dataset.glass = glassOn ? "on" : "off";
  const reducedMotion = source.theme.animations === false || source.performance?.lowPowerMode === true;
  root.dataset.reducedMotion = reducedMotion ? "true" : "false";
  root.dataset.compact = source.theme.compactMode ? "true" : "false";
  root.dataset.spotlight =
    source.theme.cursorSpotlight && !source.performance?.lowPowerMode ? "on" : "off";

  root.lang = source.language;
  root.dir = source.language === "he" ? "rtl" : "ltr";

  const scale = Number.isFinite(source.workspace.uiScale)
    ? Math.max(0.85, Math.min(1.5, source.workspace.uiScale))
    : 1;
  root.style.setProperty("--ui-scale", String(scale));
  (root.style as unknown as { zoom?: string }).zoom = scale === 1 ? "" : String(scale);
}

export function exportThemeJson(theme: Theme): string {
  return JSON.stringify(
    {
      format: "eve-theme",
      version: 1,
      preset: theme.preset,
      colors: theme.colors,
      frostedGlass: theme.frostedGlass,
      blurIntensity: theme.blurIntensity,
      panelOpacity: theme.panelOpacity,
    },
    null,
    2,
  );
}

export function parseThemeJson(raw: string): Partial<Theme> | null {
  try {
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    if (!parsed || typeof parsed !== "object" || !parsed.colors || typeof parsed.colors !== "object") {
      return null;
    }
    const colors: Partial<Record<ColorKey, string>> = {};
    const srcColors = parsed.colors as Record<string, unknown>;
    for (const key of COLOR_KEYS) {
      const val = srcColors[key];
      if (typeof val === "string" && /^#[0-9a-fA-F]{6}$/.test(val)) {
        colors[key] = val.toUpperCase();
      }
    }
    if (Object.keys(colors).length === 0) return null;
    const out: Partial<Theme> = {
      preset: "custom",
      colors: { ...PRESETS.concept.colors, ...colors },
    };
    if (typeof parsed.frostedGlass === "boolean") out.frostedGlass = parsed.frostedGlass;
    if (typeof parsed.blurIntensity === "number") {
      out.blurIntensity = Math.max(0, Math.min(40, Math.round(parsed.blurIntensity)));
    }
    if (typeof parsed.panelOpacity === "number") {
      out.panelOpacity = Math.max(45, Math.min(100, Math.round(parsed.panelOpacity)));
    }
    return out;
  } catch {
    return null;
  }
}

/** Loads settings from the Rust core. Returns an error message on failure; defaults stay in place. */
export async function loadSettings(): Promise<string | null> {
  try {
    replaceSettings(await invoke<Settings>("get_settings"));
    return null;
  } catch (error) {
    return String(error);
  }
}

/** Validates and saves settings through the Rust core. Throws the Rust error message on failure. */
export async function persistSettings(next: Settings): Promise<void> {
  replaceSettings(await invoke<Settings>("save_settings", { settings: next }));
}
