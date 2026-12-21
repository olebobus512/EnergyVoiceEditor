<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { doc, mutate, newId } from "../project";
import { t } from "../i18n";
import {
  defaultSingingParameters,
  demoScore,
  hasCustomParameters,
  type LyricCheckItem,
  type SingingDiagnostics,
  type SingingInstallProgress,
  type SingingModelInfo,
  type SingingParameters,
  type SingingScore,
  type SingingStatus,
  type SingingTake,
  type VocalParameterId,
  type VocalParameterSpec,
} from "../singing";
import {
  distributeLyricsToNotes,
  notesToLyricLine,
  splitWordIntoSyllables,
  tokenizeLyricLine,
} from "../lyricMapper";
import M3Icon from "./M3Icon.vue";

const emit = defineEmits<{ close: [] }>();

type ViewTab = "studio" | "models" | "table";
type ScopeMode = "all" | "range";

const viewTab = ref<ViewTab>("studio");
const status = ref<SingingStatus>();
const models = ref<SingingModelInfo[]>([]);
const activeModelId = ref("diffsinger:qixuan-2.7");
const diagnostics = ref<SingingDiagnostics | null>(null);
const diagnosing = ref(false);

const score = ref<SingingScore>(demoScore());
const params = ref<SingingParameters>(defaultSingingParameters());
const lyricLine = ref(notesToLyricLine(score.value.notes));
const lyricChecks = ref<LyricCheckItem[]>([]);
const selectedNoteIdx = ref(0);
const rangeStart = ref(0);
const rangeEnd = ref(0);
const scope = ref<ScopeMode>("all");

const take = ref<SingingTake>();
const waveformPeaks = ref<[number, number][]>([]);
const playbackRatio = ref(0);
const isPreviewPlaying = ref(false);
const takeModified = ref(false);

const busy = ref(false);
const installing = ref(false);
const installProgress = ref<SingingInstallProgress | null>(null);
const message = ref("");
const details = ref("");
const invalidNote = ref(-1);
const progress = ref(0);
const stage = ref("");

const sourceTrack = ref("");
const sourceClipId = ref("");
const sourceName = ref("");
const muteSource = ref(true);

let position = doc.playhead;
let jobId = "";
let projectSnapshot = "";
let takePosition = 0;
let takeSource = "";
let disposed = false;
let unlistenProgress: UnlistenFn | undefined;
let unlistenInstall: UnlistenFn | undefined;
let player: HTMLAudioElement | undefined;
let objectUrl = "";
let playbackRevision = 0;
let playRaf = 0;
let checkTimer = 0;
let dragMidiState: { idx: number; startY: number; startMidi: number } | null = null;

// Available note clips from project
const projectNoteClips = computed(() => {
  const list: { trackId: string; trackName: string; clipId: string; clipName: string; start: number; noteCount: number }[] = [];
  for (const track of doc.project.tracks) {
    for (const clip of track.clips) {
      if (clip.notes?.length) {
        list.push({
          trackId: track.id,
          trackName: track.name,
          clipId: clip.id,
          clipName: clip.name,
          start: clip.start,
          noteCount: clip.notes.length,
        });
      }
    }
  }
  return list;
});

const activeModel = computed<SingingModelInfo>(() => {
  const found = models.value.find((m) => m.id === activeModelId.value);
  if (found) return found;
  return {
    id: "diffsinger:qixuan-2.7",
    name: "Qixuan 2.7",
    engine: "DiffSinger ONNX",
    providerId: "local-singing",
    languages: ["en"],
    sizeBytes: 473_468_237,
    installed: Boolean(status.value?.ready),
    status: status.value?.ready ? "ready" : "missing",
    license: "Qixuan Terms · OpenVPI CC BY-NC-SA 4.0",
    licenseUrl: "https://github.com/yqzhishen/qixuan-diffsinger",
    vocoderLicenseUrl: "https://openvpi.github.io/vocoders/",
    sampleRate: status.value?.sampleRate ?? 44100,
    root: status.value?.root ?? "",
    supportedParameters: [
      { id: "pitch", min: -12, max: 12, defaultValue: 0, step: 0.5, unit: "st" },
      { id: "vibrato", min: 0, max: 1, defaultValue: 0, step: 0.01, unit: "%" },
      { id: "breathiness", min: -1, max: 1, defaultValue: 0, step: 0.02, unit: "%" },
      { id: "energy", min: -1, max: 1, defaultValue: 0, step: 0.02, unit: "%" },
      { id: "gender", min: -1, max: 1, defaultValue: 0, step: 0.02, unit: "%" },
      { id: "phonemeTiming", min: 0.5, max: 2, defaultValue: 1, step: 0.02, unit: "×" },
    ],
  };
});

const modelReady = computed(() =>
  activeModel.value.providerId === "local-singing"
    ? Boolean(status.value?.ready)
    : activeModel.value.status === "ready",
);

const supportedParams = computed<VocalParameterSpec[]>(() => activeModel.value.supportedParameters ?? []);
const hasVibratoParam = computed(() => supportedParams.value.some((p) => p.id === "vibrato"));

const phaseLabel = computed(() => {
  const keys = {
    verify: "singVerify",
    phonemes: "singPhonemes",
    expression: "singExpression",
    acoustic: "singAcoustic",
    vocoder: "singVocoder",
  } as const;
  return t(keys[stage.value as keyof typeof keys] ?? "singVerify");
});

const tokenizedCount = computed(() => tokenizeLyricLine(lyricLine.value).length);
const emptyNotesCount = computed(() => score.value.notes.filter((n) => !n.lyric.trim()).length);
const extraWordsCount = computed(() => Math.max(0, tokenizedCount.value - score.value.notes.length));
const unknownWords = computed(() =>
  lyricChecks.value
    .filter((c) => !c.known && c.word.trim().length > 0)
    .map((c) => c.word.trim()),
);

const activeNotesRange = computed(() => {
  const total = score.value.notes.length;
  if (scope.value !== "range" || total === 0) return { start: 0, end: total - 1 };
  const s = Math.max(0, Math.min(total - 1, Math.min(rangeStart.value, rangeEnd.value)));
  const e = Math.max(s, Math.min(total - 1, Math.max(rangeStart.value, rangeEnd.value)));
  return { start: s, end: e };
});

const midiRange = computed(() => {
  const midis = score.value.notes.map((n) => n.midi);
  if (!midis.length) return { min: 57, max: 72 };
  const min = Math.max(36, Math.min(...midis) - 2);
  const max = Math.min(96, Math.max(...midis) + 2);
  return max - min < 9 ? { min: Math.max(36, min - 2), max: Math.min(96, max + 3) } : { min, max };
});

const pianoRows = computed(() => {
  const rows: number[] = [];
  for (let m = midiRange.value.max; m >= midiRange.value.min; m--) rows.push(m);
  return rows;
});

const totalTicks = computed(() => {
  const lastEnd = score.value.notes.reduce((acc, n) => Math.max(acc, n.startTick + n.durationTick), 3840);
  return Math.max(3840, Math.ceil(lastEnd / 960) * 960);
});

const beatsCount = computed(() => Math.max(4, Math.ceil(totalTicks.value / 960)));

// Compact waveform bars (~88 vertical bars) derived from real audio_waveform peaks
const waveformBars = computed<number[]>(() => {
  const peaks = waveformPeaks.value;
  if (!peaks.length) return [];
  const barCount = 88;
  const bars: number[] = [];
  for (let i = 0; i < barCount; i++) {
    const start = Math.floor((i * peaks.length) / barCount);
    const end = Math.max(start + 1, Math.floor(((i + 1) * peaks.length) / barCount));
    let amp = 0;
    for (let j = start; j < end && j < peaks.length; j++) {
      const pair = peaks[j]!;
      amp = Math.max(amp, Math.abs(pair[0]), Math.abs(pair[1]));
    }
    bars.push(Math.max(0.06, Math.min(1, amp)));
  }
  return bars;
});

function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
  if (bytes >= 1024 * 1024) return `${Math.round(bytes / (1024 * 1024))} MB`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${bytes} B`;
}

function isBlackKey(midi: number) {
  return [1, 3, 6, 8, 10].includes(midi % 12);
}

function noteName(midi: number) {
  return ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"][midi % 12] + String(Math.floor(midi / 12) - 1);
}

function paramLabel(id: VocalParameterId): string {
  const map: Record<VocalParameterId, Parameters<typeof t>[0]> = {
    pitch: "singParamPitch",
    vibrato: "singParamVibrato",
    breathiness: "singParamBreathiness",
    tension: "singParamTension",
    energy: "singParamEnergy",
    gender: "singParamGender",
    phonemeTiming: "singParamPhonemeTiming",
    dynamics: "singParamDynamics",
  };
  return t(map[id]);
}

function getParamValue(id: VocalParameterId): number {
  switch (id) {
    case "pitch": return params.value.pitchShift;
    case "vibrato": return params.value.vibratoDepth;
    case "breathiness": return params.value.breathiness;
    case "energy": return params.value.energy;
    case "gender": return params.value.gender;
    case "phonemeTiming": return params.value.phonemeTiming;
    default: return 0;
  }
}

function setParamValue(id: VocalParameterId, raw: number) {
  switch (id) {
    case "pitch": params.value.pitchShift = raw; break;
    case "vibrato": params.value.vibratoDepth = raw; break;
    case "breathiness": params.value.breathiness = raw; break;
    case "energy": params.value.energy = raw; break;
    case "gender": params.value.gender = raw; break;
    case "phonemeTiming": params.value.phonemeTiming = raw; break;
  }
  markDirty();
}

function formatParamValue(spec: VocalParameterSpec, value: number): string {
  if (spec.id === "pitch") return `${value > 0 ? "+" : ""}${value.toFixed(1)} st`;
  if (spec.id === "vibrato") return `${Math.round(value * 100)}%`;
  if (spec.id === "phonemeTiming") return `${value.toFixed(2)}×`;
  return `${value > 0 ? "+" : ""}${Math.round(value * 100)}%`;
}

function resetParams() {
  params.value = defaultSingingParameters();
  markDirty();
}

function stop() {
  playbackRevision++;
  cancelAnimationFrame(playRaf);
  player?.pause();
  player = undefined;
  isPreviewPlaying.value = false;
  if (objectUrl) URL.revokeObjectURL(objectUrl);
  objectUrl = "";
}

function clearTake() {
  stop();
  take.value = undefined;
  waveformPeaks.value = [];
  playbackRatio.value = 0;
  takeModified.value = false;
  message.value = "";
  details.value = "";
  invalidNote.value = -1;
}

function markDirty() {
  if (take.value) {
    clearTake();
    takeModified.value = true;
  } else {
    invalidNote.value = -1;
    message.value = "";
  }
}

function syncLineFromNotes() {
  lyricLine.value = notesToLyricLine(score.value.notes);
  scheduleLyricCheck();
}

function onLyricLineInput(event: Event) {
  const value = (event.target as HTMLInputElement).value;
  lyricLine.value = value;
  const mapped = distributeLyricsToNotes(value, score.value.notes.length);
  for (let i = 0; i < score.value.notes.length; i++) {
    score.value.notes[i]!.lyric = mapped[i] ?? "";
  }
  markDirty();
  scheduleLyricCheck();
}

function onNoteLyricInput(index: number, value: string) {
  if (!score.value.notes[index]) return;
  score.value.notes[index]!.lyric = value;
  lyricLine.value = notesToLyricLine(score.value.notes);
  markDirty();
  scheduleLyricCheck();
}

function toggleMelisma() {
  const note = score.value.notes[selectedNoteIdx.value];
  if (!note || selectedNoteIdx.value === 0) return;
  onNoteLyricInput(selectedNoteIdx.value, note.lyric.trim() === "-" ? "la" : "-");
}

function toggleBreath() {
  const note = score.value.notes[selectedNoteIdx.value];
  if (!note) return;
  onNoteLyricInput(selectedNoteIdx.value, note.lyric.trim().toUpperCase() === "[AP]" ? "la" : "[AP]");
}

function splitSelectedSyllables() {
  const idx = selectedNoteIdx.value;
  const note = score.value.notes[idx];
  if (!note) return;
  const parts = splitWordIntoSyllables(note.lyric);
  if (parts.length <= 1) return;
  for (let i = 0; i < parts.length && idx + i < score.value.notes.length; i++) {
    score.value.notes[idx + i]!.lyric = parts[i]!;
  }
  syncLineFromNotes();
  markDirty();
}

function scheduleLyricCheck() {
  window.clearTimeout(checkTimer);
  if (!status.value?.ready) {
    lyricChecks.value = [];
    return;
  }
  checkTimer = window.setTimeout(() => {
    const words = score.value.notes.map((n) => n.lyric);
    void invoke<LyricCheckItem[]>("singing_check_lyrics", { words })
      .then((res) => {
        if (!disposed) lyricChecks.value = Array.isArray(res) ? res : [];
      })
      .catch(() => {
        if (!disposed) lyricChecks.value = [];
      });
  }, 160);
}

function loadDemo() {
  clearTake();
  score.value = demoScore();
  sourceTrack.value = "";
  sourceClipId.value = "";
  sourceName.value = t("singClipDemo");
  position = doc.playhead;
  selectedNoteIdx.value = 0;
  scope.value = "all";
  syncLineFromNotes();
}

function loadClipById(clipId: string) {
  if (!clipId) {
    loadDemo();
    return;
  }
  for (const track of doc.project.tracks) {
    const clip = track.clips.find((c) => c.id === clipId && c.notes?.length);
    if (!clip?.notes) continue;
    clearTake();
    score.value = {
      ...demoScore(),
      tempo: doc.project.tempo || 120,
      notes: clip.notes
        .map((n) => ({
          startTick: Math.round(n.start * 960),
          durationTick: Math.max(60, Math.round(n.duration * 960)),
          midi: Math.max(36, Math.min(96, Math.round(n.midi))),
          lyric: n.phonemes?.trim() || n.lyric,
        }))
        .sort((a, b) => a.startTick - b.startTick),
    };
    sourceTrack.value = track.id;
    sourceClipId.value = clip.id;
    sourceName.value = `${track.name} · ${clip.name}`;
    position = clip.start;
    selectedNoteIdx.value = 0;
    rangeStart.value = 0;
    rangeEnd.value = score.value.notes.length - 1;
    scope.value = "all";
    syncLineFromNotes();
    return;
  }
}

function useSelected() {
  for (const track of doc.project.tracks) {
    const clip = track.clips.find((c) => doc.selectedClips.includes(c.id) && c.notes?.length);
    if (clip) {
      loadClipById(clip.id);
      return;
    }
  }
  message.value = t("singSelectClip");
}

function addNote() {
  const last = score.value.notes[score.value.notes.length - 1];
  score.value.notes.push({
    startTick: last ? last.startTick + last.durationTick : 0,
    durationTick: 960,
    midi: last?.midi ?? 60,
    lyric: "",
  });
  selectedNoteIdx.value = score.value.notes.length - 1;
  syncLineFromNotes();
  clearTake();
}

function removeLastNote() {
  if (score.value.notes.length <= 1) return;
  score.value.notes.pop();
  selectedNoteIdx.value = Math.min(selectedNoteIdx.value, score.value.notes.length - 1);
  syncLineFromNotes();
  clearTake();
}

function selectNoteBar(idx: number, event: PointerEvent) {
  if (event.shiftKey) {
    rangeStart.value = Math.min(selectedNoteIdx.value, idx);
    rangeEnd.value = Math.max(selectedNoteIdx.value, idx);
    scope.value = "range";
  } else {
    selectedNoteIdx.value = idx;
    const note = score.value.notes[idx];
    if (note) {
      dragMidiState = { idx, startY: event.clientY, startMidi: note.midi };
      window.addEventListener("pointermove", onNoteDragMove);
      window.addEventListener("pointerup", onNoteDragEnd);
    }
  }
}

function onNoteDragMove(event: PointerEvent) {
  if (!dragMidiState) return;
  const note = score.value.notes[dragMidiState.idx];
  if (!note) return;
  const deltaSemitones = Math.round((dragMidiState.startY - event.clientY) / 14);
  const next = Math.max(36, Math.min(96, dragMidiState.startMidi + deltaSemitones));
  if (next !== note.midi) {
    note.midi = next;
    markDirty();
  }
}

function onNoteDragEnd() {
  dragMidiState = null;
  window.removeEventListener("pointermove", onNoteDragMove);
  window.removeEventListener("pointerup", onNoteDragEnd);
}

function noteCheck(idx: number): LyricCheckItem | undefined {
  return lyricChecks.value[idx];
}

async function refresh() {
  try {
    const [st, list] = await Promise.all([
      invoke<SingingStatus>("singing_status"),
      invoke<SingingModelInfo[]>("singing_list_models").catch(() => [] as SingingModelInfo[]),
    ]);
    if (disposed) return;
    status.value = st;
    if (Array.isArray(list) && list.length) {
      models.value = list;
      if (!models.value.some((m) => m.id === activeModelId.value)) {
        activeModelId.value = models.value[0]!.id;
      }
    }
    scheduleLyricCheck();
  } catch (e) {
    if (!disposed) message.value = String(e);
  }
}

async function terms(url: string) {
  if (!url) return;
  try {
    await openUrl(url);
  } catch (e) {
    message.value = String(e);
  }
}

async function installVoice() {
  installing.value = true;
  installProgress.value = { stage: "download", progress: 0, message: t("installingSinger") };
  message.value = "";
  details.value = "";
  try {
    status.value = await invoke<SingingStatus>("singing_install");
    await refresh();
  } catch (error) {
    message.value = t("installSingerError");
    details.value = String(error);
  } finally {
    installing.value = false;
    installProgress.value = null;
  }
}

async function updateVoice() {
  installing.value = true;
  installProgress.value = { stage: "verify", progress: 0, message: t("singModelUpdate") };
  message.value = "";
  details.value = "";
  try {
    status.value = await invoke<SingingStatus>("singing_update");
    await refresh();
  } catch (error) {
    message.value = String(error);
  } finally {
    installing.value = false;
    installProgress.value = null;
  }
}

async function uninstallVoice() {
  if (!window.confirm(t("singConfirmUninstall"))) return;
  installing.value = true;
  message.value = "";
  try {
    status.value = await invoke<SingingStatus>("singing_uninstall");
    await refresh();
    diagnostics.value = null;
  } catch (e) {
    message.value = String(e);
  } finally {
    installing.value = false;
  }
}

async function runDiagnose() {
  diagnosing.value = true;
  try {
    diagnostics.value = await invoke<SingingDiagnostics>("singing_diagnose");
  } catch (e) {
    message.value = String(e);
  } finally {
    diagnosing.value = false;
  }
}

async function clearRenderCache() {
  try {
    const res = await invoke<{ removedFiles: number; freedBytes: number }>("singing_clear_cache");
    message.value = t("singCacheCleared", res.removedFiles, formatBytes(res.freedBytes));
    if (diagnostics.value) await runDiagnose();
  } catch (e) {
    message.value = String(e);
  }
}

async function configure() {
  try {
    const path = await open({ directory: true, multiple: false });
    if (typeof path === "string") {
      status.value = await invoke<SingingStatus>("singing_configure", { path });
      await refresh();
    }
  } catch (e) {
    message.value = String(e);
  }
}

function buildRenderPayload(): { payload: SingingScore; offsetSec: number; usedNotes: SingingScore["notes"] } {
  const { start, end } = activeNotesRange.value;
  const rawNotes = scope.value === "range" ? score.value.notes.slice(start, end + 1) : score.value.notes;
  const baseTick = rawNotes[0]?.startTick ?? 0;
  const offsetTicks = scope.value === "range" ? baseTick : 0;
  const offsetSec = (offsetTicks * 60) / (960 * (score.value.tempo || 120));
  const usedNotes = rawNotes.map((n) => ({
    startTick: n.startTick - offsetTicks,
    durationTick: n.durationTick,
    midi: n.midi,
    lyric: n.lyric,
  }));
  const payload: SingingScore = {
    apiVersion: 1,
    language: "en",
    tempo: score.value.tempo,
    quality: score.value.quality,
    seed: score.value.seed,
    notes: usedNotes,
  };
  if (hasCustomParameters(params.value)) {
    payload.parameters = { ...params.value };
  }
  return { payload, offsetSec, usedNotes };
}

async function render() {
  clearTake();
  const { start, end } = activeNotesRange.value;
  const targetNotes = scope.value === "range" ? score.value.notes.slice(start, end + 1) : score.value.notes;
  const blankLocal = targetNotes.findIndex((note) => !note.lyric.trim());
  if (blankLocal >= 0) {
    const globalIdx = scope.value === "range" ? start + blankLocal : blankLocal;
    invalidNote.value = globalIdx;
    message.value = t("emptyWord", globalIdx + 1);
    return;
  }
  if (
    targetNotes.length > 128 ||
    targetNotes.some(
      (n, i) =>
        (i > 0 && n.startTick < targetNotes[i - 1]!.startTick + targetNotes[i - 1]!.durationTick) ||
        ((n.startTick - (scope.value === "range" ? targetNotes[0]!.startTick : 0) + n.durationTick) * 60) /
          (960 * score.value.tempo) >
          30,
    )
  ) {
    message.value = t("phraseLimit");
    return;
  }
  const { payload, offsetSec } = buildRenderPayload();
  busy.value = true;
  progress.value = 0;
  stage.value = "verify";
  jobId = crypto.randomUUID();
  projectSnapshot = JSON.stringify(doc.project);
  takePosition = position + offsetSec;
  takeSource = sourceTrack.value;
  try {
    const result = await invoke<SingingTake>("singing_render", {
      score: JSON.parse(JSON.stringify(payload)),
      jobId,
    });
    if (!disposed) {
      take.value = result;
      busy.value = false;
      takeModified.value = false;
      void invoke<{ durationSec: number; peaks: [number, number][] }>("audio_waveform", { path: result.path })
        .then((wf) => {
          if (!disposed && wf?.peaks) waveformPeaks.value = wf.peaks;
        })
        .catch(() => {
          waveformPeaks.value = [];
        });
    }
  } catch (e) {
    if (!disposed) {
      const raw = String(e);
      const word = raw.match(/UNKNOWN_WORD: '(.+?)'\. Use explicit/);
      const location = raw.match(/NOTE (\d+):/);
      if (location) {
        invalidNote.value = (scope.value === "range" ? start : 0) + Number(location[1]) - 1;
      } else if (word) {
        invalidNote.value = score.value.notes.findIndex((n) => n.lyric === word[1]);
      }
      message.value = word ? t("wordMissing", word[1]) : t(raw === "CANCELLED" ? "singCancelled" : "renderError");
      details.value = raw === "CANCELLED" ? "" : raw;
    }
  } finally {
    busy.value = false;
    jobId = "";
  }
}

async function cancel() {
  if (jobId) {
    try {
      await invoke("singing_cancel", { jobId });
    } catch (e) {
      message.value = String(e);
    }
  }
}

function tickPreviewPlayhead() {
  if (!player || player.paused) return;
  const dur = player.duration || take.value?.durationSec || 1;
  playbackRatio.value = Math.max(0, Math.min(1, player.currentTime / dur));
  playRaf = requestAnimationFrame(tickPreviewPlayhead);
}

async function play() {
  if (!take.value) return;
  if (isPreviewPlaying.value) {
    stop();
    return;
  }
  stop();
  const revision = playbackRevision;
  try {
    const data = await invoke<ArrayBuffer>("read_audio", { path: take.value.path });
    if (disposed || revision !== playbackRevision) return;
    objectUrl = URL.createObjectURL(new Blob([data], { type: "audio/wav" }));
    player = new Audio(objectUrl);
    player.volume = doc.masterVolume;
    player.onended = () => {
      if (revision === playbackRevision) {
        isPreviewPlaying.value = false;
        playbackRatio.value = 0;
        cancelAnimationFrame(playRaf);
      }
    };
    await player.play();
    isPreviewPlaying.value = true;
    playRaf = requestAnimationFrame(tickPreviewPlayhead);
  } catch (e) {
    message.value = String(e);
  }
}

function seekWaveform(event: MouseEvent) {
  if (!take.value) return;
  const el = event.currentTarget as HTMLElement;
  const rect = el.getBoundingClientRect();
  const ratio = Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width));
  playbackRatio.value = ratio;
  if (player && player.duration) {
    player.currentTime = ratio * player.duration;
  }
}

function apply() {
  if (!take.value) return;
  if (JSON.stringify(doc.project) !== projectSnapshot) {
    message.value = t("singProjectChanged");
    return;
  }
  const audio = take.value;
  const { start, end } = activeNotesRange.value;
  const usedNotes = scope.value === "range" ? score.value.notes.slice(start, end + 1) : score.value.notes;
  mutate(() => {
    const trackId = newId();
    const clipId = newId();
    const source = doc.project.tracks.find((track) => track.id === takeSource);
    if (source && muteSource.value) source.muted = true;
    doc.project.tracks.push({
      id: trackId,
      type: "voice",
      name: `${activeModel.value.name} · ${activeModel.value.engine}`,
      voiceId: activeModel.value.id,
      color: "#D4C185",
      height: "normal",
      volume: 0.85,
      pan: 0,
      muted: false,
      solo: source?.solo ?? false,
      clips: [
        {
          id: clipId,
          name: usedNotes.map((n) => n.lyric).join(" ").slice(0, 64),
          start: takePosition,
          duration: audio.durationSec,
          path: audio.path,
          text: audio.attribution,
        },
      ],
    });
    doc.selectedTrack = trackId;
    doc.selectedClips = [clipId];
  });
  clearTake();
  message.value = t("singAdded");
}

watch(viewTab, (tab) => {
  if (tab === "models" && !diagnostics.value) {
    void runDiagnose();
  }
});

onMounted(async () => {
  if (
    doc.project.tracks.some((track) =>
      track.clips.some((c) => doc.selectedClips.includes(c.id) && c.notes?.length),
    )
  ) {
    useSelected();
  } else {
    sourceName.value = t("singClipDemo");
  }
  unlistenProgress = await listen<{ jobId: string; progress: number; stage: string }>(
    "singing-progress",
    (e) => {
      if (e.payload.jobId === jobId) {
        progress.value = e.payload.progress;
        stage.value = e.payload.stage;
      }
    },
  );
  unlistenInstall = await listen<SingingInstallProgress>("singing-install-progress", (e) => {
    installProgress.value = e.payload;
  });
  if (disposed) {
    unlistenProgress();
    unlistenInstall();
    return;
  }
  await refresh();
});

onUnmounted(() => {
  disposed = true;
  window.clearTimeout(checkTimer);
  onNoteDragEnd();
  void cancel();
  unlistenProgress?.();
  unlistenInstall?.();
  stop();
});
</script>

<template>
  <div class="overlay" @keydown.stop>
    <section class="studio-shell" role="dialog" aria-modal="true" :aria-label="t('singTitle')">
      <!-- Top Studio Header -->
      <header class="studio-header">
        <div class="header-brand">
          <span class="brand-icon"><M3Icon name="mic" :size="17" /></span>
          <h2>{{ t("singTitle") }}</h2>
        </div>

        <nav class="m3e-group view-tabs">
          <button :class="{ active: viewTab === 'studio' }" @click="viewTab = 'studio'">
            <M3Icon name="waveform" :size="13" />
            <span>{{ t("singTabStudio") }}</span>
          </button>
          <button :class="{ active: viewTab === 'models' }" @click="viewTab = 'models'">
            <M3Icon name="cpu" :size="13" />
            <span>{{ t("singTabModels") }}</span>
          </button>
          <button :class="{ active: viewTab === 'table' }" @click="viewTab = 'table'">
            <M3Icon name="table" :size="13" />
            <span>{{ t("singTabTable") }}</span>
          </button>
        </nav>

        <button class="pill-btn ghost close-btn" :disabled="busy || installing" @click="emit('close')">
          {{ t("close") }}
        </button>
      </header>

      <!-- Main Studio Workspace (3-area layout) -->
      <div class="studio-body">
        <!-- LEFT PANEL: Engine, Model & Real Parameters -->
        <aside class="sidebar">
          <div class="side-section">
            <div class="section-label">{{ t("singSectionEngine") }}</div>
            <div class="engine-card">
              <div class="engine-card-top">
                <select
                  v-if="models.length > 1"
                  v-model="activeModelId"
                  class="model-select"
                  :disabled="busy || installing"
                  :aria-label="t('singSectionEngine')"
                >
                  <option v-for="m in models" :key="m.id" :value="m.id">{{ m.name }}</option>
                </select>
                <strong v-else>{{ activeModel.name }}</strong>
                <span class="status-dot" :class="{ ok: modelReady }"></span>
              </div>
              <div class="engine-meta">
                {{ activeModel.engine }} · {{ activeModel.languages.join(", ").toUpperCase() }}
              </div>
              <div class="engine-status-text" :class="{ ok: modelReady, warn: !modelReady }">
                {{
                  activeModel.status === "unsupported"
                    ? t("singModelStatusUnsupported")
                    : modelReady
                      ? t("singReady")
                      : t("singMissing")
                }}
              </div>
              <p v-if="activeModel.unsupportedReason" class="unsupported-note">
                {{ activeModel.unsupportedReason }}
              </p>
            </div>

            <button
              v-if="activeModel.providerId === 'local-singing' && !modelReady"
              class="install-btn m3e-btn"
              :disabled="installing"
              :aria-label="t('installSinger')"
              @click="installVoice"
            >
              <M3Icon name="download" :size="15" />
              <span>{{
                installing
                  ? t("installingSinger")
                  : t("singInstallSizeBtn", formatBytes(activeModel.sizeBytes))
              }}</span>
            </button>

            <div v-if="installing && installProgress" class="install-progress">
              <progress :value="installProgress.progress" max="1"></progress>
              <span>{{ Math.round(installProgress.progress * 100) }}% · {{ installProgress.message }}</span>
            </div>

            <!-- Quality segmented toggle -->
            <div v-if="modelReady" class="m3e-group quality-group">
              <button
                :class="{ active: score.quality === 'draft' }"
                :disabled="busy"
                @click="score.quality = 'draft'; markDirty()"
              >
                {{ t("singDraft") }}
              </button>
              <button
                :class="{ active: score.quality === 'final' }"
                :disabled="busy"
                @click="score.quality = 'final'; markDirty()"
              >
                {{ t("singFinal") }}
              </button>
            </div>
          </div>

          <div class="side-divider"></div>

          <!-- Real Engine-Supported Vocal Parameters ONLY -->
          <div class="side-section params-section">
            <div class="section-label-row">
              <span class="section-label">{{ t("singSectionParams") }}</span>
              <button
                v-if="hasCustomParameters(params)"
                class="mini-link"
                :disabled="busy"
                @click="resetParams"
              >
                <M3Icon name="reset" :size="11" />
                <span>{{ t("singParamsReset") }}</span>
              </button>
            </div>

            <div v-if="supportedParams.length" class="param-list">
              <label v-for="spec in supportedParams" :key="spec.id" class="param-control">
                <div class="param-top">
                  <span>{{ paramLabel(spec.id) }}</span>
                  <span class="param-val">{{ formatParamValue(spec, getParamValue(spec.id)) }}</span>
                </div>
                <input
                  type="range"
                  :min="spec.min"
                  :max="spec.max"
                  :step="spec.step"
                  :value="getParamValue(spec.id)"
                  :disabled="busy"
                  :title="t('doubleClickReset')"
                  :aria-label="paramLabel(spec.id)"
                  @input="setParamValue(spec.id, Number(($event.target as HTMLInputElement).value))"
                  @dblclick="setParamValue(spec.id, spec.defaultValue)"
                />
              </label>

              <label v-if="hasVibratoParam && params.vibratoDepth > 0.01" class="param-control sub-param">
                <div class="param-top">
                  <span>{{ t("singParamVibratoRate") }}</span>
                  <span class="param-val">{{ params.vibratoRate.toFixed(1) }} Hz</span>
                </div>
                <input
                  v-model.number="params.vibratoRate"
                  type="range"
                  min="3.0"
                  max="8.5"
                  step="0.1"
                  :disabled="busy"
                  @input="markDirty"
                />
              </label>
            </div>
            <p v-else class="params-empty">{{ t("singParamsNone") }}</p>
          </div>

          <div class="sidebar-foot">
            <button class="engine-settings-btn" :disabled="busy" @click="viewTab = 'models'">
              <M3Icon name="settings" :size="14" />
              <span>{{ t("singEngineSettings") }}</span>
            </button>
          </div>
        </aside>

        <!-- RIGHT MAIN AREA -->
        <main class="main-area">
          <!-- TAB 1: STUDIO -->
          <template v-if="viewTab === 'studio'">
            <!-- Selected Clip + Interactive Vocal Piano Roll Card -->
            <section class="card clip-card">
              <div class="card-head">
                <div class="card-title-group">
                  <span class="section-label">{{ t("singSelectedClip") }}</span>
                  <select
                    class="clip-select"
                    :value="sourceClipId"
                    :disabled="busy"
                    @change="loadClipById(($event.target as HTMLSelectElement).value)"
                  >
                    <option value="">{{ t("singClipDemo") }}</option>
                    <option v-for="c in projectNoteClips" :key="c.clipId" :value="c.clipId">
                      {{ c.trackName }} · {{ c.clipName }} ({{ c.noteCount }})
                    </option>
                  </select>
                </div>

                <div class="clip-controls">
                  <label class="tempo-chip">
                    <input
                      v-model.number="score.tempo"
                      type="number"
                      min="30"
                      max="300"
                      :disabled="busy"
                      :aria-label="t('singTempo')"
                      @input="markDirty"
                    />
                    <span>BPM</span>
                  </label>
                  <div class="m3e-group scope-group">
                    <button :class="{ active: scope === 'all' }" :disabled="busy" @click="scope = 'all'">
                      {{ t("singScopeAll") }}
                    </button>
                    <button
                      :class="{ active: scope === 'range' }"
                      :disabled="busy || score.notes.length < 2"
                      :title="t('singRangeHint')"
                      @click="scope = 'range'"
                    >
                      {{ t("singScopeRange") }}
                    </button>
                  </div>
                  <div class="m3e-group note-ops">
                    <button :disabled="busy || score.notes.length >= 128" :title="t('newNote')" @click="addNote">
                      <M3Icon name="plus" :size="12" />
                      <span>{{ t("newNote") }}</span>
                    </button>
                    <button :disabled="busy || score.notes.length <= 1" :title="t('removeNote')" @click="removeLastNote">
                      <M3Icon name="minus" :size="12" />
                    </button>
                  </div>
                </div>
              </div>

              <!-- Vocal Piano Roll Canvas -->
              <div class="vocal-roll" :title="t('singRangeHint')">
                <div class="roll-keys">
                  <div
                    v-for="midi in pianoRows"
                    :key="midi"
                    class="roll-key"
                    :class="{ black: isBlackKey(midi), ckey: midi % 12 === 0 }"
                  >
                    <span v-if="midi % 12 === 0">{{ noteName(midi) }}</span>
                  </div>
                </div>
                <div class="roll-grid">
                  <div
                    v-for="midi in pianoRows"
                    :key="midi"
                    class="roll-row"
                    :class="{ black: isBlackKey(midi) }"
                  ></div>
                  <div
                    v-for="b in beatsCount"
                    :key="b"
                    class="beat-line"
                    :class="{ bar: (b - 1) % 4 === 0 }"
                    :style="{ left: `${((b - 1) * 960 * 100) / totalTicks}%` }"
                  ></div>

                  <div
                    v-for="(note, idx) in score.notes"
                    :key="idx"
                    class="note-bar"
                    :class="{
                      active: selectedNoteIdx === idx,
                      invalid: invalidNote === idx,
                      melisma: note.lyric.trim() === '-',
                      outRange: scope === 'range' && (idx < activeNotesRange.start || idx > activeNotesRange.end),
                    }"
                    :style="{
                      left: `${(note.startTick * 100) / totalTicks}%`,
                      width: `${Math.max(2, (note.durationTick * 100) / totalTicks)}%`,
                      top: `${((midiRange.max - note.midi) * 100) / pianoRows.length}%`,
                      height: `${100 / pianoRows.length}%`,
                    }"
                    :title="`${noteName(note.midi)} · ${note.lyric || '—'}`"
                    @pointerdown.prevent="selectNoteBar(idx, $event)"
                  >
                    <span class="bar-label">{{ note.lyric || "…" }}</span>
                  </div>

                  <div
                    v-if="isPreviewPlaying || playbackRatio > 0"
                    class="roll-playhead"
                    :style="{ left: `${playbackRatio * 100}%` }"
                  ></div>
                </div>
              </div>
            </section>

            <!-- Vocal Lyrics + Syllable-to-Note Pill Strip Card -->
            <section class="card lyrics-card">
              <div class="card-head">
                <div class="card-title-group">
                  <h3>{{ t("singVocalLyrics") }}</h3>
                  <span class="count-meta">
                    {{ t("singSyllableCount", tokenizedCount) }} · {{ t("singNoteCount", score.notes.length) }}
                  </span>
                </div>
                <div class="m3e-group note-tools">
                  <button
                    :disabled="busy || selectedNoteIdx === 0"
                    :class="{ active: score.notes[selectedNoteIdx]?.lyric.trim() === '-' }"
                    @click="toggleMelisma"
                  >{{ t("singMelismaBtn") }}</button>
                  <button
                    :disabled="busy"
                    :class="{ active: score.notes[selectedNoteIdx]?.lyric.trim().toUpperCase() === '[AP]' }"
                    @click="toggleBreath"
                  >{{ t("singBreathBtn") }}</button>
                  <button :disabled="busy" @click="splitSelectedSyllables">{{ t("singSplitSyllables") }}</button>
                </div>
              </div>

              <input
                type="text"
                class="lyric-line-input"
                :value="lyricLine"
                :disabled="busy"
                :placeholder="t('singLinePlaceholder')"
                :aria-label="t('singVocalLyrics')"
                @input="onLyricLineInput"
              />

              <!-- Per-note editable syllable pills -->
              <div class="syllable-strip">
                <div
                  v-for="(note, idx) in score.notes"
                  :key="idx"
                  class="syllable-pill"
                  :class="{
                    active: selectedNoteIdx === idx,
                    invalid: invalidNote === idx || (noteCheck(idx)?.kind === 'unknown'),
                    melisma: note.lyric.trim() === '-',
                    pause: noteCheck(idx)?.kind === 'pause',
                  }"
                  @click="selectedNoteIdx = idx"
                >
                  <input
                    type="text"
                    :value="note.lyric"
                    :disabled="busy"
                    maxlength="128"
                    :aria-invalid="invalidNote === idx"
                    :aria-label="`${t('lyricWord')} ${idx + 1}`"
                    @focus="selectedNoteIdx = idx"
                    @input="onNoteLyricInput(idx, ($event.target as HTMLInputElement).value)"
                  />
                </div>
              </div>

              <!-- Phonemes preview strip (from dictionary check or last render) -->
              <div v-if="take?.phonemes?.length" class="phoneme-strip" :aria-label="t('singPhonemes')">
                <span class="ph-label">{{ t("singPhonemeHelper") }}:</span>
                <span
                  v-for="(p, i) in take.phonemes.filter((p) => p.phoneme !== 'SP')"
                  :key="i"
                  class="ph-chip"
                  :title="`${p.startSec.toFixed(2)} s · ${p.durationSec.toFixed(2)} s`"
                >{{ p.phoneme.replace("en/", "") }}</span>
              </div>
              <div v-else-if="lyricChecks.length" class="phoneme-strip" :aria-label="t('singPhonemes')">
                <span class="ph-label">{{ t("singPhonemeHelper") }}:</span>
                <span
                  v-for="(chk, i) in lyricChecks"
                  :key="i"
                  class="ph-chip"
                  :class="{ unknown: !chk.known }"
                  @click="selectedNoteIdx = i"
                >{{ chk.known ? chk.phonemes.map((p) => p.replace("en/", "")).join(" ") : `? ${chk.word}` }}</span>
              </div>

              <!-- Sync Status Row -->
              <div class="sync-row">
                <template v-if="unknownWords.length">
                  <M3Icon name="warning" :size="14" class="sync-warn" />
                  <span class="sync-warn">{{ t("singUnknownWordsHint", unknownWords.slice(0, 4).join(", ")) }}</span>
                </template>
                <template v-else-if="emptyNotesCount > 0">
                  <M3Icon name="warning" :size="14" class="sync-warn" />
                  <span class="sync-warn">{{ t("singUnsyncedEmpty", emptyNotesCount) }}</span>
                </template>
                <template v-else-if="extraWordsCount > 0">
                  <M3Icon name="warning" :size="14" class="sync-warn" />
                  <span class="sync-warn">{{ t("singUnsyncedMoreWords", extraWordsCount) }}</span>
                </template>
                <template v-else-if="takeModified">
                  <M3Icon name="refresh" :size="14" class="sync-warn" />
                  <span class="sync-warn">{{ t("singModifiedHint") }}</span>
                </template>
                <template v-else>
                  <M3Icon name="checkCircle" :size="14" class="sync-ok" />
                  <span class="sync-ok">{{ t("singSynced") }}</span>
                </template>
              </div>
            </section>

            <!-- Bottom Waveform & Preview Deck -->
            <section class="card waveform-card">
              <button
                class="wave-play-btn m3e-btn"
                :disabled="!take"
                :title="t('speechPreview')"
                :aria-label="t('speechPreview')"
                @click="play"
              >
                <M3Icon :name="isPreviewPlaying ? 'pause' : 'play'" :size="18" />
              </button>

              <div class="wave-area" @click="seekWaveform">
                <div v-if="busy" class="job-overlay" role="status">
                  <span class="job-label">{{ phaseLabel }}</span>
                  <progress :value="progress" max="1"></progress>
                  <button class="pill-btn sm" @click.stop="cancel">{{ t("cancel") }}</button>
                </div>
                <div v-else-if="waveformBars.length" class="wave-bars">
                  <span
                    v-for="(amp, i) in waveformBars"
                    :key="i"
                    class="w-bar"
                    :class="{ played: i / waveformBars.length <= playbackRatio }"
                    :style="{ height: `${Math.round(amp * 100)}%` }"
                  ></span>
                </div>
                <div v-else-if="take" class="wave-ready">
                  <span>{{ t("singResult", take.durationSec.toFixed(2), take.elapsedSec.toFixed(1)) }}</span>
                  <span v-if="take.cacheHit" class="cache-chip">{{ t("singCache") }}</span>
                </div>
                <div v-else class="wave-empty">{{ t("singWaveformEmpty") }}</div>
              </div>

              <div v-if="take && !busy" class="wave-meta">
                <span class="take-stat">{{ t("singResult", take.durationSec.toFixed(2), take.elapsedSec.toFixed(1)) }}</span>
                <span v-if="take.cacheHit" class="cache-chip">{{ t("singCache") }}</span>
                <label v-if="sourceTrack" class="mute-check">
                  <input v-model="muteSource" type="checkbox" />
                  <span>{{ t("singMuteSource") }}</span>
                </label>
              </div>
            </section>
          </template>

          <!-- TAB 2: VOICEBANK & MODEL MANAGER -->
          <template v-else-if="viewTab === 'models'">
            <section class="card manager-card">
              <div class="card-head">
                <h3>{{ t("singModelManagerTitle") }}</h3>
                <div class="m3e-group note-tools">
                  <button :disabled="busy || installing" @click="configure">
                    <M3Icon name="folder" :size="12" />
                    <span>{{ t("singChooseRuntime") }}</span>
                  </button>
                  <button :disabled="diagnosing" @click="runDiagnose">
                    <M3Icon name="tune" :size="12" />
                    <span>{{ t("singModelDiagnose") }}</span>
                  </button>
                  <button :disabled="busy || installing" @click="refresh">
                    <M3Icon name="refresh" :size="12" />
                  </button>
                </div>
              </div>

              <div class="model-list">
                <article
                  v-for="m in models"
                  :key="m.id"
                  class="model-item"
                  :class="{ selected: activeModelId === m.id }"
                  @click="activeModelId = m.id"
                >
                  <div class="model-item-main">
                    <div class="model-title-row">
                      <strong>{{ m.name }}</strong>
                      <span class="m-chip">{{ m.engine }}</span>
                      <span class="m-chip">{{ m.languages.join(", ").toUpperCase() }}</span>
                      <span class="m-chip status" :class="{ ok: m.status === 'ready', bad: m.status === 'unsupported' }">
                        {{
                          m.status === "ready"
                            ? t("singModelStatusReady")
                            : m.status === "unsupported"
                              ? t("singModelStatusUnsupported")
                              : t("singModelStatusMissing")
                        }}
                      </span>
                    </div>
                    <p class="model-meta">
                      {{ t("singModelSize") }}: {{ formatBytes(m.sizeBytes) }} · {{ m.sampleRate }} Hz
                      <template v-if="m.license"> · {{ m.license }}</template>
                    </p>
                    <p v-if="m.unsupportedReason" class="unsupported-note">{{ m.unsupportedReason }}</p>
                    <div v-if="m.supportedParameters.length" class="param-chips">
                      <span class="param-chip-lbl">{{ t("singModelSupportedParams") }}:</span>
                      <span v-for="p in m.supportedParameters" :key="p.id" class="m-chip tiny">{{ paramLabel(p.id) }}</span>
                    </div>
                  </div>
                  <div class="model-actions" @click.stop>
                    <template v-if="m.providerId === 'local-singing'">
                      <button v-if="!m.installed" class="pill-btn primary sm" :disabled="installing" @click="installVoice">
                        {{ t("singModelInstall") }}
                      </button>
                      <template v-else>
                        <button class="pill-btn sm" :disabled="installing" @click="updateVoice">{{ t("singModelUpdate") }}</button>
                        <button class="pill-btn danger sm" :disabled="installing" @click="uninstallVoice">{{ t("singModelUninstall") }}</button>
                      </template>
                    </template>
                  </div>
                </article>
              </div>
            </section>

            <!-- Diagnostics Card -->
            <section v-if="diagnostics" class="card diag-card">
              <div class="card-head">
                <h3>{{ t("singDiagTitle") }}</h3>
                <button class="pill-btn ghost sm" :disabled="diagnostics.cacheFiles === 0" @click="clearRenderCache">
                  <M3Icon name="trash" :size="12" />
                  <span>{{ t("singClearCache") }}</span>
                </button>
              </div>
              <div class="diag-grid">
                <div class="diag-row">
                  <span>{{ t("singDiagPython") }}</span>
                  <strong :class="{ ok: diagnostics.python312Found, warn: !diagnostics.python312Found }">
                    {{ diagnostics.python312Found ? diagnostics.python312Version : "Missing" }}
                  </strong>
                </div>
                <div class="diag-row">
                  <span>{{ t("singDiagVenv") }}</span>
                  <strong :class="{ ok: diagnostics.venvExists, warn: !diagnostics.venvExists }">
                    {{ diagnostics.venvExists ? t("singModelStatusReady") : t("singModelStatusMissing") }}
                  </strong>
                </div>
                <div class="diag-row">
                  <span>{{ t("singDiagAssets") }}</span>
                  <strong :class="{ ok: diagnostics.assetsPresent === diagnostics.assetsTotal, warn: diagnostics.assetsPresent < diagnostics.assetsTotal }">
                    {{ diagnostics.assetsPresent }} / {{ diagnostics.assetsTotal }}
                  </strong>
                </div>
                <div class="diag-row">
                  <span>{{ t("singDiagCache") }}</span>
                  <strong>{{ diagnostics.cacheFiles }} · {{ formatBytes(diagnostics.cacheBytes) }}</strong>
                </div>
              </div>
              <div v-if="Object.keys(diagnostics.packages).length" class="pkg-strip">
                <span v-for="(ver, pkg) in diagnostics.packages" :key="pkg" class="m-chip" :class="{ bad: ver === 'missing' }">
                  {{ pkg }}: {{ ver }}
                </span>
              </div>
              <ul v-if="diagnostics.issues.length" class="issues-list">
                <li v-for="(issue, i) in diagnostics.issues" :key="i">{{ issue }}</li>
              </ul>
              <p v-else class="diag-ok">
                <M3Icon name="checkCircle" :size="13" />
                <span>{{ t("singNoIssues") }}</span>
              </p>
              <code class="path-code">{{ diagnostics.root }}</code>
            </section>
          </template>

          <!-- TAB 3: PRECISION TABLE (ADVANCED) -->
          <template v-else>
            <section class="card table-card">
              <div class="card-head">
                <h3>{{ t("advanced") }}</h3>
                <div class="table-opts">
                  <label>
                    <span>{{ t("singTempo") }}</span>
                    <input v-model.number="score.tempo" type="number" min="30" max="300" :disabled="busy" @input="markDirty" />
                  </label>
                  <label>
                    <span>{{ t("singSeed") }}</span>
                    <input v-model.number="score.seed" type="number" min="0" max="2147483647" :disabled="busy" @input="markDirty" />
                  </label>
                  <button class="pill-btn sm" :disabled="busy || score.notes.length >= 128" @click="addNote">{{ t("newNote") }}</button>
                  <button class="pill-btn sm" :disabled="busy || score.notes.length <= 1" @click="removeLastNote">{{ t("removeNote") }}</button>
                </div>
              </div>
              <div class="score-table-wrap">
                <table>
                  <thead>
                    <tr>
                      <th>#</th>
                      <th>{{ t("singPitch") }}</th>
                      <th>{{ t("singStart") }}</th>
                      <th>{{ t("singLength") }}</th>
                      <th>{{ t("singLyric") }}</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-for="(note, index) in score.notes" :key="index">
                      <td>{{ index + 1 }}</td>
                      <td>
                        <input
                          v-model.number="note.midi"
                          type="number"
                          min="36"
                          max="96"
                          :disabled="busy"
                          :aria-label="`${t('singPitch')} ${index + 1}`"
                          @input="markDirty"
                        />
                      </td>
                      <td>{{ (note.startTick / 960).toFixed(2) }}</td>
                      <td>{{ (note.durationTick / 960).toFixed(2) }}</td>
                      <td>
                        <input
                          :value="note.lyric"
                          :disabled="busy"
                          maxlength="128"
                          :aria-invalid="invalidNote === index"
                          :aria-label="`${t('lyricWord')} ${index + 1}`"
                          @input="onNoteLyricInput(index, ($event.target as HTMLInputElement).value)"
                        />
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </section>
          </template>

          <p v-if="message" class="status-msg" role="status">{{ message }}</p>
          <details v-if="details" class="error-details">
            <summary>{{ t("advanced") }}</summary>
            <code>{{ details }}</code>
          </details>
        </main>
      </div>

      <!-- Bottom Action Footer -->
      <footer class="studio-footer">
        <div class="footer-license">
          <span>{{ activeModel.engine }}</span>
          <template v-if="activeModel.licenseUrl">
            · <a :href="activeModel.licenseUrl" @click.prevent="terms(activeModel.licenseUrl)">{{ t("singModelLicense") }}</a>
          </template>
          <template v-if="activeModel.vocoderLicenseUrl">
            · <a :href="activeModel.vocoderLicenseUrl" @click.prevent="terms(activeModel.vocoderLicenseUrl)">OpenVPI</a>
          </template>
        </div>

        <div class="footer-actions">
          <template v-if="take">
            <button class="pill-btn" @click="play">{{ t("speechPreview") }}</button>
            <button class="pill-btn ghost" @click="stop">{{ t("stopTitle") }}</button>
            <button class="pill-btn tonal" @click="apply">{{ t("speechAdd") }}</button>
          </template>
          <button
            class="pill-btn primary synth-btn"
            :disabled="busy || !modelReady"
            @click="render"
          >
            <M3Icon name="waveform" :size="15" />
            <span>{{ t("singRender") }}</span>
          </button>
        </div>
      </footer>
    </section>
  </div>
</template>

<style scoped>
.overlay {
  position: fixed;
  inset: 0;
  z-index: 1000;
  display: grid;
  place-items: center;
  background: color-mix(in srgb, var(--background) 68%, transparent);
}

.studio-shell {
  width: min(1080px, 95vw);
  height: min(740px, 92vh);
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--m3-glass-elevated);
  backdrop-filter: blur(var(--m3-blur-dialog)) saturate(140%);
  -webkit-backdrop-filter: blur(var(--m3-blur-dialog)) saturate(140%);
  color: var(--text);
  border: 1px solid var(--m3-outline);
  border-radius: 26px;
  box-shadow: var(--m3-shadow-dialog);
}

.studio-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 18px;
  border-bottom: 1px solid var(--m3-outline-variant);
  flex: none;
}

.header-brand {
  display: flex;
  align-items: center;
  gap: 10px;
}

.brand-icon {
  width: 30px;
  height: 30px;
  display: grid;
  place-items: center;
  border-radius: 10px;
  background: var(--m3-tonal-bg);
  color: var(--accent);
}

h2 {
  margin: 0;
  font-size: 16.5px;
  font-weight: 600;
}

h3 {
  margin: 0;
  font-size: 13px;
  font-weight: 600;
}

.view-tabs > button {
  height: 30px;
  padding: 0 12px;
  gap: 6px;
  display: inline-flex;
  align-items: center;
  border: 1px solid transparent;
  background: var(--m3-surface-control);
  color: var(--m3-text-muted);
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
}

.view-tabs > button.active {
  background: var(--m3-tonal-bg);
  color: var(--m3-on-primary-container);
  border-color: color-mix(in srgb, var(--accent) 36%, transparent);
}

.studio-body {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: 264px minmax(0, 1fr);
}

/* LEFT SIDEBAR */
.sidebar {
  display: flex;
  flex-direction: column;
  padding: 14px;
  gap: 12px;
  border-right: 1px solid var(--m3-outline-variant);
  background: color-mix(in srgb, var(--background) 35%, transparent);
  overflow-y: auto;
}

.side-section {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.section-label {
  font-size: 10.5px;
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--m3-text-subtle);
}

.section-label-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.engine-card {
  padding: 12px;
  border-radius: 14px;
  background: var(--m3-surface-recessed);
  border: 1px solid var(--m3-outline-variant);
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.engine-card-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.engine-card-top strong {
  font-size: 14.5px;
  font-weight: 600;
}

.model-select {
  flex: 1;
  height: 28px;
  padding: 0 8px;
  background: var(--m3-surface-control);
  color: var(--text);
  border: 1px solid var(--m3-outline-variant);
  border-radius: 8px;
  font: inherit;
  font-size: 12.5px;
  font-weight: 600;
}

.status-dot {
  width: 8px;
  height: 8px;
  border-radius: 999px;
  background: var(--accent);
  flex: none;
}

.status-dot.ok {
  background: #66d99a;
}

.engine-meta {
  font-size: 11.5px;
  color: var(--m3-text-muted);
}

.engine-status-text {
  font-size: 11.5px;
  font-weight: 500;
  color: var(--accent);
}

.engine-status-text.ok {
  color: #66d99a;
}

.unsupported-note {
  margin: 4px 0 0;
  font-size: 11px;
  color: var(--m3-text-muted);
  line-height: 1.4;
}

.install-btn {
  width: 100%;
  height: 36px;
  border: none;
  background: color-mix(in srgb, var(--accent) 36%, #2b230c);
  color: var(--accent);
  font: inherit;
  font-size: 12.5px;
  font-weight: 600;
  cursor: pointer;
}

.install-btn:hover:not(:disabled) {
  background: var(--m3-primary);
  color: var(--m3-on-primary);
}

.install-btn:disabled {
  opacity: 0.6;
  cursor: default;
}

.install-progress {
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 11px;
  color: var(--m3-text-muted);
}

.install-progress progress {
  width: 100%;
}

.quality-group {
  display: flex;
  width: 100%;
}

.quality-group > button {
  flex: 1;
  height: 28px;
  padding: 0 6px;
  border: 1px solid transparent;
  background: var(--m3-surface-control);
  color: var(--m3-text-muted);
  font: inherit;
  font-size: 10.5px;
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
}

.quality-group > button.active {
  background: var(--m3-tonal-bg);
  color: var(--m3-on-primary-container);
  border-color: color-mix(in srgb, var(--accent) 36%, transparent);
}

.side-divider {
  height: 1px;
  background: var(--m3-outline-variant);
}

.params-section {
  flex: 1;
}

.param-list {
  display: flex;
  flex-direction: column;
  gap: 11px;
}

.param-control {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.param-control.sub-param {
  padding-left: 8px;
  border-left: 2px solid color-mix(in srgb, var(--accent) 40%, transparent);
}

.param-top {
  display: flex;
  justify-content: space-between;
  font-size: 12px;
  color: var(--text);
}

.param-val {
  color: var(--m3-text-muted);
  font-variant-numeric: tabular-nums;
  font-size: 11.5px;
}

.param-control input[type="range"] {
  width: 100%;
  height: 16px;
}

.param-control input[type="range"]::-webkit-slider-runnable-track {
  height: 5px;
}

.param-control input[type="range"]::-webkit-slider-thumb {
  width: 5px;
  height: 14px;
  margin-top: -4.5px;
}

.params-empty {
  margin: 0;
  font-size: 11.5px;
  color: var(--m3-text-muted);
  line-height: 1.5;
}

.mini-link {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  border: none;
  background: transparent;
  color: var(--accent);
  font: inherit;
  font-size: 11px;
  cursor: pointer;
  padding: 2px 4px;
}

.sidebar-foot {
  margin-top: auto;
  padding-top: 8px;
  border-top: 1px solid var(--m3-outline-variant);
}

.engine-settings-btn {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  padding: 8px 10px;
  border-radius: 10px;
  border: none;
  background: transparent;
  color: var(--m3-text-muted);
  font: inherit;
  font-size: 12px;
  cursor: pointer;
}

.engine-settings-btn:hover {
  background: var(--m3-surface-control);
  color: var(--text);
}

/* RIGHT MAIN AREA */
.main-area {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 14px;
  min-height: 0;
  overflow-y: auto;
}

.card {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px 14px;
  border-radius: 16px;
  background: var(--m3-surface-recessed);
  border: 1px solid var(--m3-outline-variant);
}

.card-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}

.card-title-group {
  display: flex;
  align-items: center;
  gap: 10px;
}

.clip-select {
  height: 26px;
  padding: 0 8px;
  background: var(--m3-surface-control);
  color: var(--text);
  border: 1px solid var(--m3-outline-variant);
  border-radius: 8px;
  font: inherit;
  font-size: 12px;
  font-weight: 600;
  max-width: 240px;
}

.clip-controls {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}

.tempo-chip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 26px;
  padding: 0 8px;
  border-radius: var(--m3-radius-pill);
  background: var(--m3-surface-control);
  border: 1px solid var(--m3-outline-variant);
  font-size: 11px;
  color: var(--m3-text-muted);
}

.tempo-chip input {
  width: 42px;
  border: none;
  background: transparent;
  color: var(--text);
  font: inherit;
  font-weight: 600;
  text-align: right;
  outline: none;
  font-variant-numeric: tabular-nums;
}

.scope-group > button,
.note-ops > button,
.note-tools > button {
  height: 26px;
  padding: 0 9px;
  gap: 4px;
  display: inline-flex;
  align-items: center;
  border: 1px solid transparent;
  background: var(--m3-surface-control);
  color: var(--m3-text-muted);
  font: inherit;
  font-size: 11px;
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
}

.scope-group > button.active,
.note-tools > button.active {
  background: var(--m3-tonal-bg);
  color: var(--m3-on-primary-container);
  border-color: color-mix(in srgb, var(--accent) 36%, transparent);
}

.scope-group > button:disabled,
.note-ops > button:disabled,
.note-tools > button:disabled {
  opacity: 0.36;
  cursor: default;
}

/* VOCAL PIANO ROLL */
.vocal-roll {
  display: flex;
  height: 186px;
  border-radius: 12px;
  overflow: hidden;
  border: 1px solid var(--m3-outline-variant);
  background: color-mix(in srgb, var(--background) 80%, #000);
  user-select: none;
}

.roll-keys {
  width: 34px;
  flex: none;
  display: flex;
  flex-direction: column;
  border-right: 1px solid var(--m3-outline-variant);
}

.roll-key {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 8.5px;
  color: var(--m3-text-subtle);
  background: rgba(255, 255, 255, 0.04);
  border-bottom: 1px solid rgba(255, 255, 255, 0.04);
}

.roll-key.black {
  background: rgba(0, 0, 0, 0.35);
}

.roll-key.ckey {
  color: var(--text);
  font-weight: 600;
}

.roll-grid {
  position: relative;
  flex: 1;
  display: flex;
  flex-direction: column;
}

.roll-row {
  flex: 1;
  border-bottom: 1px solid rgba(255, 255, 255, 0.035);
}

.roll-row.black {
  background: rgba(0, 0, 0, 0.16);
}

.beat-line {
  position: absolute;
  top: 0;
  bottom: 0;
  width: 1px;
  background: rgba(255, 255, 255, 0.05);
  pointer-events: none;
}

.beat-line.bar {
  background: rgba(255, 255, 255, 0.12);
}

.note-bar {
  position: absolute;
  box-sizing: border-box;
  display: flex;
  align-items: center;
  padding: 0 8px;
  border-radius: 7px;
  background: linear-gradient(180deg, #ebd07f 0%, #c8a84a 100%);
  color: #191407;
  font-size: 11px;
  font-weight: 600;
  border: 1px solid rgba(255, 255, 255, 0.25);
  box-shadow: 0 2px 6px rgba(0, 0, 0, 0.32);
  cursor: ns-resize;
  overflow: hidden;
  transition: opacity 120ms ease, box-shadow 120ms ease;
}

.note-bar.melisma {
  background: color-mix(in srgb, var(--accent) 52%, #2c2718);
  color: var(--text);
}

.note-bar.active {
  box-shadow: 0 0 0 2px #fff, 0 4px 12px rgba(0, 0, 0, 0.45);
  z-index: 2;
}

.note-bar.invalid {
  background: #c94a4a;
  color: #fff;
}

.note-bar.outRange {
  opacity: 0.3;
}

.bar-label {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.roll-playhead {
  position: absolute;
  top: 0;
  bottom: 0;
  width: 2px;
  background: #fff;
  box-shadow: 0 0 8px rgba(255, 255, 255, 0.65);
  pointer-events: none;
  z-index: 3;
}

/* LYRICS CARD */
.count-meta {
  font-size: 11.5px;
  color: var(--m3-text-muted);
  font-variant-numeric: tabular-nums;
}

.lyric-line-input {
  width: 100%;
  box-sizing: border-box;
  height: 36px;
  padding: 0 12px;
  border-radius: 10px;
  border: 1px solid var(--m3-outline-variant);
  background: color-mix(in srgb, var(--background) 62%, transparent);
  color: var(--text);
  font: inherit;
  font-size: 13px;
  outline: none;
}

.lyric-line-input:focus {
  border-color: color-mix(in srgb, var(--accent) 55%, transparent);
}

.syllable-strip {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
}

.syllable-pill {
  display: inline-flex;
  align-items: center;
  border-radius: 9px;
  border: 1px solid color-mix(in srgb, var(--accent) 28%, var(--m3-outline-variant));
  background: color-mix(in srgb, var(--accent) 16%, var(--m3-surface-control));
  overflow: hidden;
}

.syllable-pill.active {
  border-color: var(--accent);
  box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent) 45%, transparent);
}

.syllable-pill.invalid {
  border-color: #e05252;
  background: color-mix(in srgb, #e05252 18%, var(--m3-surface-control));
}

.syllable-pill.melisma {
  border-style: dashed;
}

.syllable-pill.pause {
  background: var(--m3-surface-control);
  border-color: var(--m3-outline-variant);
}

.syllable-pill input {
  width: 66px;
  min-width: 44px;
  padding: 4px 8px;
  border: none;
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  text-align: center;
  outline: none;
}

.syllable-pill input[aria-invalid="true"] {
  outline: 2px solid #e05252;
  outline-offset: -2px;
}

.phoneme-strip {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px;
}

.ph-label {
  font-size: 10.5px;
  color: var(--m3-text-subtle);
  margin-right: 4px;
}

.ph-chip {
  padding: 2px 7px;
  border-radius: var(--m3-radius-pill);
  background: var(--m3-surface-control);
  color: var(--m3-text-muted);
  font-size: 10.5px;
  font-family: "JetBrains Mono", monospace;
}

.ph-chip.unknown {
  color: #f5b5b5;
  background: color-mix(in srgb, #e05252 20%, transparent);
  cursor: pointer;
}

.sync-row {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 11.5px;
}

.sync-ok {
  color: #66d99a;
}

.sync-warn {
  color: var(--accent);
}

/* WAVEFORM DECK */
.waveform-card {
  flex-direction: row;
  align-items: center;
  gap: 12px;
  padding: 10px 14px;
  min-height: 62px;
}

.wave-play-btn {
  width: 36px;
  height: 36px;
  flex: none;
  border: none;
  border-radius: 999px;
  background: var(--m3-surface-control-hover);
  color: var(--text);
  cursor: pointer;
}

.wave-play-btn:hover:not(:disabled) {
  background: var(--m3-primary);
  color: var(--m3-on-primary);
}

.wave-play-btn:disabled {
  opacity: 0.35;
  cursor: default;
}

.wave-area {
  flex: 1;
  min-width: 0;
  height: 44px;
  display: flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
}

.wave-bars {
  width: 100%;
  height: 100%;
  display: flex;
  align-items: center;
  gap: 2px;
}

.w-bar {
  flex: 1;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.22);
  transition: background-color 80ms linear;
}

.w-bar.played {
  background: var(--accent);
}

.wave-empty,
.wave-ready {
  font-size: 12px;
  color: var(--m3-text-muted);
  display: flex;
  align-items: center;
  gap: 8px;
}

.job-overlay {
  display: flex;
  align-items: center;
  gap: 12px;
  width: 100%;
  font-size: 12px;
}

.job-overlay progress {
  flex: 1;
}

.job-label {
  white-space: nowrap;
  color: var(--accent);
}

.wave-meta {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 4px;
  flex: none;
  font-size: 11px;
  color: var(--m3-text-muted);
}

.take-stat {
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.cache-chip {
  padding: 1px 7px;
  border-radius: 999px;
  background: var(--m3-tonal-bg);
  color: var(--accent);
  font-size: 10px;
  font-weight: 600;
}

.mute-check {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 10.5px;
  cursor: pointer;
  white-space: nowrap;
}

/* MODEL MANAGER TAB */
.model-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.model-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  padding: 12px 14px;
  border-radius: 12px;
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-control);
  cursor: pointer;
}

.model-item.selected {
  border-color: color-mix(in srgb, var(--accent) 55%, transparent);
}

.model-title-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}

.model-meta {
  margin: 4px 0 0;
  font-size: 11.5px;
  color: var(--m3-text-muted);
}

.param-chips {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px;
  margin-top: 6px;
}

.param-chip-lbl {
  font-size: 10.5px;
  color: var(--m3-text-subtle);
}

.m-chip {
  font-size: 10.5px;
  padding: 2px 7px;
  border-radius: 999px;
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-recessed);
  color: var(--m3-text-muted);
}

.m-chip.tiny {
  font-size: 10px;
  padding: 1px 6px;
}

.m-chip.ok,
.m-chip.status.ok {
  color: #66d99a;
  border-color: color-mix(in srgb, #66d99a 35%, transparent);
}

.m-chip.bad {
  color: #f5b5b5;
  border-color: color-mix(in srgb, #e05252 45%, transparent);
}

.model-actions {
  display: flex;
  gap: 6px;
  flex: none;
}

.diag-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
}

.diag-row {
  display: flex;
  justify-content: space-between;
  padding: 8px 10px;
  border-radius: 9px;
  background: var(--m3-surface-control);
  font-size: 12px;
}

.diag-row .ok { color: #66d99a; }
.diag-row .warn { color: var(--accent); }

.pkg-strip {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.issues-list {
  margin: 0;
  padding-left: 18px;
  font-size: 11.5px;
  color: var(--accent);
}

.diag-ok {
  margin: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: #66d99a;
}

.path-code {
  display: block;
  padding: 6px 10px;
  border-radius: 8px;
  background: color-mix(in srgb, var(--background) 60%, transparent);
  font-size: 11px;
  word-break: break-all;
  color: var(--m3-text-subtle);
}

/* TABLE TAB */
.table-opts {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  font-size: 11.5px;
}

.table-opts label {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}

.table-opts input {
  width: 70px;
  padding: 4px 7px;
  border-radius: 7px;
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-control);
  color: var(--text);
  font: inherit;
}

.score-table-wrap {
  max-height: 410px;
  overflow: auto;
  border-radius: 10px;
  border: 1px solid var(--m3-outline-variant);
}

table {
  width: 100%;
  border-collapse: collapse;
  font-size: 12px;
  text-align: left;
}

th {
  position: sticky;
  top: 0;
  background: var(--m3-glass-strong);
  color: var(--m3-text-muted);
  padding: 8px 10px;
  font-size: 11px;
  font-weight: 500;
}

td {
  padding: 5px 10px;
  border-top: 1px solid var(--m3-outline-variant);
}

td input {
  width: 100%;
  box-sizing: border-box;
  padding: 5px 8px;
  border-radius: 7px;
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-control);
  color: var(--text);
  font: inherit;
}

td input[type="number"] {
  width: 64px;
}

.status-msg {
  margin: 0;
  font-size: 12px;
  color: var(--accent);
}

.error-details code {
  display: block;
  margin-top: 6px;
  padding: 8px 10px;
  border-radius: 8px;
  background: var(--m3-surface-recessed);
  font-size: 11px;
  white-space: pre-wrap;
}

/* FOOTER */
.studio-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 18px;
  border-top: 1px solid var(--m3-outline-variant);
  background: color-mix(in srgb, var(--background) 32%, transparent);
  flex: none;
}

.footer-license {
  font-size: 11.5px;
  color: var(--m3-text-muted);
}

.footer-license a {
  color: var(--accent);
}

.footer-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.pill-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  height: 34px;
  padding: 0 16px;
  border-radius: var(--m3-radius-pill);
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-control);
  color: var(--text);
  font: inherit;
  font-size: 12.5px;
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
  transition: background-color 140ms ease, border-radius 220ms var(--m3e-spring), transform 140ms var(--m3e-spring);
}

.pill-btn:hover:not(:disabled) {
  background: var(--m3-surface-control-hover);
}

.pill-btn:active:not(:disabled) {
  border-radius: 11px;
  transform: scale(0.97);
}

.pill-btn:disabled {
  opacity: 0.4;
  cursor: default;
}

.pill-btn.primary {
  background: var(--m3-primary);
  color: var(--m3-on-primary);
  border-color: transparent;
  font-weight: 600;
}

.pill-btn.tonal {
  background: var(--m3-tonal-bg);
  color: var(--m3-on-primary-container);
  border-color: color-mix(in srgb, var(--accent) 40%, transparent);
  font-weight: 600;
}

.pill-btn.ghost {
  background: transparent;
}

.pill-btn.danger {
  color: #f5b5b5;
  border-color: color-mix(in srgb, #e05252 40%, transparent);
}

.pill-btn.sm {
  height: 28px;
  padding: 0 11px;
  font-size: 11.5px;
}

.synth-btn {
  min-width: 146px;
}

@media (max-width: 960px) {
  .studio-body {
    grid-template-columns: 220px minmax(0, 1fr);
  }
}
</style>
