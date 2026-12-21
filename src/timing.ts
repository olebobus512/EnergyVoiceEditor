/**
 * Musical timing utilities preserving SingingScore PPQ = 960 precision.
 */

export const PPQ = 960;

export function beatsToTicks(beats: number): number {
  return Math.round(beats * PPQ);
}

export function ticksToBeats(ticks: number): number {
  return ticks / PPQ;
}

export function beatsToSeconds(beats: number, bpm: number): number {
  const safeBpm = Number.isFinite(bpm) && bpm > 0 ? bpm : 120;
  return (beats * 60) / safeBpm;
}

export function secondsToBeats(seconds: number, bpm: number): number {
  const safeBpm = Number.isFinite(bpm) && bpm > 0 ? bpm : 120;
  return (seconds * safeBpm) / 60;
}

export function ticksToSeconds(ticks: number, bpm: number): number {
  return beatsToSeconds(ticksToBeats(ticks), bpm);
}

export function secondsToTicks(seconds: number, bpm: number): number {
  return beatsToTicks(secondsToBeats(seconds, bpm));
}

/**
 * Quantizes a tick value to the nearest grid division (e.g. 4 = 1/4, 8 = 1/8, 16 = 1/16, 32 = 1/32).
 */
export function quantizeTicks(ticks: number, division: number): number {
  const step = Math.max(1, Math.round((PPQ * 4) / Math.max(1, division)));
  return Math.round(ticks / step) * step;
}

/**
 * Quantizes a beat value using integer PPQ = 960 ticks to avoid floating-point drift.
 */
export function quantizeBeats(beats: number, division: number): number {
  return ticksToBeats(quantizeTicks(beatsToTicks(beats), division));
}
