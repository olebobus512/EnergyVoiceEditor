export type VocalParameterId =
  | "pitch"
  | "vibrato"
  | "breathiness"
  | "tension"
  | "energy"
  | "gender"
  | "phonemeTiming"
  | "dynamics";

export interface VocalParameterSpec {
  id: VocalParameterId;
  min: number;
  max: number;
  defaultValue: number;
  step: number;
  unit: string;
}

export interface SingingParameters {
  pitchShift: number;
  vibratoDepth: number;
  vibratoRate: number;
  breathiness: number;
  energy: number;
  gender: number;
  phonemeTiming: number;
}

export function defaultSingingParameters(): SingingParameters {
  return {
    pitchShift: 0,
    vibratoDepth: 0,
    vibratoRate: 5.5,
    breathiness: 0,
    energy: 0,
    gender: 0,
    phonemeTiming: 1,
  };
}

export function hasCustomParameters(params: SingingParameters): boolean {
  const d = defaultSingingParameters();
  return (
    Math.abs(params.pitchShift - d.pitchShift) > 1e-4 ||
    Math.abs(params.vibratoDepth - d.vibratoDepth) > 1e-4 ||
    Math.abs(params.vibratoRate - d.vibratoRate) > 1e-4 ||
    Math.abs(params.breathiness - d.breathiness) > 1e-4 ||
    Math.abs(params.energy - d.energy) > 1e-4 ||
    Math.abs(params.gender - d.gender) > 1e-4 ||
    Math.abs(params.phonemeTiming - d.phonemeTiming) > 1e-4
  );
}

export interface SingingNote {
  startTick: number;
  durationTick: number;
  midi: number;
  lyric: string;
}

export interface SingingScore {
  apiVersion: 1;
  language: "en";
  tempo: number;
  quality: "draft" | "final";
  seed: number;
  notes: SingingNote[];
  parameters?: SingingParameters;
}

export interface SingingStatus {
  root: string;
  ready: boolean;
  backend: string;
  provider: string;
  sampleRate: number;
}

export interface SingingModelInfo {
  id: string;
  name: string;
  engine: string;
  providerId: string;
  languages: string[];
  sizeBytes: number;
  installed: boolean;
  status: "ready" | "missing" | "unsupported";
  license: string;
  licenseUrl: string;
  vocoderLicenseUrl: string;
  sampleRate: number;
  root: string;
  supportedParameters: VocalParameterSpec[];
  unsupportedReason?: string | null;
}

export interface SingingDiagnostics {
  python312Found: boolean;
  python312Version: string;
  venvExists: boolean;
  packages: Record<string, string>;
  assetsTotal: number;
  assetsPresent: number;
  missingAssets: string[];
  cacheFiles: number;
  cacheBytes: number;
  root: string;
  issues: string[];
}

export interface SingingInstallProgress {
  stage: string;
  progress: number;
  message: string;
  downloadedBytes?: number;
  totalBytes?: number;
}

export interface LyricCheckItem {
  word: string;
  known: boolean;
  phonemes: string[];
  kind: "word" | "melisma" | "phoneme" | "pause" | "unknown";
}

export interface SingingTake {
  path: string;
  durationSec: number;
  sampleRate: number;
  elapsedSec: number;
  cacheHit: boolean;
  attribution: string;
  phonemes: { phoneme: string; startSec: number; durationSec: number }[];
}

export function demoScore(): SingingScore {
  return {
    apiVersion: 1,
    language: "en",
    tempo: 120,
    quality: "draft",
    seed: 42,
    notes: ["we", "can", "see", "light"].map((lyric, i) => ({
      startTick: i * 1920,
      durationTick: 1920,
      midi: [60, 64, 67, 65][i]!,
      lyric,
    })),
  };
}
