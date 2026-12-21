import { reactive } from "vue";
import { isHexColor, pickDefaultColor, TRACK_PALETTE } from "./trackColors";
import { emptyChain, newEffect, parseEffectPresets, parseEffects, type EffectChain, type EffectPreset } from "./effects";

export type TrackType = "voice" | "audio" | "instrument" | "midi" | "automation";

export interface VibratoSettings {
  /** Depth in semitones (0..2). */
  depth: number;
  /** Rate in Hz (0.1..12). */
  rate: number;
  /** Delay before vibrato onset in seconds (0..2). */
  delay: number;
}

export interface Note {
  id: string;
  midi: number;
  velocity: number;
  start: number;
  duration: number;
  lyric: string;
  /** Optional explicit phoneme override (e.g. "[hh eh l ow]"). */
  phonemes?: string;
  /** Optional per-note pitch bend curve (time in 0..1 normalized note length, value in semitones -12..12). */
  pitchBend?: ExpressionPoint[];
  /** Optional per-note vibrato. */
  vibrato?: VibratoSettings;
  /** Optional portamento glide time in seconds from the previous note (0..1). */
  portamento?: number;
}

export interface TimelineMarker {
  id: string;
  name: string;
  /** Time position on the timeline in seconds. */
  time: number;
  color?: string;
}

export interface AutomationTarget {
  trackId: string;
  param: "volume" | "pan";
}

export interface ExpressionPoint {
  time: number;
  value: number;
}

export interface Clip {
  id: string;
  name: string;
  /** Absolute path to a WAV file on disk (optional for synthesized vocal/note clips). */
  path: string;
  start: number;
  duration: number;
  text?: string;
  notes?: Note[];
  curves?: Record<string, ExpressionPoint[]>;
}

export type TrackHeight = "compact" | "normal" | "large";

export interface Track {
  effects?: EffectChain;
  id: string;
  type: TrackType;
  name: string;
  voiceId?: string;
  instrument?: string;
  /** Track colour as #RRGGBB. Older project files without a colour get one when they are opened. */
  color: string;
  height: TrackHeight;
  volume: number;
  pan: number;
  muted: boolean;
  solo: boolean;
  clips: Clip[];
  /** Present when type === "automation". */
  automationTarget?: AutomationTarget;
  /** Time (seconds) -> normalized value (0..2 for volume, -1..1 for pan). */
  automationPoints?: ExpressionPoint[];
}

export interface Project {
  version: 3;
  name: string;
  sampleRate: number;
  tempo?: number;
  timeSignature?: [number, number];
  tracks: Track[];
  markers?: TimelineMarker[];
  masterEffects?: EffectChain;
  effectPresets?: EffectPreset[];
}

const MAX_HISTORY = 100;

/** Row height in pixels for each track height setting. Headers and lanes both read this, so they stay aligned. */
export const ROW_HEIGHTS: Record<TrackHeight, number> = { compact: 40, normal: 60, large: 96 };

export function trackRowHeight(track: Track): number {
  return ROW_HEIGHTS[track.height] ?? ROW_HEIGHTS.normal;
}

/** Only voice, audio and instrument tracks hold clips. */
export function acceptsClips(type: TrackType): boolean {
  return type === "voice" || type === "audio" || type === "instrument" || type === "midi";
}

export function emptyProject(name = "Untitled"): Project {
  return {
    version: 3,
    name,
    sampleRate: 48000,
    tempo: 120,
    timeSignature: [4, 4],
    markers: [],
    tracks: [
      {
        id: "track-1",
        type: "voice",
        name: "Voice 1",
        color: TRACK_PALETTE[0],
        height: "normal",
        volume: 0.8,
        pan: 0,
        muted: false,
        solo: false,
        clips: [],
      },
    ],
  };
}

export const doc = reactive({
  project: emptyProject(),
  path: null as string | null,
  dirty: false,
  selectedTrack: null as string | null,
  selectedClips: [] as string[],
  selectedNote: null as string | null,
  selectedNotes: [] as string[],
  activeClipId: null as string | null,
  clipboard: [] as Clip[],
  playhead: 0,
  loop: false,
  loopStart: 0,
  loopEnd: 16,
  metronome: false,
  countIn: false,
  speed: 1,
  masterVolume: 0.8,
});

const history = reactive({ past: [] as string[], future: [] as string[] });

export const canUndo = () => history.past.length > 0;
export const canRedo = () => history.future.length > 0;

function snapshot(): string {
  return JSON.stringify(doc.project);
}

/** Call before a change that should be undoable. Continuous edits (sliders, drags) call it once at the start. */
export function beginChange() {
  history.past.push(snapshot());
  if (history.past.length > MAX_HISTORY) history.past.shift();
  history.future = [];
  doc.dirty = true;
}

/** Runs an undoable change. */
export function mutate(change: () => void) {
  beginChange();
  change();
  pruneSelection();
}

export function undo(): boolean {
  const previous = history.past.pop();
  if (previous === undefined) return false;
  history.future.push(snapshot());
  doc.project = JSON.parse(previous);
  doc.dirty = true;
  pruneSelection();
  return true;
}

export function redo(): boolean {
  const next = history.future.pop();
  if (next === undefined) return false;
  history.past.push(snapshot());
  doc.project = JSON.parse(next);
  doc.dirty = true;
  pruneSelection();
  return true;
}

/** Replaces the whole project (open, new, close). Clears history and the dirty flag. */
export function resetProject(project: Project, path: string | null) {
  doc.project = project;
  doc.path = path;
  doc.dirty = false;
  doc.selectedTrack = null;
  doc.selectedClips = [];
  doc.activeClipId = null;
  doc.selectedNote = null;
  doc.selectedNotes = [];
  doc.playhead = 0;
  history.past = [];
  history.future = [];
}

export function markSaved(path: string) {
  doc.path = path;
  doc.dirty = false;
}

function pruneSelection() {
  const clipIds = new Set(allClips().map((clip) => clip.id));
  doc.selectedClips = doc.selectedClips.filter((id) => clipIds.has(id));
  if (doc.selectedTrack && !doc.project.tracks.some((track) => track.id === doc.selectedTrack)) {
    doc.selectedTrack = null;
  }
}

export function allClips(): Clip[] {
  return doc.project.tracks.flatMap((track) => track.clips);
}

export function trackOf(clipId: string): Track | undefined {
  return doc.project.tracks.find((track) => track.clips.some((clip) => clip.id === clipId));
}

export function selectedTrackObject(): Track | undefined {
  return doc.project.tracks.find((track) => track.id === doc.selectedTrack);
}

export function timelineEnd(): number {
  return allClips().reduce((end, clip) => Math.max(end, clip.start + clipDuration(clip)), 0);
}

export function trackEnd(track: Track): number {
  return track.clips.reduce((end, clip) => Math.max(end, clip.start + clipDuration(clip)), 0);
}

/** Plain copy of reactive state. structuredClone cannot clone Vue proxies. */
export function plain<T>(value: T): T {
  return JSON.parse(JSON.stringify(value));
}

export function newId(): string {
  return crypto.randomUUID();
}

export function createTrack(type: TrackType, name: string, voiceId?: string): Track {
  return {
    id: newId(),
    type,
    name,
    voiceId,
    color: pickDefaultColor(doc.project.tracks.map((item) => item.color)),
    height: "normal",
    volume: 1,
    pan: 0,
    muted: false,
    solo: false,
    clips: [],
  };
}

export function addTrack(type: TrackType, name: string, voiceId?: string): string {
  const track = createTrack(type, name, voiceId);
  mutate(() => doc.project.tracks.push(track));
  doc.selectedTrack = track.id;
  return track.id;
}

export function renameTrack(id: string, name: string) {
  mutate(() => {
    const track = doc.project.tracks.find((item) => item.id === id);
    if (track) track.name = name;
  });
}

export function setTrackColor(id: string, color: string) {
  if (!isHexColor(color)) return;
  mutate(() => {
    const track = doc.project.tracks.find((item) => item.id === id);
    if (track) track.color = color.toUpperCase();
  });
}

export function setTrackHeight(id: string, height: TrackHeight) {
  mutate(() => {
    const track = doc.project.tracks.find((item) => item.id === id);
    if (track) track.height = height;
  });
}

export function setTrackVoice(id: string, voiceId: string) {
  mutate(() => {
    const track = doc.project.tracks.find((item) => item.id === id);
    if (track) track.voiceId = voiceId;
  });
}

export function toggleTrackFlag(id: string, key: "muted" | "solo") {
  mutate(() => {
    const track = doc.project.tracks.find((item) => item.id === id);
    if (track) track[key] = !track[key];
  });
}

/** Turns off Solo on every track. */
export function clearSolo() {
  mutate(() => {
    for (const track of doc.project.tracks) track.solo = false;
  });
}

/** Removes every clip from one track but keeps the track itself. */
export function clearTrack(id: string) {
  mutate(() => {
    const track = doc.project.tracks.find((item) => item.id === id);
    if (track) track.clips = [];
  });
}

export function deleteTrack(id: string) {
  mutate(() => {
    doc.project.tracks = doc.project.tracks.filter((track) => track.id !== id);
  });
}

export function duplicateTrack(id: string) {
  const index = doc.project.tracks.findIndex((track) => track.id === id);
  if (index < 0) return;
  const source = doc.project.tracks[index];
  const copy: Track = {
    ...plain(source),
    id: newId(),
    name: `${source.name} copy`,
    clips: source.clips.map((clip) => ({ ...plain(clip), id: newId() })),
  };
  if (copy.effects?.version === 1) {
    for (const effect of copy.effects.chain) effect.id = newId();
  }
  mutate(() => doc.project.tracks.splice(index + 1, 0, copy));
  doc.selectedTrack = copy.id;
}

export function moveTrack(id: string, direction: -1 | 1) {
  const index = doc.project.tracks.findIndex((track) => track.id === id);
  const target = index + direction;
  if (index < 0 || target < 0 || target >= doc.project.tracks.length) return;
  mutate(() => {
    const [track] = doc.project.tracks.splice(index, 1);
    doc.project.tracks.splice(target, 0, track);
  });
}

/** Moves a track so that it ends up at `index` in the final order (0 = first). */
export function moveTrackTo(id: string, index: number) {
  const from = doc.project.tracks.findIndex((track) => track.id === id);
  const to = Math.max(0, Math.min(doc.project.tracks.length - 1, index));
  if (from < 0 || from === to) return;
  mutate(() => {
    const [track] = doc.project.tracks.splice(from, 1);
    doc.project.tracks.splice(to, 0, track);
  });
}

export function clipDuration(clip: Pick<Clip, "duration" | "notes">): number {
  const secondsPerBeat = 60 / (doc.project.tempo || 120);
  return (clip.notes ?? []).reduce(
    (end, note) => Math.max(end, (note.start + note.duration) * secondsPerBeat), clip.duration,
  );
}

/** Fit a moving group without changing the spacing between its clips. */
export function fitClipOffset(
  pairs: { start: number; duration: number; occupied: readonly Clip[] }[],
  desired: number,
  minimum: number,
  magnet = 0,
  forward = false,
): number {
  const epsilon = 1e-8;
  const ranges = pairs.flatMap(({ start, duration, occupied }) =>
    occupied.map(clip => ({
      left: clip.start - start - duration,
      right: clip.start + clipDuration(clip) - start,
    })),
  ).sort((a, b) => a.left - b.left);
  const merged: typeof ranges = [];
  for (const range of ranges) {
    const last = merged[merged.length - 1];
    if (last && range.left < last.right - epsilon) last.right = Math.max(last.right, range.right);
    else merged.push(range);
  }
  const offset = Math.max(minimum, desired);
  for (const { left, right } of merged) {
    if (offset > left + epsilon && offset < right - epsilon) {
      return !forward && left >= minimum && offset - left <= right - offset ? left : right;
    }
  }
  let best = offset;
  let distance = magnet;
  for (const { left, right } of merged) {
    for (const edge of [left, right]) {
      if (edge >= minimum && Math.abs(edge - offset) < distance) {
        best = edge;
        distance = Math.abs(edge - offset);
      }
    }
  }
  return best;
}

/** Insert without cropping or moving clips already on the track. */
export function insertClip(track: Track, clip: Clip) {
  clip.start += fitClipOffset(
    [{ start: clip.start, duration: clipDuration(clip), occupied: track.clips }],
    0, -clip.start, 0, true,
  );
  track.clips.push(clip);
}

function moveFollowingClips(track: Track, from: number, end: number, except?: Clip) {
  const following = track.clips.filter(clip => clip !== except && clip.start >= from)
    .sort((a, b) => a.start - b.start);
  for (const clip of following) {
    if (clip.start < end - 1e-8) clip.start = end;
    end = clip.start + clipDuration(clip);
  }
}

export function setProjectTempo(tempo: number) {
  if (tempo === doc.project.tempo) return;
  mutate(() => {
    const previous = doc.project.tempo || 120;
    doc.project.tempo = tempo;
    if (tempo < previous) {
      for (const track of doc.project.tracks) moveFollowingClips(track, 0, 0);
    }
  });
}

function extendNoteClip(clip: Clip, duration: number) {
  if (duration <= clip.duration) return;
  clip.duration = duration;
  const track = doc.project.tracks.find(track => track.clips.includes(clip));
  if (track) moveFollowingClips(track, clip.start, clip.start + duration, clip);
}

export function addClip(trackId: string, clip: Omit<Clip, "id">) {
  mutate(() => {
    const track = doc.project.tracks.find((item) => item.id === trackId);
    if (track) insertClip(track, { ...clip, id: newId() });
  });
}

export function deleteSelectedClips() {
  const ids = new Set(doc.selectedClips);
  if (ids.size === 0) return;
  mutate(() => {
    for (const track of doc.project.tracks) {
      track.clips = track.clips.filter((clip) => !ids.has(clip.id));
    }
  });
  doc.selectedClips = [];
}

export function copySelectedClips() {
  const ids = new Set(doc.selectedClips);
  doc.clipboard = allClips()
    .filter((clip) => ids.has(clip.id))
    .map((clip) => plain(clip));
}

export function cutSelectedClips() {
  copySelectedClips();
  deleteSelectedClips();
}

/**
 * Pastes clipboard clips. The target is `trackId`, else the selected track, else the first track.
 * The first pasted clip starts at `time`, or at the playhead when no time is given.
 */
export function pasteClips(options: { time?: number; trackId?: string } = {}): number {
  if (doc.clipboard.length === 0) return 0;
  const target =
    doc.project.tracks.find((track) => track.id === options.trackId) ??
    selectedTrackObject() ??
    doc.project.tracks[0];
  if (!target || !acceptsClips(target.type)) return 0;
  const origin = options.time ?? doc.playhead;
  const first = Math.min(...doc.clipboard.map((clip) => clip.start));
  const created = doc.clipboard.map((clip) => ({
    ...plain(clip),
    id: newId(),
    start: origin + (clip.start - first),
  }));
  mutate(() => {
    for (const clip of created.sort((a, b) => a.start - b.start)) insertClip(target, clip);
  });
  doc.selectedTrack = target.id;
  doc.selectedClips = created.map((clip) => clip.id);
  return created.length;
}

/** Duplicates the selected clips right after each original on the same track. */
export function duplicateSelectedClips() {
  const ids = new Set(doc.selectedClips);
  if (ids.size === 0) return;
  const created: string[] = [];
  mutate(() => {
    for (const track of doc.project.tracks) {
      for (const clip of [...track.clips]) {
        if (!ids.has(clip.id)) continue;
        const copy = { ...plain(clip), id: newId(), start: clip.start + clipDuration(clip) };
        insertClip(track, copy);
        created.push(copy.id);
      }
    }
  });
  doc.selectedClips = created;
}

export function selectAllClips() {
  doc.selectedClips = allClips().map((clip) => clip.id);
}

export function serializeProject(): string {
  return JSON.stringify(doc.project, null, 2);
}

/** Validates the shape of a loaded project file. Throws with a readable message when it is not a project. */
export function addMarker(time: number, name = "Marker", color = "#F2CD65"): string {
  const id = newId();
  mutate(() => {
    doc.project.markers = doc.project.markers ?? [];
    doc.project.markers.push({ id, name: name.trim() || "Marker", time: Math.max(0, time), color });
    doc.project.markers.sort((a, b) => a.time - b.time);
  });
  return id;
}

export function renameMarker(id: string, name: string) {
  mutate(() => {
    const marker = doc.project.markers?.find((m) => m.id === id);
    if (marker) marker.name = name.trim() || marker.name;
  });
}

export function deleteMarker(id: string) {
  mutate(() => {
    if (!doc.project.markers) return;
    doc.project.markers = doc.project.markers.filter((m) => m.id !== id);
  });
}

export function setSelectedNotes(ids: string[]) {
  doc.selectedNotes = Array.from(new Set(ids));
  doc.selectedNote = doc.selectedNotes[0] ?? null;
}

export function toggleNoteSelection(id: string) {
  if (doc.selectedNotes.includes(id)) {
    setSelectedNotes(doc.selectedNotes.filter((n) => n !== id));
  } else {
    setSelectedNotes([...doc.selectedNotes, id]);
  }
}

export function deleteNotesFromActiveClip(noteIds: string[]) {
  const ids = new Set(noteIds);
  if (ids.size === 0) return;
  const clip = getActiveClip();
  if (!clip || !clip.notes) return;
  mutate(() => {
    clip.notes = clip.notes!.filter((n) => !ids.has(n.id));
    setSelectedNotes(doc.selectedNotes.filter((id) => !ids.has(id)));
  });
}

export function parseProject(text: string): Project {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    throw new Error("The file is not valid JSON");
  }
  if (typeof value !== "object" || value === null) throw new Error("The file does not contain a project");
  const project = value as Partial<Omit<Project, "version">> & { version?: number };
  if (project.version !== 1 && project.version !== 2 && project.version !== 3) {
    throw new Error(`Unsupported project version: ${String(project.version)}`);
  }
  const sourceVersion = project.version;
  if (sourceVersion === 1 && project.sampleRate === undefined) project.sampleRate = 22050;
  if (typeof project.sampleRate !== "number" || !Number.isInteger(project.sampleRate) ||
      project.sampleRate < 8000 || project.sampleRate > 192000) throw new Error("Invalid project sample rate");
  if (typeof project.name !== "string" || !Array.isArray(project.tracks)) {
    throw new Error("The project file is missing required fields");
  }
  if (typeof project.tempo !== "number" || !Number.isFinite(project.tempo) || project.tempo < 1 || project.tempo > 1000) project.tempo = 120;
  if (!Array.isArray(project.timeSignature) || project.timeSignature.length !== 2) project.timeSignature = [4, 4];
  project.markers = Array.isArray(project.markers)
    ? project.markers.filter((m): m is TimelineMarker => !!m && typeof m.id === "string" && typeof m.name === "string" && typeof m.time === "number" && Number.isFinite(m.time) && m.time >= 0)
    : [];
  if (project.masterEffects !== undefined) project.masterEffects = parseEffects(project.masterEffects);
  if (project.effectPresets !== undefined) project.effectPresets = parseEffectPresets(project.effectPresets);
  for (const [index, track] of project.tracks.entries()) {
    if (!track || typeof track.id !== "string" || !Array.isArray(track.clips)) {
      throw new Error("The project contains an invalid track");
    }
    const stored = track as Track & { eq?: { version?: unknown; enabled?: unknown; frequency?: number; gainDb?: number } };
    if (track.effects !== undefined) track.effects = parseEffects(track.effects);
    if (!track.effects && stored.eq?.version === 1) {
      const eq = newEffect("eq", { bell2_hz: stored.eq.frequency ?? 1000, bell2_db: stored.eq.gainDb ?? 0 });
      eq.enabled = stored.eq.enabled !== false;
      track.effects = { ...emptyChain(), chain: [eq] };
      delete stored.eq;
    }
    track.muted = track.muted === true;
    track.solo = track.solo === true;
    track.height = track.height === "compact" || track.height === "large" ? track.height : "normal";
    if (!isHexColor(track.color)) track.color = TRACK_PALETTE[index % TRACK_PALETTE.length];
    if (Array.isArray(track.automationPoints)) {
      track.automationPoints = track.automationPoints.filter(
        (p) => !!p && typeof p.time === "number" && Number.isFinite(p.time) && p.time >= 0 && typeof p.value === "number" && Number.isFinite(p.value),
      );
    }
    for (const clip of track.clips) {
      clip.path = typeof clip.path === "string" ? clip.path : "";
      if (typeof clip.start !== "number" || typeof clip.duration !== "number") {
        throw new Error("The project contains an invalid clip");
      }
      clip.notes = Array.isArray(clip.notes) ? clip.notes : [];
      for (const note of clip.notes) {
        if (!note || typeof note !== "object") throw new Error("Invalid project note");
        if (sourceVersion === 1 && note.velocity === undefined) note.velocity = 1;
        if (!Number.isFinite(note.velocity) || note.velocity < 0 || note.velocity > 1) {
          throw new Error("Note velocity must be between 0 and 1");
        }
      }
    }
  }
  project.version = 3;
  return project as Project;
}

export function getActiveClip(): Clip | undefined {
  if (doc.activeClipId) {
    const found = allClips().find((clip) => clip.id === doc.activeClipId);
    if (found) return found;
  }
  if (doc.selectedClips.length > 0) {
    const found = allClips().find((clip) => clip.id === doc.selectedClips[0]);
    if (found) return found;
  }
  // Fall back to first clip of selected track, or first clip in project
  const track = selectedTrackObject();
  if (track && track.clips.length > 0) return track.clips[0];
  const all = allClips();
  return all.length > 0 ? all[0] : undefined;
}

export function addNoteToActiveClip(note: Omit<Note, "id">): Note | null {
  let clip = getActiveClip();
  if (!clip) {
    // If no clip exists, automatically create a clip on the selected track or first voice track!
    const track = selectedTrackObject() ?? doc.project.tracks[0];
    if (!track) return null;
    const newClip: Clip = {
      id: newId(),
      name: "Part 1",
      path: "",
      start: 0,
      duration: 16 * 60 / (doc.project.tempo || 120),
      notes: [],
    };
    mutate(() => {
      insertClip(track, newClip);
      doc.activeClipId = newClip.id;
      doc.selectedClips = [newClip.id];
    });
    clip = newClip;
  }
  const created: Note = { ...note, id: newId() };
  mutate(() => {
    clip!.notes = clip!.notes || [];
    clip!.notes.push(created);
    // ensure clip duration spans at least past this note
    const endSec = (note.start + note.duration) * 60 / (doc.project.tempo || 120);
    extendNoteClip(clip!, endSec);
  });
  doc.selectedNote = created.id;
  return created;
}

export function updateNoteInActiveClip(noteId: string, updates: Partial<Note>) {
  const clip = getActiveClip();
  if (!clip || !clip.notes) return;
  const index = clip.notes.findIndex((n) => n.id === noteId);
  if (index === -1) return;
  mutate(() => {
    Object.assign(clip.notes![index], updates);
    const endSec = (clip.notes![index].start + clip.notes![index].duration) * 60 / (doc.project.tempo || 120);
    extendNoteClip(clip, endSec);
  });
}

export function deleteNoteFromActiveClip(noteId: string) {
  const clip = getActiveClip();
  if (!clip || !clip.notes) return;
  mutate(() => {
    clip.notes = clip.notes!.filter((n) => n.id !== noteId);
    setSelectedNotes(doc.selectedNotes.filter((id) => id !== noteId));
    if (doc.selectedNote === noteId) doc.selectedNote = null;
  });
}
