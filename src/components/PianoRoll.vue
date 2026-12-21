<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import {
  addNoteToActiveClip,
  beginChange,
  deleteNoteFromActiveClip,
  deleteNotesFromActiveClip,
  doc,
  mutate,
  newId,
  getActiveClip,
  selectedTrackObject,
  setSelectedNotes,
  toggleNoteSelection,
  trackOf,
  updateNoteInActiveClip,
  type Note,
} from "../project";
import { isBlackKey, noteName } from "../instruments";
import { instrumentPlugins } from "../extensions";
import { previewTrackNote } from "../notePreview";
import { PPQ, beatsToTicks, quantizeBeats, ticksToBeats } from "../timing";
import { t } from "../i18n";
import { settings } from "../settings";
import M3Icon from "./M3Icon.vue";

defineProps<{
  tempo?: number;
}>();

const emit = defineEmits<{
  selectNote: [id: string];
  sing: [clipId: string];
}>();

const instrumentKinds = ["vocal", "piano", "electric", "bass", "guitar", "drums", "organ", "synth", "strings"] as const;
function setInstrument(event: Event) {
  const track = activeTrack.value;
  if (track) mutate(() => { track.instrument = (event.target as HTMLSelectElement).value as typeof instrumentKinds[number]; });
}

// Tool state initialized from Settings
const tool = ref<"select" | "draw" | "erase">("select");
const snap = ref(settings.workspace.defaultSnap ?? true);
const snapDivision = ref<number>(settings.workspace.snapDivision || 16); // 4 = 1/4, 8 = 1/8, 16 = 1/16, 32 = 1/32
const snapOptions = [4, 8, 16, 32];

// Zoom state
const pxPerBeat = ref(60);
const rowHeight = ref(20);

// Piano keys range: C2 (36) to C7 (96) -> 61 keys (matches SingingScore)
const MIN_MIDI = 36;
const MAX_MIDI = 96;
const totalKeys = MAX_MIDI - MIN_MIDI + 1;
const pianoMidis = computed(() =>
  Array.from({ length: totalKeys }, (_, index) => MAX_MIDI - index),
);

const TOTAL_BARS = 32;
const beatsPerBar = computed(() => Math.max(1, doc.project.timeSignature?.[0] ?? 4));
const totalBeats = computed(() => {
  const maxNoteEnd = notes.value.reduce((m, n) => Math.max(m, n.start + n.duration), 0);
  return Math.max(TOTAL_BARS * beatsPerBar.value, Math.ceil(maxNoteEnd / beatsPerBar.value + 4) * beatsPerBar.value);
});
const totalBars = computed(() => Math.ceil(totalBeats.value / beatsPerBar.value));
const gridWidth = computed(() => totalBeats.value * pxPerBeat.value);
const gridHeight = computed(() => totalKeys * rowHeight.value);

const gridScrollEl = ref<HTMLElement | null>(null);
const keysEl = ref<HTMLElement | null>(null);
const laneScrollEl = ref<HTMLElement | null>(null);

// Active clip & notes
const activeClip = computed(() => getActiveClip());
const activeTrack = computed(() => (activeClip.value ? trackOf(activeClip.value.id) : undefined) ?? selectedTrackObject() ?? doc.project.tracks[0]);
const trackColor = computed(() =>
  settings.workspace.noteColorMode === "accent"
    ? settings.theme.colors.accent
    : activeTrack.value?.color || "#ff5c7a",
);
const notes = computed<Note[]>(() => activeClip.value?.notes ?? []);
const selectedNote = computed(() => notes.value.find(note => note.id === doc.selectedNote));
const selectedIdSet = computed(() => {
  const set = new Set(doc.selectedNotes);
  if (doc.selectedNote) set.add(doc.selectedNote);
  return set;
});
const selectedNotesList = computed(() => notes.value.filter(n => selectedIdSet.value.has(n.id)));

// Expression lane
type LaneTab = "none" | "velocity" | "vibrato" | "portamento" | "phonemes" | "pitchbend";
const laneTab = ref<LaneTab>("none");
const statusNote = ref("");
let noteClipboard: Omit<Note, "id">[] = [];

function showStatus(msg: string) {
  statusNote.value = msg;
  window.setTimeout(() => {
    if (statusNote.value === msg) statusNote.value = "";
  }, 3000);
}

function isSelected(noteId: string): boolean {
  return selectedIdSet.value.has(noteId);
}

function changeVelocity(event: Event) {
  const input = event.target as HTMLInputElement;
  const note = selectedNote.value;
  if (!note) return;
  const value = input.valueAsNumber;
  if (!Number.isInteger(value) || value < 0 || value > 127) {
    input.value = String(Math.round(note.velocity * 127));
    return;
  }
  const velocity = value / 127;
  if (note.velocity !== velocity) {
    mutate(() => {
      if (selectedNotesList.value.length > 1) {
        for (const n of selectedNotesList.value) n.velocity = velocity;
      } else {
        note.velocity = velocity;
      }
    });
    void previewTrackNote(activeTrack.value, note.midi, note.lyric, velocity);
  }
}

function updateSelectedVibrato(field: "depth" | "rate" | "delay", value: number) {
  if (!selectedNote.value || !Number.isFinite(value)) return;
  mutate(() => {
    for (const n of selectedNotesList.value) {
      const vib = n.vibrato ?? { depth: 0, rate: 5.5, delay: 0.1 };
      n.vibrato = { ...vib, [field]: value };
    }
  });
}

function updateSelectedPortamento(value: number) {
  if (!selectedNote.value || !Number.isFinite(value)) return;
  mutate(() => {
    for (const n of selectedNotesList.value) {
      n.portamento = Math.max(0, Math.min(1, value));
    }
  });
}

function updateSelectedPhonemes(value: string) {
  if (!selectedNote.value) return;
  mutate(() => {
    selectedNote.value!.phonemes = value.trim() || undefined;
  });
}

function addPitchBendPoint(event: PointerEvent) {
  const clip = activeClip.value;
  if (!clip) return;
  const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
  const x = event.clientX - rect.left;
  const y = event.clientY - rect.top;
  const beat = xToBeat(x, false);
  const semitones = Math.max(-12, Math.min(12, ((0.5 - y / rect.height) * 24)));
  mutate(() => {
    clip.curves = clip.curves ?? {};
    const list = clip.curves.pitchBend ?? [];
    list.push({ time: Number(beat.toFixed(4)), value: Number(semitones.toFixed(2)) });
    list.sort((a, b) => a.time - b.time);
    clip.curves.pitchBend = list;
  });
}

function clearPitchBend() {
  const clip = activeClip.value;
  if (!clip?.curves?.pitchBend) return;
  mutate(() => {
    delete clip.curves!.pitchBend;
  });
}

const pitchBendPoints = computed(() => activeClip.value?.curves?.pitchBend ?? []);
const pitchBendPath = computed(() => {
  const pts = pitchBendPoints.value;
  if (!pts.length) return "";
  return pts
    .map((p, idx) => `${idx === 0 ? "M" : "L"} ${beatToX(p.time)} ${40 - (p.value / 12) * 34}`)
    .join(" ");
});

function onVelocityBarPointerDown(event: PointerEvent, note: Note) {
  const target = event.currentTarget as HTMLElement;
  const parent = target.parentElement;
  if (!parent) return;
  beginChange();
  const update = (e: PointerEvent) => {
    const rect = parent.getBoundingClientRect();
    const norm = Math.max(0, Math.min(1, 1 - (e.clientY - rect.top) / Math.max(1, rect.height)));
    note.velocity = Math.round(norm * 127) / 127;
  };
  update(event);
  const onUp = () => {
    window.removeEventListener("pointermove", update);
    window.removeEventListener("pointerup", onUp);
  };
  window.addEventListener("pointermove", update);
  window.addEventListener("pointerup", onUp);
}

// Quantize selected notes (or all notes in active clip) using PPQ = 960
function quantizeNotes() {
  const clip = activeClip.value;
  if (!clip?.notes?.length) return;
  const targets = selectedNotesList.value.length > 0 ? selectedNotesList.value : clip.notes;
  const minDur = ticksToBeats(Math.max(60, Math.round((PPQ * 4) / snapDivision.value)));
  mutate(() => {
    for (const n of targets) {
      n.start = Math.max(0, quantizeBeats(n.start, snapDivision.value));
      n.duration = Math.max(minDur, quantizeBeats(n.duration, snapDivision.value));
    }
  });
  showStatus(t("prQuantized", targets.length));
}

function zoomH(factor: number) {
  pxPerBeat.value = Math.round(Math.max(20, Math.min(240, pxPerBeat.value * factor)));
}

function zoomV(delta: number) {
  rowHeight.value = Math.max(14, Math.min(32, rowHeight.value + delta));
}

// Note editing / dragging / marquee state
const editingNoteId = ref<string | null>(null);
const editingLyric = ref("");
const lyricInputEl = ref<HTMLInputElement | null>(null);

const marquee = ref<{ x: number; y: number; w: number; h: number } | null>(null);

let dragging: {
  type: "move" | "resize";
  items: { note: Note; origStart: number; origDuration: number; origMidi: number }[];
  startX: number;
  startY: number;
  changed: boolean;
} | null = null;

function playKey(midi: number) {
  void previewTrackNote(activeTrack.value, midi);
}

function beatToX(beat: number): number {
  return beat * pxPerBeat.value;
}

function xToBeat(x: number, useSnap = true): number {
  const rawBeat = Math.max(0, x / pxPerBeat.value);
  if (!useSnap || !snap.value) return rawBeat;
  return quantizeBeats(rawBeat, snapDivision.value);
}

function midiToY(midi: number): number {
  return (MAX_MIDI - midi) * rowHeight.value;
}

function yToMidi(y: number): number {
  const index = Math.floor(y / rowHeight.value);
  return Math.max(MIN_MIDI, Math.min(MAX_MIDI, MAX_MIDI - index));
}

function onGridScroll(event: Event) {
  const target = event.target as HTMLElement;
  if (keysEl.value) keysEl.value.scrollTop = target.scrollTop;
  if (laneScrollEl.value) laneScrollEl.value.scrollLeft = target.scrollLeft;
}

function onGridWheel(event: WheelEvent) {
  if (event.ctrlKey) {
    event.preventDefault();
    zoomH(event.deltaY < 0 ? 1.15 : 0.87);
  } else if (event.altKey) {
    event.preventDefault();
    zoomV(event.deltaY < 0 ? 2 : -2);
  }
}

// Piano Playhead X position (based on doc.playhead in seconds)
const bpm = computed(() => doc.project.tempo || 120);
const playheadBeat = computed(() => {
  const beatsPerSec = bpm.value / 60;
  const clipStartSec = activeClip.value?.start ?? 0;
  return Math.max(0, doc.playhead - clipStartSec) * beatsPerSec;
});
const playheadX = computed(() => beatToX(playheadBeat.value));

function onGridPointerDown(event: PointerEvent) {
  if (editingNoteId.value) finishEditLyric();
  const canvas = event.currentTarget as HTMLElement;
  const rect = canvas.getBoundingClientRect();
  const clickX = event.clientX - rect.left;
  const clickY = event.clientY - rect.top;
  const midi = yToMidi(clickY);
  const startBeat = xToBeat(clickX, true);

  if (tool.value === "draw") {
    const defaultDuration = 4 / snapDivision.value;
    const newNote = addNoteToActiveClip({
      midi,
      start: startBeat,
      duration: defaultDuration,
      lyric: "la",
      velocity: 1,
    });
    void previewTrackNote(activeTrack.value, midi);
    if (newNote) {
      setSelectedNotes([newNote.id]);
    }
    return;
  }

  if (tool.value === "select") {
    if (!event.shiftKey) setSelectedNotes([]);
    const startX = clickX;
    const startY = clickY;
    marquee.value = { x: startX, y: startY, w: 0, h: 0 };

    const onMove = (e: PointerEvent) => {
      const r = canvas.getBoundingClientRect();
      const curX = e.clientX - r.left;
      const curY = e.clientY - r.top;
      marquee.value = {
        x: Math.min(startX, curX),
        y: Math.min(startY, curY),
        w: Math.abs(curX - startX),
        h: Math.abs(curY - startY),
      };
    };

    const onUp = () => {
      if (marquee.value && (marquee.value.w > 4 || marquee.value.h > 4)) {
        const m = marquee.value;
        const hits = notes.value
          .filter((n) => {
            const nx = beatToX(n.start);
            const nw = Math.max(14, beatToX(n.duration));
            const ny = midiToY(n.midi);
            const nh = rowHeight.value;
            return nx < m.x + m.w && nx + nw > m.x && ny < m.y + m.h && ny + nh > m.y;
          })
          .map((n) => n.id);
        setSelectedNotes(event.shiftKey ? [...doc.selectedNotes, ...hits] : hits);
      }
      marquee.value = null;
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }
}

function onNotePointerDown(event: PointerEvent, note: Note, isResize = false) {
  event.stopPropagation();

  if (tool.value === "erase") {
    deleteNoteFromActiveClip(note.id);
    return;
  }

  if (event.shiftKey) {
    toggleNoteSelection(note.id);
    emit("selectNote", note.id);
    return;
  }

  if (!isSelected(note.id)) {
    setSelectedNotes([note.id]);
  }
  emit("selectNote", note.id);
  void previewTrackNote(activeTrack.value, note.midi, note.lyric, note.velocity);

  const items = selectedNotesList.value.map((n) => ({
    note: n,
    origStart: n.start,
    origDuration: n.duration,
    origMidi: n.midi,
  }));

  dragging = {
    type: isResize ? "resize" : "move",
    items: items.length > 0 ? items : [{ note, origStart: note.start, origDuration: note.duration, origMidi: note.midi }],
    startX: event.clientX,
    startY: event.clientY,
    changed: false,
  };

  const onPointerMove = (e: PointerEvent) => {
    if (!dragging) return;
    const deltaX = e.clientX - dragging.startX;
    const deltaY = e.clientY - dragging.startY;
    if (!dragging.changed && (Math.abs(deltaX) > 2 || Math.abs(deltaY) > 2)) {
      beginChange();
      dragging.changed = true;
    }
    if (!dragging.changed) return;

    const deltaBeats = deltaX / pxPerBeat.value;
    const step = snap.value ? 4 / snapDivision.value : 0.05;

    if (dragging.type === "resize") {
      for (const item of dragging.items) {
        const raw = Math.max(step, item.origDuration + deltaBeats);
        const dur = snap.value ? quantizeBeats(raw, snapDivision.value) : raw;
        item.note.duration = Math.max(step, dur);
      }
    } else {
      const snappedDeltaBeats = snap.value ? Math.round(deltaBeats / step) * step : deltaBeats;
      const deltaMidi = -Math.round(deltaY / rowHeight.value);
      for (const item of dragging.items) {
        item.note.start = Math.max(0, item.origStart + snappedDeltaBeats);
        item.note.midi = Math.max(MIN_MIDI, Math.min(MAX_MIDI, item.origMidi + deltaMidi));
      }
    }
  };

  const onPointerUp = () => {
    dragging = null;
    window.removeEventListener("pointermove", onPointerMove);
    window.removeEventListener("pointerup", onPointerUp);
  };

  window.addEventListener("pointermove", onPointerMove);
  window.addEventListener("pointerup", onPointerUp);
}

function setLyricInput(el: unknown) {
  lyricInputEl.value = el instanceof HTMLInputElement ? el : null;
}

function startEditLyric(note: Note) {
  editingNoteId.value = note.id;
  editingLyric.value = note.lyric || "la";
  nextTick(() => {
    lyricInputEl.value?.focus();
    lyricInputEl.value?.select();
  });
}

function finishEditLyric() {
  if (editingNoteId.value) {
    updateNoteInActiveClip(editingNoteId.value, { lyric: editingLyric.value.trim() });
    editingNoteId.value = null;
  }
}

function onRollKeydown(event: KeyboardEvent) {
  const tag = (event.target as HTMLElement | null)?.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
  if (!activeClip.value) return;

  const ctrl = event.ctrlKey || event.metaKey;
  if (ctrl && event.key.toLowerCase() === "a") {
    event.preventDefault();
    event.stopPropagation();
    setSelectedNotes(notes.value.map((n) => n.id));
    return;
  }
  if (ctrl && event.key.toLowerCase() === "c" && selectedNotesList.value.length > 0) {
    event.preventDefault();
    event.stopPropagation();
    noteClipboard = selectedNotesList.value.map(({ id: _id, ...rest }) => JSON.parse(JSON.stringify(rest)));
    showStatus(t("prCopied", noteClipboard.length));
    return;
  }
  if (ctrl && event.key.toLowerCase() === "v" && noteClipboard.length > 0) {
    event.preventDefault();
    event.stopPropagation();
    const minStart = Math.min(...noteClipboard.map((n) => n.start));
    const offset = Math.max(0, playheadBeat.value - minStart);
    const createdIds: string[] = [];
    mutate(() => {
      const clip = activeClip.value!;
      clip.notes = clip.notes ?? [];
      for (const item of noteClipboard) {
        const created: Note = { ...JSON.parse(JSON.stringify(item)), id: newId(), start: item.start + offset };
        clip.notes.push(created);
        createdIds.push(created.id);
      }
    });
    setSelectedNotes(createdIds);
    return;
  }
  if (ctrl && event.key.toLowerCase() === "d" && selectedNotesList.value.length > 0) {
    event.preventDefault();
    event.stopPropagation();
    const copies = selectedNotesList.value;
    const minStart = Math.min(...copies.map((n) => n.start));
    const maxEnd = Math.max(...copies.map((n) => n.start + n.duration));
    const span = Math.max(0.25, maxEnd - minStart);
    const createdIds: string[] = [];
    mutate(() => {
      const clip = activeClip.value!;
      clip.notes = clip.notes ?? [];
      for (const n of copies) {
        const { id: _id, ...rest } = JSON.parse(JSON.stringify(n)) as Note;
        const created: Note = { ...rest, id: newId(), start: n.start + span };
        clip.notes.push(created);
        createdIds.push(created.id);
      }
    });
    setSelectedNotes(createdIds);
    return;
  }
  if ((event.key === "Delete" || event.key === "Backspace") && selectedNotesList.value.length > 0) {
    event.preventDefault();
    event.stopPropagation();
    deleteNotesFromActiveClip(selectedNotesList.value.map((n) => n.id));
    return;
  }
  if (event.key === "ArrowUp" && selectedNotesList.value.length > 0) {
    event.preventDefault();
    event.stopPropagation();
    const step = event.shiftKey ? 12 : 1;
    mutate(() => {
      for (const n of selectedNotesList.value) n.midi = Math.min(MAX_MIDI, n.midi + step);
    });
    return;
  }
  if (event.key === "ArrowDown" && selectedNotesList.value.length > 0) {
    event.preventDefault();
    event.stopPropagation();
    const step = event.shiftKey ? 12 : 1;
    mutate(() => {
      for (const n of selectedNotesList.value) n.midi = Math.max(MIN_MIDI, n.midi - step);
    });
    return;
  }
  if (event.key === "ArrowLeft" && selectedNotesList.value.length > 0) {
    event.preventDefault();
    event.stopPropagation();
    const step = 4 / snapDivision.value;
    mutate(() => {
      for (const n of selectedNotesList.value) n.start = Math.max(0, n.start - step);
    });
    return;
  }
  if (event.key === "ArrowRight" && selectedNotesList.value.length > 0) {
    event.preventDefault();
    event.stopPropagation();
    const step = 4 / snapDivision.value;
    mutate(() => {
      for (const n of selectedNotesList.value) n.start = n.start + step;
    });
  }
}

// MIDI Import / Export directly from Piano Roll
async function importMidi() {
  try {
    const path = await openDialog({ filters: [{ name: "MIDI", extensions: ["mid", "midi"] }] });
    if (typeof path !== "string") return;
    const midi = await invoke<{
      tempo: number;
      timeSignature: [number, number];
      tracks: { name: string; notes: { midi: number; start: number; duration: number; velocity: number; lyric: string }[] }[];
    }>("import_midi_file", { path });
    if (!midi.tracks.length) {
      showStatus(t("midiNoNotes"));
      return;
    }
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
        doc.selectedTrack = trackId;
        doc.activeClipId = clipId;
        doc.selectedClips = [clipId];
      }
    });
    showStatus(t("midiImported", midi.tracks.length));
  } catch (e) {
    showStatus(String(e));
  }
}

async function exportMidi() {
  const clip = activeClip.value;
  if (!clip?.notes?.length) {
    showStatus(t("midiNoNotes"));
    return;
  }
  try {
    const path = await saveDialog({
      defaultPath: `${clip.name || "melody"}.mid`,
      filters: [{ name: "MIDI", extensions: ["mid"] }],
    });
    if (typeof path !== "string") return;
    await invoke("export_midi_file", {
      path,
      midi: {
        tempo: doc.project.tempo ?? 120,
        timeSignature: doc.project.timeSignature ?? [4, 4],
        tracks: [{
          name: clip.name || "Melody",
          notes: clip.notes.map((n) => ({
            midi: n.midi,
            start: n.start,
            duration: n.duration,
            velocity: n.velocity,
            lyric: n.phonemes || n.lyric || "",
          })),
        }],
      },
    });
    showStatus(t("midiExported"));
  } catch (e) {
    showStatus(String(e));
  }
}

async function exportSingingScore() {
  const clip = activeClip.value;
  if (!clip?.notes?.length) return;
  try {
    const path = await saveDialog({
      defaultPath: `${clip.name || "score"}.json`,
      filters: [{ name: "SingingScore JSON", extensions: ["json"] }],
    });
    if (typeof path !== "string") return;
    const sorted = [...clip.notes].sort((a, b) => a.start - b.start);
    const score = {
      apiVersion: 1,
      language: "en",
      tempo: doc.project.tempo ?? 120,
      quality: "final",
      seed: 42,
      notes: sorted.map((n) => ({
        startTick: beatsToTicks(n.start),
        durationTick: Math.max(60, beatsToTicks(n.duration)),
        midi: Math.max(36, Math.min(96, Math.round(n.midi))),
        lyric: n.phonemes || n.lyric || "la",
      })),
    };
    const blob = new Blob([JSON.stringify(score, null, 2)], { type: "application/json" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = path.split(/[\\/]/).pop() || "score.json";
    a.click();
    URL.revokeObjectURL(a.href);
    showStatus(t("scoreExported"));
  } catch (e) {
    showStatus(String(e));
  }
}

// Center view around middle octave (C4/C5) on mounted
onMounted(() => {
  if (gridScrollEl.value) {
    gridScrollEl.value.scrollTop = (MAX_MIDI - 72) * rowHeight.value;
  }
});

onUnmounted(() => {
  dragging = null;
});
</script>

<template>
  <div class="piano-roll-container" tabindex="0" @keydown="onRollKeydown">
    <!-- Top toolbar -->
    <header class="roll-toolbar">
      <div class="tabs">
        <select class="snap-select" :aria-label="t('instrument')" :value="activeTrack?.instrument || (activeTrack?.type === 'voice' ? 'vocal' : 'piano')" @change="setInstrument">
          <option v-for="kind in instrumentKinds" :key="kind" :value="kind">{{ t(kind) }}</option>
          <option v-for="plugin in instrumentPlugins" :key="plugin.id" :value="`plugin:${plugin.id}`">{{ plugin.name }}</option>
        </select>
      </div>

      <div class="divider"></div>

      <!-- Tools — M3E Connected Button Group -->
      <div class="m3e-group tool-group">
        <button class="btn-tool" :class="{ active: tool === 'select' }" :title="t('selectTool')" @click="tool = 'select'">
          <M3Icon name="select" :size="13" />
          <span>{{ t('selectTool') }}</span>
        </button>
        <button class="btn-tool" :class="{ active: tool === 'draw' }" :title="t('draw')" @click="tool = 'draw'">
          <M3Icon name="draw" :size="13" />
          <span>{{ t('draw') }}</span>
        </button>
        <button class="btn-tool" :class="{ active: tool === 'erase' }" :title="t('erase')" @click="tool = 'erase'">
          <M3Icon name="erase" :size="13" />
          <span>{{ t('erase') }}</span>
        </button>
      </div>

      <div class="divider"></div>

      <button v-if="activeClip?.notes?.length" class="btn-snap m3e-btn" @click="emit('sing', activeClip.id)">{{ t('singOpenNotes') }}</button>

      <!-- Snap & Grid — M3E Connected Group -->
      <div class="m3e-group snap-group">
        <button class="btn-snap" :class="{ active: snap }" :title="t('snap')" @click="snap = !snap">{{ t('snap') }}</button>
        <select v-model.number="snapDivision" class="snap-select" :aria-label="t('gridDivision')">
          <option v-for="opt in snapOptions" :key="opt" :value="opt">1/{{ opt }}</option>
        </select>
        <button class="btn-snap" :disabled="!notes.length" :title="t('prQuantizeHint')" @click="quantizeNotes">
          <M3Icon name="quantize" :size="13" />
          <span>{{ t('prQuantize') }}</span>
        </button>
      </div>

      <div class="divider"></div>

      <!-- MIDI & Score — M3E Connected Group -->
      <div class="m3e-group">
        <button class="btn-snap" :title="t('midiImport')" @click="importMidi">{{ t('midiImportShort') }}</button>
        <button class="btn-snap" :disabled="!notes.length" :title="t('midiExport')" @click="exportMidi">{{ t('midiExportShort') }}</button>
        <button class="btn-snap" :disabled="!notes.length" :title="t('scoreExport')" @click="exportSingingScore">PPQ {{ PPQ }}</button>
      </div>

      <div class="divider"></div>

      <!-- Active clip info -->
      <div v-if="activeClip" class="clip-info">
        <span class="info-val">{{ activeClip.name }}</span>
        <span v-if="selectedNotesList.length > 1" class="sel-count">({{ selectedNotesList.length }})</span>
      </div>

      <span v-if="statusNote" class="status-toast">{{ statusNote }}</span>
      <span v-else-if="(activeTrack?.instrument || (activeTrack?.type === 'voice' ? 'vocal' : 'piano')) === 'vocal'" class="synth-hint" :title="t('vowelSynthHint')">{{ t('vowelSynthLabel') }}</span>

      <div class="spacer"></div>

      <!-- Zoom controls — M3E Connected Pill -->
      <div class="m3e-group zoom-group">
        <button class="btn-zoom" :title="t('zoomOut')" @click="zoomH(0.8)">
          <M3Icon name="minus" :size="13" />
        </button>
        <span class="m3e-seg zoom-val">{{ pxPerBeat }}px</span>
        <button class="btn-zoom" :title="t('zoomIn')" @click="zoomH(1.25)">
          <M3Icon name="plus" :size="13" />
        </button>
      </div>
    </header>

    <!-- Main Piano Roll Body -->
    <div class="roll-body">
      <!-- Piano Keys Column -->
      <div ref="keysEl" class="piano-keys-col">
        <div class="keys-ruler-space"></div>
        <div class="keys-list">
          <div
            v-for="midi in pianoMidis"
            :key="midi"
            class="piano-key"
            :class="{ black: isBlackKey(midi), white: !isBlackKey(midi), ckey: midi % 12 === 0 }"
            :style="{ height: `${rowHeight}px` }"
            @pointerdown.prevent="playKey(midi)"
          >
            <span v-if="midi % 12 === 0" class="key-label">{{ noteName(midi) }}</span>
          </div>
        </div>
      </div>

      <!-- Interactive Grid -->
      <div ref="gridScrollEl" class="grid-scroll-area" @scroll="onGridScroll" @wheel="onGridWheel">
        <!-- Bars Ruler -->
        <div class="grid-ruler" :style="{ width: `${gridWidth}px` }">
          <div
            v-for="bar in totalBars"
            :key="bar"
            class="ruler-bar-label"
            :style="{ left: `${(bar - 1) * beatsPerBar * pxPerBeat}px` }"
          >
            Bar {{ bar }}
          </div>
        </div>

        <!-- Note Canvas & Rows -->
        <div
          class="grid-canvas"
          :style="{ width: `${gridWidth}px`, height: `${gridHeight}px` }"
          @pointerdown="onGridPointerDown"
        >
          <!-- Alternating pitch rows -->
          <div
            v-for="midi in pianoMidis"
            :key="midi"
            class="grid-row"
            :class="{ black: isBlackKey(midi) }"
            :style="{ height: `${rowHeight}px` }"
          ></div>

          <!-- Vertical beat & bar lines -->
          <div
            v-for="beat in totalBeats"
            :key="`beat-${beat}`"
            class="grid-vert-line"
            :class="{ barline: (beat - 1) % beatsPerBar === 0 }"
            :style="{ left: `${(beat - 1) * pxPerBeat}px` }"
          ></div>

          <!-- Notes -->
          <div
            v-for="note in notes"
            :key="note.id"
            class="note-rect"
            :class="{ selected: isSelected(note.id) }"
            :style="{
              left: `${beatToX(note.start)}px`,
              top: `${midiToY(note.midi)}px`,
              width: `${Math.max(14, beatToX(note.duration))}px`,
              height: `${rowHeight - 1}px`,
              backgroundColor: trackColor,
              opacity: 0.45 + Math.max(0, Math.min(1, note.velocity)) * 0.55,
            }"
            @pointerdown="onNotePointerDown($event, note, false)"
            @dblclick.stop="startEditLyric(note)"
          >
            <span v-if="editingNoteId !== note.id" class="note-lyric">{{ note.lyric || "la" }}</span>
            <input
              v-else
              :ref="setLyricInput"
              v-model="editingLyric"
              class="lyric-input"
              @keydown.enter="finishEditLyric"
              @blur="finishEditLyric"
              @pointerdown.stop
            />

            <div
              class="resize-handle"
              @pointerdown.stop="onNotePointerDown($event, note, true)"
            ></div>
          </div>

          <!-- Marquee selection rectangle -->
          <div
            v-if="marquee"
            class="marquee-box"
            :style="{ left: `${marquee.x}px`, top: `${marquee.y}px`, width: `${marquee.w}px`, height: `${marquee.h}px` }"
          ></div>

          <!-- Piano Roll Playhead -->
          <div class="roll-playhead" :style="{ left: `${playheadX}px` }"></div>
        </div>
      </div>
    </div>

    <!-- Bottom bar: Velocity spinbutton (always accessible) + collapsible Expression tabs -->
    <div class="expression-bar">
      <label class="note-velocity">
        {{ t('noteVelocity') }}
        <input
          type="number"
          min="0"
          max="127"
          step="1"
          :disabled="!selectedNote"
          :value="selectedNote ? Math.round(selectedNote.velocity * 127) : ''"
          @change="changeVelocity"
          @keydown.enter.prevent="($event.target as HTMLInputElement).blur()"
        />
      </label>

      <div class="m3e-group lane-tabs">
        <button class="lane-tab" :class="{ active: laneTab === 'velocity' }" @click="laneTab = laneTab === 'velocity' ? 'none' : 'velocity'">{{ t('laneVelocity') }}</button>
        <button class="lane-tab" :class="{ active: laneTab === 'vibrato' }" @click="laneTab = laneTab === 'vibrato' ? 'none' : 'vibrato'">{{ t('laneVibrato') }}</button>
        <button class="lane-tab" :class="{ active: laneTab === 'portamento' }" @click="laneTab = laneTab === 'portamento' ? 'none' : 'portamento'">{{ t('lanePortamento') }}</button>
        <button class="lane-tab" :class="{ active: laneTab === 'phonemes' }" @click="laneTab = laneTab === 'phonemes' ? 'none' : 'phonemes'">{{ t('lanePhonemes') }}</button>
        <button class="lane-tab" :class="{ active: laneTab === 'pitchbend' }" @click="laneTab = laneTab === 'pitchbend' ? 'none' : 'pitchbend'">{{ t('lanePitchBend') }}</button>
      </div>
    </div>

    <!-- Collapsible Expression Lane Panel -->
    <div v-if="laneTab !== 'none'" class="expression-lane">
      <div v-if="laneTab === 'velocity'" class="vel-lane-wrap">
        <div class="lane-label-col">{{ t('laneVelocity') }}</div>
        <div ref="laneScrollEl" class="vel-scroll">
          <div class="vel-canvas" :style="{ width: `${gridWidth}px` }">
            <div
              v-for="note in notes"
              :key="`vel-${note.id}`"
              class="vel-bar"
              :class="{ selected: isSelected(note.id) }"
              :style="{
                left: `${beatToX(note.start)}px`,
                width: `${Math.max(8, Math.min(20, beatToX(note.duration) * 0.6))}px`,
                height: `${Math.max(4, Math.round(note.velocity * 100))}%`,
                backgroundColor: trackColor,
              }"
              :title="`${note.lyric || 'la'} · ${Math.round(note.velocity * 127)}`"
              @pointerdown.stop="onVelocityBarPointerDown($event, note)"
            ></div>
          </div>
        </div>
      </div>

      <div v-else-if="laneTab === 'vibrato'" class="param-lane">
        <template v-if="selectedNote">
          <label>{{ t('vibDepth') }}: {{ (selectedNote.vibrato?.depth ?? 0).toFixed(2) }} st
            <input type="range" min="0" max="2" step="0.05" :value="selectedNote.vibrato?.depth ?? 0"
              @input="updateSelectedVibrato('depth', Number(($event.target as HTMLInputElement).value))" />
          </label>
          <label>{{ t('vibRate') }}: {{ (selectedNote.vibrato?.rate ?? 5.5).toFixed(1) }} Hz
            <input type="range" min="0.5" max="12" step="0.1" :value="selectedNote.vibrato?.rate ?? 5.5"
              @input="updateSelectedVibrato('rate', Number(($event.target as HTMLInputElement).value))" />
          </label>
          <label>{{ t('vibDelay') }}: {{ (selectedNote.vibrato?.delay ?? 0.1).toFixed(2) }} s
            <input type="range" min="0" max="1.5" step="0.02" :value="selectedNote.vibrato?.delay ?? 0.1"
              @input="updateSelectedVibrato('delay', Number(($event.target as HTMLInputElement).value))" />
          </label>
        </template>
        <span v-else class="lane-hint">{{ t('selectNoteHint') }}</span>
      </div>

      <div v-else-if="laneTab === 'portamento'" class="param-lane">
        <template v-if="selectedNote">
          <label>{{ t('lanePortamento') }}: {{ (selectedNote.portamento ?? 0).toFixed(2) }} s
            <input type="range" min="0" max="1" step="0.01" :value="selectedNote.portamento ?? 0"
              @input="updateSelectedPortamento(Number(($event.target as HTMLInputElement).value))" />
          </label>
        </template>
        <span v-else class="lane-hint">{{ t('selectNoteHint') }}</span>
      </div>

      <div v-else-if="laneTab === 'phonemes'" class="param-lane">
        <template v-if="selectedNote">
          <label>{{ t('lanePhonemes') }} ({{ selectedNote.lyric || 'la' }}):
            <input type="text" class="phoneme-input" :value="selectedNote.phonemes ?? ''"
              placeholder="[hh eh l ow]"
              @change="updateSelectedPhonemes(($event.target as HTMLInputElement).value)" />
          </label>
        </template>
        <span v-else class="lane-hint">{{ t('selectNoteHint') }}</span>
      </div>

      <div v-else-if="laneTab === 'pitchbend'" class="vel-lane-wrap">
        <div class="lane-label-col">
          <span>±12 st</span>
          <button v-if="pitchBendPoints.length" class="mini-btn" @click="clearPitchBend">{{ t('clear') }}</button>
        </div>
        <div class="vel-scroll">
          <div class="pb-canvas" :style="{ width: `${gridWidth}px` }" @pointerdown="addPitchBendPoint">
            <svg class="pb-svg" :width="gridWidth" height="80">
              <line x1="0" y1="40" :x2="gridWidth" y2="40" stroke="rgba(255,255,255,0.12)" stroke-dasharray="4 4" />
              <path v-if="pitchBendPath" :d="pitchBendPath" fill="none" stroke="var(--accent)" stroke-width="2" />
              <circle
                v-for="(pt, idx) in pitchBendPoints"
                :key="idx"
                :cx="beatToX(pt.time)"
                :cy="40 - (pt.value / 12) * 34"
                r="4"
                fill="var(--accent)"
              />
            </svg>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.piano-roll-container {
  display: flex;
  flex-direction: column;
  height: 100%;
  background: var(--m3-glass);
  backdrop-filter: blur(var(--m3-blur)) saturate(135%);
  -webkit-backdrop-filter: blur(var(--m3-blur)) saturate(135%);
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--m3-radius-panel);
  box-shadow: var(--m3-shadow-panel);
  overflow: hidden;
  box-sizing: border-box;
  outline: none;
}

.roll-toolbar {
  display: flex;
  align-items: center;
  height: 40px;
  padding: 0 8px;
  gap: 5px;
  background: var(--m3-surface-recessed);
  border-bottom: 1px solid var(--m3-outline-variant);
  flex: none;
  overflow-x: auto;
}

.expression-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 5px 12px;
  background: var(--m3-surface-recessed);
  border-top: 1px solid var(--m3-outline-variant);
  flex: none;
}

.note-velocity {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--m3-text-muted);
  font-size: 11.5px;
  white-space: nowrap;
}
.note-velocity input {
  width: 4.5em;
  color: var(--text);
  background: var(--m3-surface-control);
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--m3-radius-chip);
  padding: 3px 7px;
  font: inherit;
  font-variant-numeric: tabular-nums;
}

.lane-tabs {
  display: flex;
  gap: 4px;
}

.lane-tab {
  height: 26px;
  padding: 0 11px;
  border: 1px solid transparent;
  background: var(--m3-surface-control);
  color: var(--m3-text-muted);
  font: inherit;
  font-size: 11px;
  font-weight: 500;
  cursor: pointer;
}
.lane-tab:hover {
  background: var(--m3-surface-control-hover);
  color: var(--text);
}
.lane-tab.active {
  background: var(--m3-tonal-bg);
  color: var(--m3-on-primary-container);
  border-color: color-mix(in srgb, var(--accent) 34%, transparent);
}

.expression-lane {
  height: 80px;
  background: var(--m3-surface-recessed);
  border-top: 1px solid var(--m3-outline-variant);
  flex: none;
  display: flex;
}

.vel-lane-wrap {
  display: flex;
  flex: 1;
  min-width: 0;
}

.lane-label-col {
  width: 76px;
  flex: none;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 4px;
  font-size: 10px;
  color: color-mix(in srgb, var(--text) 65%, transparent);
  border-right: 1px solid rgba(255, 255, 255, 0.08);
  background: var(--panel);
}

.vel-scroll {
  flex: 1;
  min-width: 0;
  overflow-x: auto;
  overflow-y: hidden;
  position: relative;
}

.vel-canvas {
  position: relative;
  height: 100%;
}

.vel-bar {
  position: absolute;
  bottom: 0;
  border-radius: 2px 2px 0 0;
  cursor: ns-resize;
  opacity: 0.8;
}
.vel-bar.selected {
  outline: 1px solid #fff;
  opacity: 1;
}

.pb-canvas {
  position: relative;
  height: 80px;
  cursor: crosshair;
}
.pb-svg {
  display: block;
}

.param-lane {
  display: flex;
  align-items: center;
  gap: 18px;
  padding: 0 16px;
  font-size: 12px;
  color: var(--text);
  flex: 1;
}
.param-lane label {
  display: flex;
  align-items: center;
  gap: 8px;
  white-space: nowrap;
}
.param-lane input[type="range"] {
  accent-color: var(--accent);
}
.phoneme-input {
  width: 240px;
  background: var(--button);
  color: var(--text);
  border: 1px solid var(--bar);
  border-radius: 4px;
  padding: 4px 8px;
  font-family: "JetBrains Mono", monospace;
}
.lane-hint {
  font-size: 12px;
  opacity: 0.6;
}
.mini-btn {
  padding: 2px 6px;
  font-size: 10px;
  border: 1px solid var(--bar);
  background: var(--button);
  color: var(--text);
  border-radius: 3px;
  cursor: pointer;
}

.tabs { display: flex; gap: 4px; }
.divider { width: 1px; height: 18px; background: var(--m3-outline-variant); flex: none; }
/* M3E Connected Button Group for Select | Draw | Erase */
.tool-group {
  flex: none;
}

.btn-tool {
  height: 26px;
  padding: 0 7px;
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
.btn-tool:hover { color: var(--text); background: var(--m3-surface-control-hover); }
.btn-tool.active {
  background: var(--m3-tonal-bg);
  color: var(--m3-on-primary-container);
  border-color: color-mix(in srgb, var(--accent) 34%, transparent);
}

.snap-group { flex: none; }
.btn-snap {
  height: 26px;
  padding: 0 7px;
  gap: 4px;
  display: inline-flex;
  align-items: center;
  border: 1px solid transparent;
  background: var(--m3-surface-control);
  color: var(--m3-text-muted);
  font: inherit;
  font-size: 10.5px;
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
}
.btn-snap:hover:not(:disabled) { background: var(--m3-surface-control-hover); color: var(--text); }
.btn-snap:disabled { opacity: 0.36; cursor: default; }
.btn-snap.active {
  background: var(--m3-tonal-bg);
  color: var(--m3-on-primary-container);
  border-color: color-mix(in srgb, var(--accent) 34%, transparent);
}

.snap-select {
  height: 26px;
  padding: 0 6px;
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-control);
  color: var(--text);
  font: inherit;
  font-size: 11px;
  outline: none;
  cursor: pointer;
}

.zoom-group { flex: none; }
.btn-zoom {
  width: 24px;
  height: 26px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 1px solid transparent;
  background: var(--m3-surface-control);
  color: var(--text);
  cursor: pointer;
}
.btn-zoom:hover { background: var(--m3-surface-control-hover); }
.zoom-val {
  height: 26px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  padding: 0 5px;
  background: var(--m3-surface-control);
  font-size: 10.5px;
  font-variant-numeric: tabular-nums;
  color: var(--m3-text-muted);
  min-width: 28px;
  box-sizing: border-box;
}

@media (max-width: 1400px) {
  .divider { display: none; }
}

.clip-info {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: 11.5px;
  white-space: nowrap;
}
.info-val { color: var(--m3-on-primary-container); font-weight: 600; }
.sel-count { color: var(--m3-text-muted); }
.status-toast { color: var(--accent); font-size: 11px; white-space: nowrap; }
.spacer { flex: 1; }
.synth-hint { color: var(--m3-text-subtle); font-size: 10.5px; white-space: nowrap; }

.roll-body {
  display: flex;
  flex: 1;
  min-height: 0;
  position: relative;
  overflow: hidden;
}

.piano-keys-col {
  width: 72px;
  flex: none;
  background: color-mix(in srgb, var(--background) 85%, #000);
  border-right: 1px solid var(--m3-outline-variant);
  overflow: hidden;
  user-select: none;
  display: flex;
  flex-direction: column;
}

.keys-ruler-space {
  height: 26px;
  background: var(--m3-glass-strong);
  border-bottom: 1px solid var(--m3-outline-variant);
  flex: none;
}

.keys-list { display: flex; flex-direction: column; }

.piano-key {
  box-sizing: border-box;
  display: flex;
  align-items: center;
  justify-content: flex-end;
  padding-right: 6px;
  border-bottom: 1px solid rgba(0, 0, 0, 0.25);
  cursor: pointer;
}
.piano-key.white { background: #dedad1; color: #2b2924; }
.piano-key.black {
  background: #1c1d22;
  color: var(--text);
  width: 64%;
  align-self: flex-start;
  border-right: 1px solid rgba(0, 0, 0, 0.7);
  border-radius: 0 4px 4px 0;
  z-index: 2;
}
.piano-key:active { background: var(--accent) !important; color: var(--m3-on-primary) !important; }

.key-label { font-size: 9px; font-weight: 700; font-variant-numeric: tabular-nums; }

.grid-scroll-area {
  flex: 1;
  min-width: 0;
  overflow: auto;
  position: relative;
  background: transparent;
}

.grid-ruler {
  position: sticky;
  top: 0;
  z-index: 10;
  height: 26px;
  background: var(--m3-glass-strong);
  border-bottom: 1px solid var(--m3-outline-variant);
}

.ruler-bar-label {
  position: absolute;
  top: 4px;
  font-size: 10.5px;
  font-variant-numeric: tabular-nums;
  font-weight: 500;
  color: var(--m3-text-muted);
  padding-left: 6px;
  border-left: 1px solid var(--m3-outline-variant);
}

.grid-canvas { position: relative; user-select: none; }
.grid-row {
  box-sizing: border-box;
  border-bottom: 1px solid rgba(255, 255, 255, 0.03);
  background: rgba(255, 255, 255, 0.015);
}
.grid-row.black { background: rgba(0, 0, 0, 0.25); }

.grid-vert-line {
  position: absolute;
  top: 0;
  bottom: 0;
  width: 1px;
  background: rgba(255, 255, 255, 0.04);
  pointer-events: none;
}
.grid-vert-line.barline { background: rgba(255, 255, 255, 0.12); }

.note-rect {
  position: absolute;
  border-radius: 3px;
  display: flex;
  align-items: center;
  padding: 0 4px;
  box-sizing: border-box;
  cursor: grab;
  z-index: 5;
}
.note-rect:active { cursor: grabbing; }
.note-rect.selected {
  outline: 2px solid #ffffff;
  z-index: 8;
}

.note-lyric {
  font-family: Inter, sans-serif;
  font-size: 11px;
  font-weight: 700;
  color: #1a1405;
  pointer-events: none;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.lyric-input {
  width: 100%;
  height: 16px;
  border: none;
  border-radius: 2px;
  background: #ffffff;
  color: #000000;
  font-size: 11px;
  font-weight: bold;
  padding: 0 2px;
  outline: none;
}

.resize-handle {
  position: absolute;
  right: 0;
  top: 0;
  bottom: 0;
  width: 6px;
  cursor: ew-resize;
}
.resize-handle:hover { background: rgba(255, 255, 255, 0.4); }

.marquee-box {
  position: absolute;
  border: 1px solid var(--accent);
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  pointer-events: none;
  z-index: 12;
}

.roll-playhead {
  position: absolute;
  top: 0;
  bottom: 0;
  width: 2px;
  background: var(--accent);
  z-index: 9;
  pointer-events: none;
}
</style>
