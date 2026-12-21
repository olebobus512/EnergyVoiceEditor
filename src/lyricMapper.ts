/**
 * Pure lyric-to-note mapping utilities for the Vocal Studio.
 * Preserves explicit bracketed phoneme sequences `[hh eh l ow]`, breath/pause
 * tokens `[AP]`/`[SP]`, and standalone melisma continuation `-`.
 */

const TOKEN_RE = /\[[^\]]*\]|[^\s]+/g;

/**
 * Splits a full lyric line into tokens suitable for assigning to notes.
 * Explicit hyphenated syllables (`hel-lo`) split into `["hel", "lo"]`, while
 * standalone `-` is preserved as a melisma continuation token.
 */
export function tokenizeLyricLine(line: string): string[] {
  const raw = line.match(TOKEN_RE) ?? [];
  const tokens: string[] = [];
  for (const part of raw) {
    if (part.startsWith("[") && part.endsWith("]")) {
      tokens.push(part);
      continue;
    }
    if (part === "-") {
      tokens.push("-");
      continue;
    }
    if (part.includes("-")) {
      const pieces = part.split("-").filter((p) => p.length > 0);
      if (pieces.length > 0) {
        tokens.push(...pieces);
        continue;
      }
    }
    tokens.push(part);
  }
  return tokens;
}

/**
 * Maps a tokenized lyric line onto `noteCount` notes.
 * Extra notes beyond the supplied tokens become empty strings so sync status
 * accurately highlights unassigned notes.
 */
export function distributeLyricsToNotes(
  line: string,
  noteCount: number,
  _existingLyrics?: string[],
): string[] {
  const tokens = tokenizeLyricLine(line);
  const result: string[] = [];
  for (let i = 0; i < noteCount; i++) {
    result.push(tokens[i] ?? "");
  }
  return result;
}

/**
 * Rebuilds a clean single-line text representation from a sequence of notes.
 */
export function notesToLyricLine(notes: { lyric: string }[]): string {
  return notes
    .map((n) => n.lyric.trim())
    .filter((token) => token.length > 0)
    .join(" ");
}

/**
 * Simple heuristic English syllable splitter used ONLY when the user explicitly
 * clicks "Split syllables". Preserves bracketed phonemes and melismas.
 */
export function splitWordIntoSyllables(word: string): string[] {
  const trimmed = word.trim();
  if (!trimmed || trimmed === "-" || (trimmed.startsWith("[") && trimmed.endsWith("]"))) {
    return [trimmed];
  }
  if (trimmed.length <= 3) return [trimmed];
  const groups = trimmed.match(/[^aeiouyAEIOUY]*[aeiouyAEIOUY]+(?:[^aeiouyAEIOUY](?![aeiouyAEIOUY]))?/g);
  if (!groups || groups.length <= 1) return [trimmed];
  // Merge trailing single consonant onto last vowel group if leftover.
  const consumed = groups.join("");
  if (consumed.length < trimmed.length) {
    groups[groups.length - 1] += trimmed.slice(consumed.length);
  }
  return groups;
}
