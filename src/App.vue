<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch, watchEffect } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import Arrangement from "./components/Arrangement.vue";
import AppDialog, { type DialogRequest } from "./components/AppDialog.vue";
import ContextMenu from "./components/ContextMenu.vue";
import MenuBar, { type MenuDef, type MenuItem } from "./components/MenuBar.vue";
import M3Icon from "./components/M3Icon.vue";
import PianoRoll from "./components/PianoRoll.vue";
import MixerPanel from "./components/MixerPanel.vue";
import TrackEffects from "./components/TrackEffects.vue";
import SpeechStudio from "./components/SpeechStudio.vue";
import SingingStudio from "./components/SingingStudio.vue";
import ElevenLabsStudio from "./components/ElevenLabsStudio.vue";
import ProvidersDialog from "./components/ProvidersDialog.vue";
import ExportDialog from "./components/ExportDialog.vue";
import DiagnosticsDialog from "./components/DiagnosticsDialog.vue";
import VoiceCatalog from "./components/VoiceCatalog.vue";
import ExtensionsDialog from "./components/ExtensionsDialog.vue";
import { refreshInstruments } from "./extensions";
import SettingsDialog from "./components/SettingsDialog.vue";
import VoicebankManager from "./components/VoicebankManager.vue";
import Splitter from "./components/Splitter.vue";
import Terminal from "./components/Terminal.vue";
import { type ArrangementContext, hideContextMenu, showContextMenu } from "./contextmenu";
import { t } from "./i18n";
import { hasActiveEffects, renderableChain, type MeterFrame, type MeterTimeline } from "./effects";
import {
  playMetronomeClick,
  setMasterVolume,
} from "./instruments";
import {
  acceptsClips,
  addClip,
  addMarker,
  addTrack,
  allClips,
  canRedo,
  canUndo,
  clearSolo,
  clearTrack,
  copySelectedClips,
  cutSelectedClips,
  deleteSelectedClips,
  deleteTrack,
  doc,
  duplicateSelectedClips,
  duplicateTrack,
  emptyProject,
  mutate,
  moveTrack,
  newId,
  parseProject,
  pasteClips,
  redo,
  resetProject,
  selectAllClips,
  selectedTrackObject,
  serializeProject,
  setTrackColor,
  setTrackHeight,
  setTrackVoice,
  setProjectTempo,
  timelineEnd,
  toggleTrackFlag,
  undo,
  markSaved,
  type Note,
  type Track,
  type TrackHeight,
  type TrackType,
} from "./project";
import { TRACK_PALETTE } from "./trackColors";
import { logError, logInfo, logWarning } from "./logger";
import { DEFAULT_WORKSPACE, applySettings, cloneSettings, loadSettings, persistSettings, settings } from "./settings";
import { SHORTCUTS, dispatchShortcut, getShortcut, isTextInput, setShortcutOverrides, type ActionId } from "./shortcuts";

interface Voice {
  id: string;
  name: string;
  languages: string[];
  engine: string;
  gender: string;
  supportsPitch: boolean;
}

interface AudioInfo {
  path: string;
  durationSec: number;
  sampleRate: number;
  channels: number;
}

interface RenderResult {
  path: string;
  durationSec: number;
  meters?: MeterTimeline;
}

interface MixMonitor {
  trackId: string | null;
  effectId?: string;
}

interface AppInfo {
  version: string;
  engineRunning: boolean;
}

const ws = settings.workspace;
const voices = ref<Voice[]>([]);
const selectedVoice = ref("");
const progress = ref(0);
const tool = ref<"select" | "draw" | "erase">("select");
const snap = ref(true);
const gridSec = computed(() => 60 / (doc.project.tempo || 120));
const fxTarget = ref<"track" | "master" | null>(null);
const currentFxTrack = computed(() => fxTarget.value === "track" ? selectedTrackObject() : undefined);
const effectsOpen = computed(() => fxTarget.value === "master" || Boolean(currentFxTrack.value));
const fxEffectId = ref<string>();
const meter = ref<MeterFrame>();
const trackMeters = ref<Record<string, [number, number]>>({});
const masterStereo = ref<[number, number]>([0, 0]);
const masterMono = ref(false);
let previewMeters: MeterTimeline | undefined;
let previewMonitor: MixMonitor | undefined;
let meterIndex = -1;
let requestedPreview = "";
const showSettings = ref(false);
const showExtensions = ref(false);
const showVoiceCatalog = ref(false);
const showSpeech = ref(false);
const showSinging = ref(false);
const showElevenLabs = ref(false);
const showProviders = ref(false);
const showExportDialog = ref(false);
const showDiagnostics = ref(false);
const showMixer = ref(false);
const showVoicebanks = ref(false);
const playing = ref(false);
const renderingPreview = ref(false);
const appInfo = ref<AppInfo>({ version: "", engineRunning: false });
const dialog = ref<{ request: DialogRequest; resolve: (value: unknown) => void } | null>(null);
const unlisteners: (() => void)[] = [];
let audio: HTMLAudioElement | null = null;
let audioUrl = "";
let previewGeneration = 0;
let endPreviewFade: (() => void) | undefined;
let playStart = 0;
let frame = 0;
let exiting = false;
let persistTimer = 0;
let autosaveTimer = 0;
let resumeAfterSeek = false;

const previewSignature = computed(() => JSON.stringify({
  monitor: monitorTarget(),
  mono: masterMono.value,
  mixer: showMixer.value,
  tempo: doc.project.tempo,
  master: [doc.masterVolume, doc.project.masterEffects],
  tracks: doc.project.tracks.map(({ id, effects, muted, solo, volume, pan }) => ({ id, effects, muted, solo, volume, pan })),
}));

watch([previewSignature, playing, renderingPreview], ([signature, active, busy], _, onCleanup) => {
  if (!active || busy || signature === requestedPreview) return;
  const timer = window.setTimeout(() => void renderPreview(true), 280);
  onCleanup(() => clearTimeout(timer));
});

function openTrackEffects(trackId?: string) {
  if (trackId) doc.selectedTrack = trackId;
  if (selectedTrackObject()) fxTarget.value = "track";
}

function openMasterEffects() {
  fxTarget.value = "master";
}

function monitorTarget(): MixMonitor | undefined {
  if (!effectsOpen.value) return undefined;
  return { trackId: currentFxTrack.value?.id ?? null, effectId: fxEffectId.value };
}

const TRACK_TYPES: TrackType[] = ["voice", "instrument", "audio", "midi", "automation"];

function trackTypeLabel(type: TrackType): string {
  return t(
    type === "voice"
      ? "trackVoice"
      : type === "audio"
        ? "trackAudio"
        : type === "midi"
          ? "trackMidi"
          : type === "automation"
            ? "trackAutomation"
            : "trackInstrument",
  );
}

function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

function joinPath(folder: string, file: string): string {
  const separator = folder.includes("\\") ? "\\" : "/";
  return `${folder.replace(/[\\/]+$/, "")}${separator}${file}`;
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function ask<T>(request: DialogRequest): Promise<T | null> {
  return new Promise((resolve) => {
    dialog.value = {
      request,
      resolve: (value) => {
        dialog.value = null;
        resolve(value as T | null);
      },
    };
  });
}

function closeTransient() {
  if (dialog.value) return dialog.value.resolve(null);
  fxTarget.value = null;
  showSettings.value = false;
  showExtensions.value = false;
  showVoiceCatalog.value = false;
  showSpeech.value = false;
  showSinging.value = false;
  showElevenLabs.value = false;
  showProviders.value = false;
  showExportDialog.value = false;
  showDiagnostics.value = false;
  showVoicebanks.value = false;
}

/** Returns "save", "discard" or "cancel". Asks only when the project has unsaved changes. */
async function confirmDiscard(): Promise<"save" | "discard" | "cancel"> {
  if (!doc.dirty) return "discard";
  const choice = await ask<string>({
    kind: "message",
    title: t("dlgConfirmTitle"),
    message: t("unsavedMessage"),
    buttons: [
      { id: "save", label: t("save"), primary: true },
      { id: "discard", label: t("dontSave"), danger: true },
      { id: "cancel", label: t("cancel") },
    ],
  });
  return (choice as "save" | "discard" | "cancel" | null) ?? "cancel";
}

async function writeProject(path: string): Promise<boolean> {
  try {
    await invoke("save_project_file", { path, content: serializeProject() });
    markSaved(path);
    addRecent(path);
    void invoke("clear_autosave").catch(() => {});
    logInfo(t("msgProjectSaved", baseName(path)));
    return true;
  } catch (error) {
    logError(t("saveFailed", errorText(error)));
    return false;
  }
}

async function exportPortableBundle() {
  const picked = await saveDialog({
    defaultPath: `${doc.project.name || "project"}-bundle.zip`,
    filters: [{ name: "EVE Portable Bundle", extensions: ["zip"] }],
  });
  if (typeof picked !== "string") return;
  try {
    const count = await invoke<number>("export_portable_project", {
      path: picked,
      content: serializeProject(),
    });
    logInfo(t("bundleExported", count));
  } catch (error) {
    logError(t("logError", errorText(error)));
  }
}

async function importPortableBundle() {
  if ((await confirmDiscard()) === "cancel") return;
  const archive = await openDialog({
    multiple: false,
    filters: [{ name: "EVE Portable Bundle", extensions: ["zip"] }],
  });
  if (typeof archive !== "string") return;
  const targetDir = await openDialog({ directory: true, multiple: false });
  if (typeof targetDir !== "string") return;
  try {
    const res = await invoke<{ projectPath: string; content: string; mediaCount: number }>(
      "import_portable_project",
      { archivePath: archive, targetDir },
    );
    const project = parseProject(res.content);
    stopPlayback();
    fxTarget.value = null;
    resetProject(project, res.projectPath);
    addRecent(res.projectPath);
    logInfo(t("bundleImported", res.mediaCount));
  } catch (error) {
    logError(t("logError", errorText(error)));
  }
}

async function importMidiGlobal() {
  const picked = await openDialog({
    multiple: false,
    filters: [{ name: "MIDI", extensions: ["mid", "midi"] }],
  });
  if (typeof picked !== "string") return;
  try {
    const midi = await invoke<{
      tempo: number;
      timeSignature: [number, number];
      tracks: { name: string; notes: { midi: number; start: number; duration: number; velocity: number; lyric: string }[] }[];
    }>("import_midi_file", { path: picked });
    if (!midi.tracks.length) return logWarning(t("midiNoNotes"));
    mutate(() => {
      doc.project.tempo = Math.round(midi.tempo);
      doc.project.timeSignature = [midi.timeSignature[0], midi.timeSignature[1]];
      for (const mt of midi.tracks) {
        const trackId = newId();
        const clipId = newId();
        const importedNotes: Note[] = mt.notes.map((n) => ({
          id: newId(),
          midi: n.midi,
          start: n.start,
          duration: n.duration,
          velocity: n.velocity,
          lyric: n.lyric || "la",
        }));
        const endBeat = importedNotes.reduce((m, n) => Math.max(m, n.start + n.duration), 4);
        doc.project.tracks.push({
          id: trackId,
          type: "instrument",
          instrument: "piano",
          name: mt.name || "MIDI",
          color: "#5BC0EB",
          height: "normal",
          volume: 0.85,
          pan: 0,
          muted: false,
          solo: false,
          clips: [{
            id: clipId,
            name: mt.name || "MIDI",
            path: "",
            start: 0,
            duration: (endBeat * 60) / (doc.project.tempo || 120),
            notes: importedNotes,
          }],
        });
      }
    });
    logInfo(t("midiImported", midi.tracks.length));
  } catch (error) {
    logError(t("logError", errorText(error)));
  }
}

async function promptAddMarker() {
  const name = await ask<string>({
    kind: "prompt",
    title: t("addMarker"),
    label: t("markerPrompt"),
    initial: `Marker ${(doc.project.markers?.length ?? 0) + 1}`,
  });
  if (name) {
    addMarker(doc.playhead, name);
  }
}

const TIME_SIG_OPTIONS: [number, number][] = [
  [4, 4],
  [3, 4],
  [6, 8],
  [5, 4],
  [2, 4],
];

const timeSigValue = computed(() => {
  const sig = doc.project.timeSignature ?? [4, 4];
  return `${sig[0]}/${sig[1]}`;
});

function changeTimeSignature(event: Event) {
  const raw = (event.target as HTMLSelectElement).value;
  const [n, d] = raw.split("/").map(Number);
  if (n && d) {
    mutate(() => {
      doc.project.timeSignature = [n, d];
    });
  }
}

async function saveProject(): Promise<boolean> {
  if (!doc.path) return saveAsProject();
  return writeProject(doc.path);
}

async function saveAsProject(): Promise<boolean> {
  const picked = await saveDialog({
    defaultPath: `${doc.project.name}.eveproj`,
    filters: [{ name: "Energy Voice Editor", extensions: ["eveproj"] }],
  });
  if (!picked) return false;
  doc.project.name = baseName(picked).replace(/\.eveproj$/i, "");
  return writeProject(picked);
}

async function newProject() {
  if ((await confirmDiscard()) === "cancel") return;
  const created = await ask<{ name: string; folder: string }>({ kind: "newProject", defaultFolder: "" });
  if (!created) return;
  const path = joinPath(created.folder, `${created.name}.eveproj`);
  stopPlayback();
  fxTarget.value = null;
  resetProject(emptyProject(created.name), path);
  if (await writeProject(path)) logInfo(t("msgProjectCreated", baseName(path)));
}

async function loadProject(path: string) {
  try {
    const content = await invoke<string>("open_project_file", { path });
    const project = parseProject(content);
    stopPlayback();
    fxTarget.value = null;
    resetProject(project, path);
    addRecent(path);
    logInfo(t("msgProjectOpened", baseName(path)));
  } catch (error) {
    logError(t("msgProjectOpenFailed", errorText(error)));
  }
}

async function openProject() {
  if ((await confirmDiscard()) === "cancel") return;
  const picked = await openDialog({
    multiple: false,
    filters: [{ name: "Energy Voice Editor", extensions: ["eveproj"] }],
  });
  if (typeof picked === "string") await loadProject(picked);
}

async function openRecent(path: string) {
  if ((await confirmDiscard()) === "cancel") return;
  try {
    await loadProject(path);
  } catch {
    settings.recentProjects = settings.recentProjects.filter((item) => item !== path);
    logWarning(t("msgRecentMissing", path));
  }
}

function addRecent(path: string) {
  settings.recentProjects = [path, ...settings.recentProjects.filter((item) => item !== path)].slice(0, 10);
  persistSettings(cloneSettings(settings)).catch((error) => logError(t("saveFailed", errorText(error))));
}

async function closeProject() {
  if ((await confirmDiscard()) === "cancel") return;
  stopPlayback();
  fxTarget.value = null;
  resetProject(emptyProject(), null);
  logInfo(t("msgClosed"));
}

/**
 * Used by Exit and the window close button. Asks before discarding unsaved changes, then quits through the Rust
 * core (`exit_app`), which also stops the Python worker and the console shell.
 */
async function requestClose() {
  if (exiting) return;
  if (dialog.value) dialog.value.resolve(null);
  const choice = await confirmDiscard();
  if (choice === "cancel") return;
  if (choice === "save" && !(await saveProject())) return;
  exiting = true;
  stopPlayback();
  try {
    await invoke("exit_app");
  } catch (error) {
    exiting = false;
    logError(t("logError", errorText(error)));
  }
}

/** Mute and Solo: soloed tracks play alone; muted tracks never play. */
function renderTracks() {
  const anySolo = doc.project.tracks.some((track) => track.solo);
  const audible = doc.project.tracks.filter((track) => !track.muted && (!anySolo || track.solo));
  return audible.map((track) => ({
    id: track.id,
    effects: renderableChain(track.effects),
    volume: track.volume,
    pan: track.pan,
    instrument: track.instrument || (track.type === "voice" ? "vocal" : "piano"),
    clips: track.clips.filter((clip) => clip.path).map((clip) => ({ path: clip.path, start: clip.start })),
    notes: track.clips.flatMap((clip) => (clip.notes ?? []).map((note) => ({
      midi: note.midi, lyric: note.lyric, velocity: note.velocity,
      start: clip.start + note.start * 60 / (doc.project.tempo || 120),
      duration: note.duration * 60 / (doc.project.tempo || 120),
    }))),
  }));
}

async function importAudio() {
  const picked = await openDialog({
    multiple: false,
    filters: [{ name: "WAV", extensions: ["wav"] }],
  });
  if (typeof picked !== "string") return;
  try {
    const info = await invoke<AudioInfo>("import_audio", { path: picked });
    let target = selectedTrackObject();
    if (!target || target.type !== "audio") {
      const id = addTrack("audio", `${t("trackAudio")} ${doc.project.tracks.length + 1}`);
      target = doc.project.tracks.find((track) => track.id === id);
    }
    if (target) {
      addClip(target.id, {
        name: baseName(picked),
        path: info.path,
        start: doc.playhead,
        duration: info.durationSec,
      });
    }
    logInfo(t("msgImported", baseName(picked), info.durationSec.toFixed(2)));
  } catch (error) {
    logError(t("msgImportFailed", errorText(error)));
  }
}

let lastFrameTime = 0;
let lastBeat = -1;

function changeTempo(event: Event) {
  const input = event.target as HTMLInputElement;
  if (Number.isFinite(input.valueAsNumber)) {
    setProjectTempo(Math.min(300, Math.max(30, input.valueAsNumber)));
  }
  input.value = String(doc.project.tempo || 120);
}

const timeFormatted = computed(() => {
  const s = Math.max(0, doc.playhead);
  const mins = Math.floor(s / 60);
  const secs = Math.floor(s % 60);
  const ms = Math.floor((s % 1) * 1000);
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}.${String(ms).padStart(3, "0")}`;
});

const barBeatFormatted = computed(() => {
  const bpmVal = doc.project.tempo || 120;
  const beatsPerBar = doc.project.timeSignature?.[0] ?? 4;
  const beatsPerSec = bpmVal / 60;
  const totalBeats = Math.max(0, Math.floor(doc.playhead * beatsPerSec));
  const bar = Math.floor(totalBeats / beatsPerBar) + 1;
  const beat = (totalBeats % beatsPerBar) + 1;
  return `${bar} · ${beat}`;
});

function stopPlayback() {
  previewGeneration++;
  renderingPreview.value = false;
  endPreviewFade?.();
  cancelAnimationFrame(frame);
  audio?.pause();
  audio = null;
  if (audioUrl) URL.revokeObjectURL(audioUrl);
  audioUrl = "";
  playing.value = false;
  lastBeat = -1;
  previewMeters = undefined;
  previewMonitor = undefined;
  meter.value = undefined;
  trackMeters.value = {};
  masterStereo.value = [0, 0];
  meterIndex = -1;
}

function stopAndRewind() {
  resumeAfterSeek = false;
  stopPlayback();
  doc.playhead = 0;
}

function startSeek() {
  resumeAfterSeek = playing.value || renderingPreview.value;
  if (resumeAfterSeek) stopPlayback();
}

function finishSeek() {
  if (!resumeAfterSeek) return;
  resumeAfterSeek = false;
  void renderPreview(false, false);
}

function playbackLoop(timestamp: number) {
  if (!playing.value) return;
  if (!lastFrameTime) lastFrameTime = timestamp;
  const dt = Math.min(0.1, (timestamp - lastFrameTime) / 1000);
  lastFrameTime = timestamp;

  doc.playhead += dt * (doc.speed || 1);

  const bpmVal = doc.project.tempo || 120;
  const beatsPerSec = bpmVal / 60;

  // Check metronome click
  const currentBeat = Math.floor(doc.playhead * beatsPerSec);
  if (currentBeat !== lastBeat) {
    if (doc.metronome) {
      playMetronomeClick(currentBeat % 4 === 0);
    }
    lastBeat = currentBeat;
  }

  if (audio) {
    doc.playhead = playStart + audio.currentTime;
    const timeline = previewMeters;
    const index = timeline ? Math.floor(audio.currentTime / timeline.intervalSec) : -1;
    if (meterIndex !== index) {
      meterIndex = index;
      const target = monitorTarget();
      const fxTimeline = target && previewMonitor?.trackId === target.trackId ? timeline : undefined;
      const reading = fxTimeline?.frames[index];
      meter.value = reading && previewMonitor?.effectId !== target?.effectId
        ? { ...reading, effect: { reductionDb: 0, gateOpen: null } }
        : reading;
      if (timeline?.trackMeters) {
        const next: Record<string, [number, number]> = {};
        for (const [id, frames] of Object.entries(timeline.trackMeters)) {
          next[id] = frames[index] ?? [0, 0];
        }
        trackMeters.value = next;
      }
      if (timeline?.masterStereo) {
        masterStereo.value = timeline.masterStereo[index] ?? [0, 0];
      }
    }
  }

  // Enforce Loop Playback when enabled
  if (doc.loop && doc.loopEnd > doc.loopStart && doc.playhead >= doc.loopEnd) {
    doc.playhead = doc.loopStart;
    lastBeat = -1;
    if (audio) {
      const targetTime = Math.max(0, doc.loopStart - playStart);
      if (targetTime < (audio.duration || 0)) {
        audio.currentTime = targetTime;
      } else {
        void renderPreview(false, false);
        return;
      }
    }
  }

  frame = requestAnimationFrame(playbackLoop);
}

async function togglePlayback() {
  if (playing.value || renderingPreview.value) {
    stopPlayback();
    return;
  }
  await renderPreview(false);
}

function mixRequest(fromSec: number, output: string | null, includeTails = true, monitor?: MixMonitor, forPreview = false) {
  return {
    sampleRate: doc.project.sampleRate,
    channels: forPreview && masterMono.value ? 1 : 2,
    bitDepth: 16,
    fromSec,
    tempo: doc.project.tempo ?? 120,
    masterVolume: doc.masterVolume,
    masterEffects: renderableChain(doc.project.masterEffects),
    tracks: renderTracks(),
    includeTails,
    monitor,
    includeMixerMeters: forPreview && showMixer.value,
    output,
  };
}

async function renderPreview(refresh: boolean, countIn = true) {
  if (renderingPreview.value) return;
  const all = allClips();
  const hasNotes = all.some((c) => c.notes && c.notes.length > 0);
  const hasWav = all.some((c) => Boolean(c.path));
  if (!hasNotes && !hasWav) {
    return logWarning(t("msgNothingToPlay"));
  }

  if (!refresh && countIn && doc.countIn) {
    playMetronomeClick(true);
  }

  const start = refresh ? playStart : doc.playhead;
  const monitor = monitorTarget();
  const generation = ++previewGeneration;
  requestedPreview = previewSignature.value;
  renderingPreview.value = true;
  let next: HTMLAudioElement | undefined;
  let url = "";
  try {
    const result = await invoke<RenderResult>("render_mix", { request: mixRequest(start, null, true, monitor, true) });
    const data = await invoke<ArrayBuffer>("read_mix_preview", { path: result.path });
    if (generation !== previewGeneration) return;
    if (!result.durationSec || (refresh && (audio?.currentTime ?? 0) >= result.durationSec)) {
      if (!refresh) logWarning(t("msgNothingToPlay"));
      return;
    }
    url = URL.createObjectURL(new Blob([data], { type: "audio/wav" }));
    next = new Audio(url);
    next.playbackRate = doc.speed || 1;
    next.loop = doc.loop;
    if (refresh && audio) next.currentTime = audio.currentTime;
    next.volume = refresh ? 0 : 1;
    await next.play();
    if (generation !== previewGeneration) return;
    const old = audio;
    const oldUrl = audioUrl;
    const active = next;
    next = undefined;
    audioUrl = url;
    url = "";
    audio = active;
    playStart = start;
    previewMonitor = monitor;
    previewMeters = result.meters;
    meterIndex = -1;
    active.onended = () => {
      if (audio !== active) return;
      stopPlayback();
      doc.playhead = start;
    };
    if (old) {
      old.onended = null;
      crossfadePreview(old, oldUrl, active);
    } else {
      active.volume = 1;
      playing.value = true;
      lastFrameTime = performance.now();
      lastBeat = Math.floor(doc.playhead * ((doc.project.tempo || 120) / 60)) - 1;
      frame = requestAnimationFrame(playbackLoop);
    }
  } catch (error) {
    if (generation === previewGeneration) logError(t("msgRenderFailed", errorText(error)));
  } finally {
    next?.pause();
    if (url) URL.revokeObjectURL(url);
    if (generation === previewGeneration) renderingPreview.value = false;
  }
}

function crossfadePreview(old: HTMLAudioElement, url: string, next: HTMLAudioElement) {
  endPreviewFade?.();
  const start = performance.now();
  let fadeFrame = 0;
  const cleanup = () => {
    clearTimeout(timeout);
    cancelAnimationFrame(fadeFrame);
    old.pause();
    URL.revokeObjectURL(url);
    next.volume = 1;
    endPreviewFade = undefined;
  };
  const timeout = window.setTimeout(cleanup, 90);
  endPreviewFade = cleanup;
  const fade = (now: number) => {
    const progress = Math.max(0, Math.min(1, (now - start) / 45));
    if (audio === next) {
      old.volume = 1 - progress;
      next.volume = progress;
      if (progress < 1) {
        fadeFrame = requestAnimationFrame(fade);
        return;
      }
    }
    cleanup();
  };
  fadeFrame = requestAnimationFrame(fade);
}

function onMasterVolumeChange(event: Event) {
  const val = Number((event.target as HTMLInputElement).value);
  doc.masterVolume = val;
  setMasterVolume(val);
}

async function openExport() {
  const all = allClips();
  const hasNotes = all.some((c) => c.notes && c.notes.length > 0);
  const hasWav = all.some((c) => Boolean(c.path));
  if (!hasNotes && !hasWav) return logWarning(t("msgNothingToPlay"));

  const hasEffects = Boolean(renderableChain(doc.project.masterEffects)) ||
    doc.project.tracks.some((track) => Boolean(renderableChain(track.effects)));
  const choice = !hasEffects ? "tails" : await ask<string>({
    kind: "message",
    title: t("dlgExportTitle"),
    message: t("fxExportQuestion"),
    buttons: [
      { id: "tails", label: t("fxTails"), primary: true },
      { id: "exact", label: t("fxExactLength") },
      { id: "cancel", label: t("cancel") },
    ],
  });
  if (choice !== "tails" && choice !== "exact") return;
  try {
    const picked = await saveDialog({
      defaultPath: `${doc.project.name}.wav`,
      filters: [{ name: "Audio WAV", extensions: ["wav"] }],
    });
    if (!picked) return;
    logInfo(t("msgRendering"));
    const result = await invoke<RenderResult>("render_mix", {
      request: mixRequest(0, picked, choice === "tails"),
    });
    logInfo(t("msgRenderDone", baseName(result.path), result.durationSec.toFixed(2)));
  } catch (error) {
    logError(t("msgRenderFailed", errorText(error)));
  }
}

function addTrackOf(type: TrackType) {
  const count = doc.project.tracks.filter((track) => track.type === type).length + 1;
  const name = `${trackTypeLabel(type)} ${count}`;
  addTrack(type, name, type === "voice" ? selectedVoice.value || voices.value[0]?.id : undefined);
}

function requireTrack(): Track | null {
  const track = selectedTrackObject();
  if (!track) logWarning(t("msgSelectTrack"));
  return track ?? null;
}

async function renameSelectedTrack() {
  const track = requireTrack();
  if (!track) return;
  const edited = await ask<{ name: string; volume: number; pan: number }>({
    kind: "track",
    name: track.name,
    volume: track.volume,
    pan: track.pan,
  });
  if (!edited) return;
  mutate(() => {
    track.name = edited.name;
    track.volume = edited.volume;
    track.pan = edited.pan;
  });
}

async function deleteSelectedTrack() {
  const track = requireTrack();
  if (!track) return;
  const choice = await ask<string>({
    kind: "message",
    title: t("deleteTrack"),
    message: t("deleteTrackConfirm", track.name),
    buttons: [
      { id: "cancel", label: t("cancel") },
      { id: "delete", label: t("delete"), danger: true },
    ],
  });
  if (choice === "delete") deleteTrack(track.id);
}

function moveSelectedTrack(direction: -1 | 1) {
  const track = requireTrack();
  if (track) moveTrack(track.id, direction);
}

function editTrackFromHeader(id: string) {
  doc.selectedTrack = id;
  void renameSelectedTrack();
}

function duplicateSelected() {
  if (doc.selectedClips.length > 0) return duplicateSelectedClips();
  const track = requireTrack();
  if (track) duplicateTrack(track.id);
}

function deleteSelected() {
  if (doc.selectedClips.length > 0) {
    const count = doc.selectedClips.length;
    deleteSelectedClips();
    return logInfo(t("msgDeleted", count));
  }
  if (selectedTrackObject()) return void deleteSelectedTrack();
  logWarning(t("msgSelectClip"));
}

function paste(options: { time?: number; trackId?: string } = {}) {
  const count = pasteClips(options);
  if (count > 0) logInfo(t("msgPasted", count));
}

function cut() {
  if (doc.selectedClips.length === 0) return logWarning(t("msgSelectClip"));
  cutSelectedClips();
}

function copy() {
  if (doc.selectedClips.length === 0) return logWarning(t("msgSelectClip"));
  copySelectedClips();
}

function clampSize(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function onHeadResize(delta: number) {
  ws.trackPanelWidth = clampSize(ws.trackPanelWidth + delta, 160, 600);
}

function onBottomResize(delta: number) {
  ws.bottomHeight = clampSize(ws.bottomHeight - delta, 160, window.innerHeight * 0.8);
}

function onTermResize(delta: number) {
  ws.terminalWidth = clampSize(ws.terminalWidth - delta, 200, window.innerWidth * 0.6);
}

const spotlightEnabled = computed(
  () => settings.theme.cursorSpotlight && !settings.performance.lowPowerMode,
);
let spotlightRaf = 0;
let spotlightX = -300;
let spotlightY = -300;

function onSpotlightMove(event: PointerEvent) {
  spotlightX = event.clientX;
  spotlightY = event.clientY;
  if (spotlightRaf) return;
  spotlightRaf = requestAnimationFrame(() => {
    spotlightRaf = 0;
    const root = document.documentElement;
    root.style.setProperty("--cursor-x", `${spotlightX}px`);
    root.style.setProperty("--cursor-y", `${spotlightY}px`);
    root.style.setProperty("--spotlight-active", "1");
  });
}

function onSpotlightLeave() {
  document.documentElement.style.setProperty("--spotlight-active", "0");
}

watch(spotlightEnabled, (enabled) => {
  if (enabled) {
    window.addEventListener("pointermove", onSpotlightMove, { passive: true });
    document.addEventListener("pointerleave", onSpotlightLeave);
  } else {
    window.removeEventListener("pointermove", onSpotlightMove);
    document.removeEventListener("pointerleave", onSpotlightLeave);
    if (spotlightRaf) {
      cancelAnimationFrame(spotlightRaf);
      spotlightRaf = 0;
    }
    document.documentElement.style.setProperty("--spotlight-active", "0");
  }
}, { immediate: true });

function restartAutosaveTimer() {
  window.clearInterval(autosaveTimer);
  autosaveTimer = 0;
  const sec = settings.files.autosaveIntervalSec;
  if (!sec || sec <= 0) return;
  autosaveTimer = window.setInterval(() => {
    if (doc.dirty) {
      void invoke("save_autosave", {
        content: serializeProject(),
        originalPath: doc.path,
      }).catch(() => {});
    }
  }, sec * 1000);
}

watch(() => settings.files.autosaveIntervalSec, restartAutosaveTimer);
watch(() => settings.shortcuts, (map) => setShortcutOverrides(map), { deep: true, immediate: true });

function persistWorkspace() {
  if (!settings.workspace.rememberLayout) return;
  persistSettings(cloneSettings(settings)).catch((error) => logError(t("saveFailed", errorText(error))));
}

const BASE_WIDTH = 1920;
const BASE_HEIGHT = 1080;

/** Scales the whole UI to the window: 1920x1080 logical pixels is 100%, clamped to 80%..150%. */
async function applyScale() {
  const win = getCurrentWindow();
  const physical = await win.innerSize();
  const dpi = await win.scaleFactor();
  const width = physical.width / dpi;
  const height = physical.height / dpi;
  const factor = clampSize(Math.min(width / BASE_WIDTH, height / BASE_HEIGHT), 0.8, 1.5);
  await getCurrentWebview().setZoom(factor);
}

function setWorkspace(key: "trackPanel" | "pianoRoll" | "terminal") {
  ws[key] = !ws[key];
  persistSettings(cloneSettings(settings)).catch((error) => logError(t("saveFailed", errorText(error))));
}

/** Zoom changes often (mouse wheel), so the settings file is written once the zooming has stopped. */
function setZoom(px: number) {
  ws.pxPerSec = Math.min(400, Math.max(10, px));
  window.clearTimeout(persistTimer);
  persistTimer = window.setTimeout(persistWorkspace, 400);
}

function zoomFit() {
  const available = window.innerWidth - (ws.trackPanel ? 300 : 0) - 40;
  setZoom(available / Math.max(10, timelineEnd()));
}

async function toggleFullscreen() {
  const win = getCurrentWindow();
  await win.setFullscreen(!(await win.isFullscreen()));
}

function resetWorkspace() {
  Object.assign(ws, { ...DEFAULT_WORKSPACE });
  persistSettings(cloneSettings(settings)).catch((error) => logError(t("saveFailed", errorText(error))));
  logInfo(t("msgWorkspaceReset"));
}

async function showAbout() {
  await ask({ kind: "about", version: appInfo.value.version, engineRunning: appInfo.value.engineRunning });
}

async function showShortcuts() {
  const rows = (Object.keys(SHORTCUTS) as ActionId[]).map((id) => ({ label: shortcutLabel(id), keys: SHORTCUTS[id] }));
  await ask({ kind: "shortcuts", rows });
}

function shortcutLabel(id: ActionId): string {
  const labels: Record<ActionId, string> = {
    newProject: t("newProject"),
    openProject: t("openProject"),
    save: t("save"),
    saveAs: t("saveAs"),
    undo: t("undo"),
    redo: t("redo"),
    cut: t("cut"),
    copy: t("copy"),
    paste: t("paste"),
    duplicate: t("duplicate"),
    delete: t("delete"),
    selectAll: t("selectAll"),
    playPause: t("playClipTitle"),
    escape: t("close"),
  };
  return labels[id];
}

function runAction(id: ActionId) {
  if (dialog.value || showSettings.value || showVoicebanks.value || showExtensions.value || showVoiceCatalog.value || showSpeech.value || showSinging.value || showElevenLabs.value || showProviders.value || showExportDialog.value || showDiagnostics.value) {
    if (id === "escape") closeTransient();
    return;
  }
  switch (id) {
    case "newProject":
      return void newProject();
    case "openProject":
      return void openProject();
    case "save":
      return void saveProject();
    case "saveAs":
      return void saveAsProject();
    case "undo":
      undo();
      return;
    case "redo":
      redo();
      return;
    case "cut":
      return cut();
    case "copy":
      return copy();
    case "paste":
      return paste();
    case "duplicate":
      return duplicateSelected();
    case "delete":
      return deleteSelected();
    case "selectAll":
      selectAllClips();
      return;
    case "playPause":
      return void togglePlayback();
    case "escape":
      closeTransient();
      return;
  }
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === " " && event.target instanceof HTMLElement && event.target.closest(".fx-panel button, .fx-panel input, .fx-panel select, .fx-panel summary")) return;
  dispatchShortcut(event, runAction, settings.shortcuts);
}

/* ---------- voices ---------- */

async function loadVoices(refresh: boolean) {
  voices.value = await invoke<Voice[]>("list_voices", { refresh });
  if (!voices.value.some((item) => item.id === selectedVoice.value)) selectedVoice.value = voices.value[0]?.id ?? "";
}

async function refreshVoices() {
  try {
    await loadVoices(true);
    logInfo(t("msgVoicesRefreshed", voices.value.length));
  } catch (error) {
    logError(t("logError", errorText(error)));
  }
}

async function openVoicesFolder() {
  try {
    const folder = await invoke<string>("get_voices_dir");
    logInfo(t("msgVoicesFolder", folder));
    await revealItemInDir(folder);
  } catch (error) {
    logError(t("logError", errorText(error)));
  }
}

watch(
  () => doc.selectedTrack,
  () => {
    const track = selectedTrackObject();
    if (track?.type === "voice" && track.voiceId && voices.value.some((item) => item.id === track.voiceId)) {
      selectedVoice.value = track.voiceId;
    }
  },
);

/* ---------- context menus ---------- */

const SEP: MenuItem = { separator: true };

function addTrackItems(): MenuItem[] {
  return TRACK_TYPES.map((type) => ({ label: trackTypeLabel(type), action: () => addTrackOf(type) }));
}

function openAddTrackMenu(x: number, y: number) {
  showContextMenu(x, y, addTrackItems());
}

function playFrom(time: number) {
  stopPlayback();
  doc.playhead = time;
  void togglePlayback();
}

function zoomItems(): MenuItem[] {
  return [
    { label: t("zoomIn"), action: () => setZoom(ws.pxPerSec * 1.25) },
    { label: t("zoomOut"), action: () => setZoom(ws.pxPerSec / 1.25) },
    { label: t("zoomFit"), action: zoomFit },
  ];
}

function clipEditItems(): MenuItem[] {
  const hasClips = doc.selectedClips.length > 0;
  return [
    { label: t("cut"), shortcut: SHORTCUTS.cut, disabled: !hasClips, action: cut },
    { label: t("copy"), shortcut: SHORTCUTS.copy, disabled: !hasClips, action: copy },
    { label: t("duplicate"), shortcut: SHORTCUTS.duplicate, disabled: !hasClips, action: duplicateSelected },
    { label: t("delete"), shortcut: SHORTCUTS.delete, disabled: !hasClips, danger: true, action: deleteSelected },
  ];
}

function trackMenu(track: Track): MenuItem[] {
  const list = doc.project.tracks;
  const index = list.indexOf(track);
  const heights: [TrackHeight, string][] = [
    ["compact", t("heightCompact")],
    ["normal", t("heightNormal")],
    ["large", t("heightLarge")],
  ];
  const items: MenuItem[] = [
    { label: t("trackProperties"), action: renameSelectedTrack },
    { label: t("effects"), action: () => openTrackEffects(track.id) },
    {
      label: t("trackColor"),
      submenu: [
        { palette: { colors: TRACK_PALETTE, current: track.color, pick: (color) => setTrackColor(track.id, color) } },
      ],
    },
    {
      label: t("trackHeight"),
      submenu: heights.map(([height, label]) => ({
        label,
        checked: track.height === height,
        action: () => setTrackHeight(track.id, height),
      })),
    },
  ];
  if (track.type === "voice" && voices.value.length > 0) {
    items.push({
      label: t("trackVoiceMenu"),
      submenu: voices.value.map((voice) => ({
        label: voice.name,
        checked: track.voiceId === voice.id,
        action: () => {
          setTrackVoice(track.id, voice.id);
          selectedVoice.value = voice.id;
        },
      })),
    });
  }
  items.push(
    SEP,
    { label: t("mute"), checked: track.muted, action: () => toggleTrackFlag(track.id, "muted") },
    { label: t("solo"), checked: track.solo, action: () => toggleTrackFlag(track.id, "solo") },
  );
  if (list.some((item) => item.solo)) items.push({ label: t("clearSolo"), action: clearSolo });
  items.push(
    SEP,
    {
      label: t("selectTrackClips"),
      disabled: track.clips.length === 0,
      action: () => (doc.selectedClips = track.clips.map((clip) => clip.id)),
    },
    { label: t("clearTrack"), disabled: track.clips.length === 0, danger: true, action: () => clearTrack(track.id) },
    SEP,
    { label: t("addTrack"), submenu: addTrackItems() },
    { label: t("duplicateTrack"), action: () => duplicateTrack(track.id) },
    { label: t("moveUp"), disabled: index <= 0, action: () => moveTrack(track.id, -1) },
    { label: t("moveDown"), disabled: index < 0 || index >= list.length - 1, action: () => moveTrack(track.id, 1) },
    SEP,
    { label: t("deleteTrack"), danger: true, action: deleteSelectedTrack },
  );
  return items;
}

async function revealClip(path: string) {
  try {
    await revealItemInDir(path);
  } catch (error) {
    logError(t("logError", errorText(error)));
  }
}

function clipMenu(trackId: string, clipId: string): MenuItem[] {
  const clip = allClips().find((item) => item.id === clipId);
  if (!clip) return [];
  const canPaste = doc.clipboard.length > 0 && acceptsClips(doc.project.tracks.find((item) => item.id === trackId)?.type ?? "midi");
  const text = clip.text;
  return [
    { label: t("playFromHere"), action: () => playFrom(clip.start) },
    SEP,
    ...clipEditItems().slice(0, 2),
    { label: t("paste"), shortcut: SHORTCUTS.paste, disabled: !canPaste, action: () => paste({ trackId }) },
    ...clipEditItems().slice(2),
    SEP,
    {
      label: t("copyClipText"),
      disabled: !text,
      action: () => void navigator.clipboard.writeText(text ?? "").catch((error) => logError(t("logError", errorText(error)))),
    },
    { label: t("revealInFolder"), action: () => void revealClip(clip.path) },
  ];
}

function laneMenu(trackId: string, time: number): MenuItem[] {
  const track = doc.project.tracks.find((item) => item.id === trackId);
  if (!track) return [];
  return [
    {
      label: t("paste"),
      shortcut: SHORTCUTS.paste,
      disabled: doc.clipboard.length === 0 || !acceptsClips(track.type),
      action: () => paste({ trackId, time }),
    },
    SEP,
    { label: t("setPlayheadHere"), action: () => (doc.playhead = time) },
    { label: t("playFromHere"), action: () => playFrom(time) },
    SEP,
    {
      label: t("selectTrackClips"),
      disabled: track.clips.length === 0,
      action: () => (doc.selectedClips = track.clips.map((clip) => clip.id)),
    },
    { label: t("addTrack"), submenu: addTrackItems() },
  ];
}

function rulerMenu(time: number): MenuItem[] {
  return [
    { label: t("setPlayheadHere"), action: () => (doc.playhead = time) },
    { label: t("playFromHere"), action: () => playFrom(time) },
    SEP,
    ...zoomItems(),
  ];
}

function emptyMenu(): MenuItem[] {
  return [
    { label: t("addTrack"), submenu: addTrackItems() },
    { label: t("paste"), shortcut: SHORTCUTS.paste, disabled: doc.clipboard.length === 0, action: () => paste() },
    { label: t("selectAll"), shortcut: SHORTCUTS.selectAll, disabled: allClips().length === 0, action: selectAllClips },
    SEP,
    ...zoomItems(),
  ];
}

function onArrangementContext(request: ArrangementContext & { x: number; y: number }) {
  let items: MenuItem[] = [];
  if (request.kind === "track") {
    const track = doc.project.tracks.find((item) => item.id === request.trackId);
    items = track ? trackMenu(track) : [];
  } else if (request.kind === "clip") items = clipMenu(request.trackId, request.clipId);
  else if (request.kind === "lane") items = laneMenu(request.trackId, request.time);
  else if (request.kind === "ruler") items = rulerMenu(request.time);
  else items = emptyMenu();
  showContextMenu(request.x, request.y, items);
}

/** Replaces the browser's own right-click menu (Reload, Inspect...). Text fields keep the native Cut/Copy/Paste menu. */
function onNativeContextMenu(event: MouseEvent) {
  if (isTextInput(event.target)) {
    hideContextMenu();
    return;
  }
  event.preventDefault();
}

const menus = computed<MenuDef[]>(() => [
  {
    label: t("file"),
    items: [
      { label: t("newProject"), shortcut: getShortcut("newProject", settings.shortcuts), action: newProject },
      { label: t("openProject"), shortcut: getShortcut("openProject", settings.shortcuts), action: openProject },
      {
        label: t("openRecent"),
        submenu: settings.recentProjects.length
          ? settings.recentProjects.map((path) => ({ label: baseName(path), action: () => openRecent(path) }))
          : [{ label: t("msgRecentEmpty"), disabled: true }],
      },
      { separator: true },
      { label: t("save"), shortcut: getShortcut("save", settings.shortcuts), action: saveProject },
      { label: t("saveAs"), shortcut: getShortcut("saveAs", settings.shortcuts), action: saveAsProject },
      { separator: true },
      { label: t("importAudio"), action: importAudio },
      { label: t("midiImport"), action: importMidiGlobal },
      { label: t("exportAudio"), action: () => (showExportDialog.value = true) },
      { separator: true },
      { label: t("exportBundle"), action: exportPortableBundle },
      { label: t("importBundle"), action: importPortableBundle },
      { separator: true },
      { label: t("closeProject"), action: closeProject },
      { label: t("exit"), action: requestClose },
    ],
  },
  {
    label: t("edit"),
    items: [
      { label: t("undo"), shortcut: getShortcut("undo", settings.shortcuts), disabled: !canUndo(), action: () => undo() },
      { label: t("redo"), shortcut: getShortcut("redo", settings.shortcuts), disabled: !canRedo(), action: () => redo() },
      { separator: true },
      { label: t("cut"), shortcut: getShortcut("cut", settings.shortcuts), action: cut },
      { label: t("copy"), shortcut: getShortcut("copy", settings.shortcuts), action: copy },
      { label: t("paste"), shortcut: getShortcut("paste", settings.shortcuts), action: paste },
      { label: t("duplicate"), shortcut: getShortcut("duplicate", settings.shortcuts), action: duplicateSelected },
      { label: t("delete"), shortcut: getShortcut("delete", settings.shortcuts), action: deleteSelected },
      { separator: true },
      { label: t("selectAll"), shortcut: getShortcut("selectAll", settings.shortcuts), action: selectAllClips },
      { separator: true },
      { label: t("keyboardShortcuts"), action: showShortcuts },
    ],
  },
  {
    label: t("object"),
    items: [
      {
        label: t("addTrack"),
        submenu: TRACK_TYPES.map((type) => ({ label: trackTypeLabel(type), action: () => addTrackOf(type) })),
      },
      { label: t("duplicateTrack"), action: duplicateSelected },
      { label: t("renameTrack"), action: renameSelectedTrack },
      { label: t("deleteTrack"), action: deleteSelectedTrack },
      { separator: true },
      { label: t("moveUp"), action: () => moveSelectedTrack(-1) },
      { label: t("moveDown"), action: () => moveSelectedTrack(1) },
      { label: t("trackProperties"), action: renameSelectedTrack },
      { separator: true },
      { label: t("effects"), disabled: !selectedTrackObject(), action: () => openTrackEffects() },
      { label: t("fxMaster"), action: openMasterEffects },
    ],
  },
  {
    label: t("view"),
    items: [
      { label: t("showTrackPanel"), checked: ws.trackPanel, action: () => setWorkspace("trackPanel") },
      { label: t("showPianoRoll"), checked: ws.pianoRoll, action: () => setWorkspace("pianoRoll") },
      { label: t("mixerTitle"), checked: showMixer.value, action: () => (showMixer.value = !showMixer.value) },
      { label: t("showTerminal"), checked: ws.terminal, action: () => setWorkspace("terminal") },
      { label: t("snap"), checked: snap.value, action: () => { snap.value = !snap.value; } },
      { separator: true },
      { label: t("zoomIn"), action: () => setZoom(ws.pxPerSec * 1.25) },
      { label: t("zoomOut"), action: () => setZoom(ws.pxPerSec / 1.25) },
      { label: t("zoomFit"), action: zoomFit },
      { separator: true },
      { label: t("fullscreen"), action: toggleFullscreen },
      { label: t("resetWorkspace"), action: resetWorkspace },
    ],
  },
  {
    label: t("settings"),
    items: [
      { label: t("preferences"), action: () => (showSettings.value = true) },
      { separator: true },
      { label: t("vcTitle"), action: () => (showVoiceCatalog.value = true) },
      { label: t("extensions"), action: () => (showExtensions.value = true) },
      { label: t("voicebankManager") + "...", action: () => (showVoicebanks.value = true) },
    ],
  },
  {
    label: t("help"),
    items: [
      { label: t("refreshVoices"), action: refreshVoices },
      { label: t("openVoicesFolder"), action: openVoicesFolder },
      { separator: true },
      { label: t("keyboardShortcuts"), action: showShortcuts },
      { label: t("diagnostics"), action: () => (showDiagnostics.value = true) },
      { separator: true },
      { label: t("about"), action: showAbout },
    ],
  },
]);

watchEffect(() => applySettings(settings));

onMounted(async () => {
  refreshInstruments().catch(error => logError(String(error)));
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("contextmenu", onNativeContextMenu, true);
  unlisteners.push(
    await listen<number>("synthesis-progress", (event) => (progress.value = event.payload)),
    await listen<string>("worker-log", (event) => logInfo(event.payload, "worker")),
  );
  await applyScale();
  unlisteners.push(await getCurrentWindow().onResized(() => void applyScale()));
  // Always take over closing: the window is closed by the Rust core (exit_app) after the unsaved-changes check.
  const closeUnlisten = await getCurrentWindow().onCloseRequested(async (event) => {
    event.preventDefault();
    await requestClose();
  });
  unlisteners.push(closeUnlisten);
  const settingsError = await loadSettings();
  if (settingsError) logError(t("logSettingsLoadFailed", settingsError));
  try {
    appInfo.value = await invoke<AppInfo>("get_app_info");
    await loadVoices(false);
    logInfo(t("logLoadedVoices", voices.value.length));
  } catch (error) {
    logError(t("logError", errorText(error)));
  }

  // Check for autosave crash recovery snapshot (respecting settings)
  let restoredFromAutosave = false;
  if (settings.general.restoreAutosave) {
    try {
      const recovery = await invoke<{ content: string; originalPath: string | null; savedAt: number } | null>("load_autosave");
      if (recovery?.content) {
        const choice = await ask<string>({
          kind: "message",
          title: t("recoveryTitle"),
          message: t("recoveryMessage"),
          buttons: [
            { id: "restore", label: t("recoveryRestore"), primary: true },
            { id: "discard", label: t("recoveryDiscard"), danger: true },
          ],
        });
        if (choice === "restore") {
          resetProject(parseProject(recovery.content), recovery.originalPath);
          restoredFromAutosave = true;
        } else {
          await invoke("clear_autosave");
        }
      }
    } catch {
      // ignore autosave errors on startup
    }
  }

  // Restore last project if enabled and nothing recovered from autosave
  if (!restoredFromAutosave && settings.general.startupBehavior === "restoreLast" && settings.recentProjects.length > 0) {
    const last = settings.recentProjects[0];
    if (last) void loadProject(last);
  }

  restartAutosaveTimer();
});

onUnmounted(() => {
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("contextmenu", onNativeContextMenu, true);
  window.removeEventListener("pointermove", onSpotlightMove);
  document.removeEventListener("pointerleave", onSpotlightLeave);
  if (spotlightRaf) cancelAnimationFrame(spotlightRaf);
  window.clearTimeout(persistTimer);
  window.clearInterval(autosaveTimer);
  unlisteners.forEach((unlisten) => unlisten());
  stopPlayback();
});
</script>

<template>
  <div class="app" :style="{ '--term-w': `${ws.terminalWidth}px`, '--bottom-h': `${ws.bottomHeight}px` }">
    <!-- Top Menu Bar with Logo, Menus & Providers Hub -->
    <MenuBar :menus="menus" :providers-label="t('providers')" :providers-active="showProviders" @open-providers="showProviders = true" />

    <!-- Transport Bar — Android Material 3 Expressive (M3E) on Matte Frosted Glass -->
    <header class="transport-panel">
      <!-- Stop, Play/Pause, Loop — Connected M3E Group -->
      <div class="m3e-group transport-group">
        <button class="transport-btn stop" :title="t('stopTitle')" :aria-label="t('stopTitle')" @click="stopAndRewind">
          <M3Icon name="stop" :size="15" />
        </button>
        <button
          class="transport-btn play"
          :class="{ playing }"
          :title="t('playPauseLabel') + ' (Space)'"
          :aria-label="t('playPauseLabel')"
          @click="togglePlayback"
        >
          <M3Icon :name="playing ? 'pause' : 'play'" :size="18" />
        </button>
        <button
          class="transport-btn loop"
          :class="{ active: doc.loop }"
          :aria-pressed="doc.loop"
          :title="t('loop')"
          :aria-label="t('loop')"
          @click="doc.loop = !doc.loop"
        >
          <M3Icon name="loop" :size="16" />
        </button>
      </div>

      <div class="transport-separator"></div>

      <!-- Time readout pill -->
      <div class="time-display-box">
        <div class="time-val">{{ timeFormatted }}</div>
        <div class="pos-val">{{ barBeatFormatted }}</div>
      </div>

      <!-- Tempo, Signature, Speed, Marker -->
      <div class="transport-params">
        <label class="param-pill">
          <span class="param-label">{{ t('singTempo') }}</span>
          <input
            :value="doc.project.tempo"
            @change="changeTempo"
            type="number"
            min="30"
            max="300"
            class="param-input"
          />
        </label>
        <label class="param-pill sig-pill">
          <span class="param-label">{{ t('sigShort') }}</span>
          <select class="param-select" :aria-label="t('timeSignature')" :value="timeSigValue" @change="changeTimeSignature">
            <option v-for="sig in TIME_SIG_OPTIONS" :key="`${sig[0]}/${sig[1]}`" :value="`${sig[0]}/${sig[1]}`">
              {{ sig[0] }}/{{ sig[1] }}
            </option>
          </select>
        </label>
        <button
          class="param-pill speed-btn m3e-btn"
          :title="t('speed')"
          @click="doc.speed = doc.speed === 1 ? 1.5 : doc.speed === 1.5 ? 0.5 : 1"
        >
          <span class="param-val">{{ doc.speed || 1 }}×</span>
        </button>
        <button class="transport-btn icon m3e-btn" :title="t('addMarker')" :aria-label="t('addMarker')" @click="promptAddMarker">
          <M3Icon name="flag" :size="15" />
        </button>
      </div>

      <div class="transport-separator"></div>

      <!-- Metronome & Count-in — Connected M3E Toggle Group -->
      <div class="m3e-group transport-group">
        <button
          class="transport-btn toggle"
          :class="{ active: doc.metronome }"
          :aria-pressed="doc.metronome"
          title="Metronome clicks on beats"
          @click="doc.metronome = !doc.metronome"
        >
          <M3Icon name="metronome" :size="14" />
          <span class="btn-label">{{ t('metronome') }}</span>
        </button>
        <button
          class="transport-btn toggle"
          :class="{ active: doc.countIn }"
          :aria-pressed="doc.countIn"
          title="Count-in 1 bar before play"
          @click="doc.countIn = !doc.countIn"
        >
          <M3Icon name="timer" :size="14" />
          <span class="btn-label">{{ t('countIn') }}</span>
        </button>
      </div>

      <div class="transport-separator"></div>

      <!-- Undo / Redo — Connected M3E Icon Group -->
      <div class="m3e-group transport-group">
        <button class="transport-btn icon" :disabled="!canUndo()" title="Undo (Ctrl+Z)" aria-label="Undo" @click="undo">
          <M3Icon name="undo" :size="16" />
        </button>
        <button class="transport-btn icon" :disabled="!canRedo()" title="Redo (Ctrl+Y)" aria-label="Redo" @click="redo">
          <M3Icon name="redo" :size="16" />
        </button>
      </div>

      <div class="transport-separator"></div>

      <!-- Master volume — Android 16 M3E thick pill slider -->
      <div class="master-volume-box">
        <M3Icon name="volume" :size="15" class="vol-icon" />
        <input
          type="range"
          min="0"
          max="1"
          step="0.01"
          :value="doc.masterVolume ?? 0.8"
          :aria-label="t('volume')"
          class="master-slider"
          @input="onMasterVolumeChange"
        />
      </div>
      <div class="master-effects-action">
        <button
          class="transport-btn fx-pill m3e-btn"
          :class="{ active: hasActiveEffects(doc.project.masterEffects), 'fx-bypassed': doc.project.masterEffects?.bypass }"
          :aria-label="t('fxMaster')"
          :title="t('fxMaster')"
          :aria-expanded="fxTarget === 'master'"
          @click="openMasterEffects"
        >FX</button>
      </div>

      <div class="spacer"></div>

      <div class="studio-actions">
        <div class="m3e-group studio-group">
          <button class="btn-tonal" @click="showSpeech = true">
            <M3Icon name="mic" :size="15" />
            <span>{{ t("speechTitle") }}</span>
          </button>
          <button class="btn-tonal" @click="showSinging = true">
            <M3Icon name="music" :size="15" />
            <span>{{ t("singTitle") }}</span>
          </button>
        </div>
        <button class="btn-export m3e-btn" title="Export song to WAV audio" @click="openExport">
          <M3Icon name="export" :size="15" />
          <span>{{ t('export') }}</span>
        </button>
      </div>
    </header>

    <div class="work-area" :class="{ 'fx-open': effectsOpen }">
      <div class="work-editor">
        <main class="arrange">
          <Arrangement
            :px-per-sec="ws.pxPerSec"
            :track-panel="ws.trackPanel"
            :track-panel-width="ws.trackPanelWidth"
            :tool="tool"
            :snap="snap"
            :grid-sec="gridSec"
            @track-dblclick="editTrackFromHeader"
            @head-resize="onHeadResize"
            @head-resize-end="persistWorkspace"
            @context="onArrangementContext"
            @add-track-menu="openAddTrackMenu"
            @zoom="setZoom"
            @track-effects="openTrackEffects"
            @seek-start="startSeek"
            @seek-end="finishSeek"
          />
        </main>

        <Splitter direction="y" @move="onBottomResize" @end="persistWorkspace" />

        <section class="bottom">
          <MixerPanel
            v-if="showMixer"
            class="piano-pane"
            :active-meter="meter"
            :track-meters="trackMeters"
            :master-stereo="masterStereo"
            :master-mono="masterMono"
            @toggle-mono="masterMono = !masterMono"
            @add-track="addTrackOf"
            @open-track-fx="openTrackEffects"
            @open-master-fx="openMasterEffects"
            @close="showMixer = false"
          />
          <PianoRoll
            v-else-if="ws.pianoRoll"
            class="piano-pane"
            @sing="id => { doc.selectedClips = [id]; showSinging = true; }"
            :tempo="doc.project.tempo || 120"
          />
          <Splitter v-if="(showMixer || ws.pianoRoll) && ws.terminal" direction="x" @move="onTermResize" @end="persistWorkspace" />
          <Terminal
            v-show="ws.terminal"
            class="term-pane"
            @hide="ws.terminal = false"
          />
        </section>
      </div>
      <TrackEffects v-show="effectsOpen" :open="effectsOpen" :track="currentFxTrack" :playing="playing" :busy="renderingPreview" :meter="meter"
        @monitor="fxEffectId = $event" @audition="renderPreview(playing)" @close="fxTarget = null" />
    </div>

    <VoicebankManager v-if="showVoicebanks" @close="showVoicebanks = false" />
    <SpeechStudio v-if="showSpeech" @close="showSpeech = false" />
    <SingingStudio v-if="showSinging" @close="showSinging = false" />
    <ElevenLabsStudio v-if="showElevenLabs" @close="showElevenLabs = false" />
    <ProvidersDialog
      v-if="showProviders"
      @close="showProviders = false"
      @open-elevenlabs="showProviders = false; showElevenLabs = true"
      @open-singing="showProviders = false; showSinging = true"
      @open-speech="showProviders = false; showSpeech = true"
      @open-catalog="showProviders = false; showVoiceCatalog = true"
      @open-voicebanks="showProviders = false; showVoicebanks = true"
      @open-diagnostics="showProviders = false; showDiagnostics = true"
    />
    <ExportDialog v-if="showExportDialog" @close="showExportDialog = false" />
    <DiagnosticsDialog v-if="showDiagnostics" @close="showDiagnostics = false" />
    <VoiceCatalog v-if="showVoiceCatalog" @close="showVoiceCatalog = false" @installed="refreshVoices" @singing="showVoiceCatalog = false; showSinging = true" />
    <ExtensionsDialog v-if="showExtensions" @close="showExtensions = false" />
    <div v-if="spotlightEnabled" class="cursor-spotlight" aria-hidden="true"></div>
    <SettingsDialog
      v-if="showSettings"
      @close="showSettings = false"
      @saved="showSettings = false"
      @open-voicebanks="showSettings = false; showVoicebanks = true"
      @open-elevenlabs="showSettings = false; showElevenLabs = true"
      @open-singing="showSettings = false; showSinging = true"
      @open-catalog="showSettings = false; showVoiceCatalog = true"
      @open-diagnostics="showSettings = false; showDiagnostics = true"
      @open-extensions="showSettings = false; showExtensions = true"
      @reset-workspace="resetWorkspace"
    />
    <AppDialog v-if="dialog" :request="dialog.request" @done="dialog.resolve($event)" />
    <ContextMenu />
  </div>
</template>

<style>
:root {
  font-family: Inter, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
  color: var(--text);
  background-color: var(--background);
}

html,
body,
#app {
  height: 100%;
  margin: 0;
  padding: 0;
  background: var(--background);
}

body {
  overflow: hidden;
  -webkit-font-smoothing: antialiased;
}

:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

::-webkit-scrollbar {
  width: 8px;
  height: 8px;
}

::-webkit-scrollbar-track,
::-webkit-scrollbar-corner {
  background: transparent;
}

::-webkit-scrollbar-thumb {
  border-radius: 4px;
  background: rgba(255, 255, 255, 0.15);
}

::-webkit-scrollbar-thumb:hover {
  background: rgba(255, 255, 255, 0.3);
}

/* Base app layout matching .figcraft: 8px outer margins and 8px gaps */
.app {
  height: 100vh;
  box-sizing: border-box;
  padding: 8px;
  display: flex;
  flex-direction: column;
  gap: 8px;
  color: var(--text);
  overflow: hidden;
}

/* Transport panel — Android M3E on Matte Frosted Glass */
.transport-panel {
  height: 58px;
  flex: none;
  background: var(--m3-glass);
  backdrop-filter: blur(var(--m3-blur)) saturate(135%);
  -webkit-backdrop-filter: blur(var(--m3-blur)) saturate(135%);
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--m3-radius-panel);
  padding: 0 10px;
  display: flex;
  align-items: center;
  gap: 8px;
  box-sizing: border-box;
  box-shadow: var(--m3-shadow-panel);
  user-select: none;
}

.transport-group {
  display: inline-flex;
  align-items: center;
}

.transport-separator {
  width: 1px;
  height: 22px;
  background: var(--m3-outline-variant);
  flex: none;
}

.transport-btn {
  height: 36px;
  padding: 0 12px;
  gap: 6px;
  border: 1px solid transparent;
  background: var(--m3-surface-control);
  color: var(--text);
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  white-space: nowrap;
}

.transport-btn:hover:not(:disabled) {
  background: var(--m3-surface-control-hover);
}

.transport-btn.stop {
  width: 34px;
  padding: 0;
}

.transport-btn.play {
  width: 44px;
  padding: 0;
  background: var(--m3-primary);
  color: var(--m3-on-primary);
  font-weight: 700;
}

.transport-btn.play:hover {
  background: color-mix(in srgb, var(--accent) 88%, white 12%);
}

/* Signature M3E shape morph when playback is active */
.transport-btn.play.playing {
  border-radius: 12px !important;
  background: color-mix(in srgb, var(--accent) 86%, #e69d3b 14%);
}

.transport-btn.loop {
  width: 34px;
  padding: 0;
}

.transport-btn.toggle {
  padding: 0 11px;
}

.transport-btn.loop.active,
.transport-btn.toggle.active,
.transport-btn.fx-pill.active {
  background: var(--m3-tonal-bg);
  color: var(--m3-on-primary-container);
  border-color: color-mix(in srgb, var(--accent) 36%, transparent);
}

.transport-btn.icon {
  width: 34px;
  padding: 0;
}

.transport-btn.fx-pill {
  height: 36px;
  min-width: 38px;
  padding: 0 10px;
  font-size: 12px;
  font-weight: 600;
  letter-spacing: 0.02em;
}

.transport-btn:disabled {
  opacity: 0.34;
  cursor: default;
}

/* Time readout frosted pill */
.time-display-box {
  background: var(--m3-surface-recessed);
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--m3-radius-pill);
  padding: 0 13px;
  height: 36px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  font-variant-numeric: tabular-nums;
  flex: none;
  box-shadow: inset 0 1px 0 color-mix(in srgb, white 5%, transparent);
}

.time-val {
  font-size: 13.5px;
  font-weight: 600;
  color: var(--text);
  line-height: 1.1;
}

.pos-val {
  font-size: 9.5px;
  font-weight: 500;
  color: var(--m3-text-subtle);
  line-height: 1.15;
}

/* Timing pills: Tempo, Signature (unclipped!), Speed, Marker */
.transport-params {
  display: flex;
  align-items: center;
  gap: 4px;
  flex: none;
}

.param-pill {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 36px;
  padding: 0 10px;
  background: var(--m3-surface-control);
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--m3-radius-pill);
  box-sizing: border-box;
  cursor: text;
}

.param-pill.sig-pill {
  padding-inline: 10px 6px;
  cursor: pointer;
}

.param-pill.speed-btn {
  padding: 0 11px;
  border-color: var(--m3-outline-variant);
  color: var(--m3-on-primary-container);
  font: inherit;
  cursor: pointer;
}

.param-pill.speed-btn:hover {
  background: var(--m3-surface-control-hover);
}

.param-label {
  font-size: 10px;
  font-weight: 500;
  color: var(--m3-text-subtle);
  white-space: nowrap;
}

.param-val {
  font-size: 12px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

.param-input {
  width: 44px;
  height: 22px;
  background: transparent;
  border: none;
  color: var(--text);
  font: inherit;
  font-size: 12.5px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  padding: 0;
  text-align: center;
  outline: none;
}

.param-input::-webkit-inner-spin-button,
.param-input::-webkit-outer-spin-button {
  -webkit-appearance: none;
  margin: 0;
}

/* Fully unclipped time signature select with crisp SVG chevron */
.param-select {
  -webkit-appearance: none;
  appearance: none;
  min-width: 42px;
  height: 24px;
  padding: 0 18px 0 4px;
  border: none;
  background-color: transparent;
  background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='12' height='12' viewBox='0 0 24 24' fill='%23b5b5b5'%3E%3Cpath d='M7 10l5 5 5-5z'/%3E%3C/svg%3E");
  background-repeat: no-repeat;
  background-position: right 2px center;
  color: var(--text);
  font: inherit;
  font-size: 12.5px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  cursor: pointer;
  outline: none;
}

/* Master volume — Android 16 M3E thick pill slider */
.master-volume-box {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 102px;
  flex: none;
}

.vol-icon {
  color: var(--m3-text-muted);
}

.master-effects-action {
  flex: none;
  margin-inline-start: 4px;
  padding-inline-start: 8px;
  border-inline-start: 1px solid var(--m3-outline-variant);
}

.master-slider {
  flex: 1;
  min-width: 0;
}

.spacer {
  flex: 1;
}

.studio-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: none;
}

/* M3E Connected Tonal Pair for Speech & Singing */
.btn-tonal {
  height: 36px;
  padding: 0 12px;
  gap: 6px;
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-tonal-bg);
  color: var(--text);
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  white-space: nowrap;
  display: inline-flex;
  align-items: center;
  cursor: pointer;
}

.btn-tonal:hover {
  background: var(--m3-tonal-bg-hover);
  border-color: color-mix(in srgb, var(--accent) 34%, transparent);
}

/* Single M3E Filled Primary Pill for Export */
.btn-export {
  height: 36px;
  padding: 0 16px;
  border: none;
  background: var(--m3-primary);
  color: var(--m3-on-primary);
  font: inherit;
  font-size: 12.5px;
  font-weight: 600;
  white-space: nowrap;
  cursor: pointer;
}

.btn-export:hover {
  background: color-mix(in srgb, var(--accent) 88%, white 12%);
}

/* Compact 1280px safeguard so Russian labels & Export never clip */
@media (max-width: 1380px) {
  .transport-panel {
    gap: 5px;
    padding: 0 8px;
  }
  .param-pill .param-label {
    display: none;
  }
  .param-pill {
    padding: 0 8px;
  }
  .param-pill.sig-pill {
    padding-inline: 8px 4px;
  }
  .transport-btn.toggle {
    padding: 0 8px;
  }
  .btn-tonal {
    padding: 0 10px;
  }
  .btn-export {
    padding: 0 12px;
  }
  .master-volume-box {
    width: 78px;
  }
}

/* Arrangement Middle Section */
.work-area, .work-editor { display: flex; flex: 1; min-height: 0; min-width: 0; }
.work-editor { flex-direction: column; gap: 8px; }
.fx-bypassed { text-decoration: line-through; }
.fx-open .term-pane { max-width: 55%; }
.arrange {
  flex: 1;
  min-height: 0;
  background: var(--m3-glass);
  backdrop-filter: blur(var(--m3-blur)) saturate(135%);
  -webkit-backdrop-filter: blur(var(--m3-blur)) saturate(135%);
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--m3-radius-panel);
  box-shadow: var(--m3-shadow-panel);
  overflow: hidden;
}

/* Bottom Section */
.bottom {
  display: flex;
  height: var(--bottom-h);
  min-height: 160px;
  gap: 8px;
}

.piano-pane {
  flex: 1;
  min-width: 0;
  height: 100%;
}

.term-pane {
  width: var(--term-w);
  flex: none;
  height: 100%;
}
</style>
