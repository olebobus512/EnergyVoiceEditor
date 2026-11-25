export interface SingingNote { startTick: number; durationTick: number; midi: number; lyric: string }
export interface SingingScore { apiVersion: 1; language: "en"; tempo: number; quality: "draft" | "final"; seed: number; notes: SingingNote[] }
export interface SingingStatus { root: string; ready: boolean; backend: string; provider: string; sampleRate: number }
export interface SingingTake {
  path: string; durationSec: number; sampleRate: number; elapsedSec: number; cacheHit: boolean; attribution: string;
  phonemes: { phoneme: string; startSec: number; durationSec: number }[];
}
export function demoScore(): SingingScore {
  return { apiVersion: 1, language: "en", tempo: 120, quality: "draft", seed: 42,
    notes: ["we", "can", "see", "light"].map((lyric, i) => ({ startTick: i * 1920, durationTick: 1920, midi: [60, 64, 67, 65][i]!, lyric })) };
}
