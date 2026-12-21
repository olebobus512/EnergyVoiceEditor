<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { doc, timelineEnd } from "../project";
import { renderableChain } from "../effects";
import { beatsToTicks } from "../timing";
import { t } from "../i18n";

const emit = defineEmits<{ close: [] }>();

type Format = "wav" | "flac" | "mp3" | "ogg" | "midi" | "score";
const mode = ref<"mix" | "stems">("mix");
const format = ref<Format>("wav");
const sampleRate = ref(doc.project.sampleRate || 48000);
const bitDepth = ref<16 | 24 | 32>(24);
const bitrate = ref(192);
const rangeMode = ref<"full" | "loop">("full");
const applyEffects = ref(true);
const includeTails = ref(true);
const ffmpegAvailable = ref(false);
const busy = ref(false);
const progress = ref(0);
const stage = ref("");
const message = ref("");
const isError = ref(false);

let unlisten: UnlistenFn | undefined;

const needsFfmpeg = computed(() => format.value === "mp3" || format.value === "ogg");
const canExportFormat = computed(() => !needsFfmpeg.value || ffmpegAvailable.value);

function buildRenderPayload() {
  const anySolo = doc.project.tracks.some((tr) => tr.solo);
  const secondsPerBeat = 60 / (doc.project.tempo || 120);
  const tracks = doc.project.tracks
    .filter((tr) => tr.type !== "automation" && !tr.muted && (!anySolo || tr.solo))
    .map((tr) => ({
      id: tr.id,
      instrument: tr.instrument || (tr.type === "voice" ? "vocal" : "piano"),
      volume: tr.volume,
      pan: tr.pan,
      effects: applyEffects.value ? renderableChain(tr.effects) : undefined,
      clips: tr.clips.filter((c) => c.path).map((c) => ({ path: c.path, start: c.start })),
      notes: tr.clips.flatMap((c) =>
        (c.notes ?? []).map((n) => ({
          midi: n.midi,
          velocity: n.velocity,
          lyric: n.lyric,
          start: c.start + n.start * secondsPerBeat,
          duration: Math.max(0.01, n.duration * secondsPerBeat),
        })),
      ),
    }));
  return {
    sampleRate: sampleRate.value,
    channels: 2,
    bitDepth: bitDepth.value,
    fromSec: rangeMode.value === "loop" ? doc.loopStart : 0,
    tempo: doc.project.tempo || 120,
    includeTails: includeTails.value,
    masterVolume: doc.masterVolume,
    masterEffects: applyEffects.value ? renderableChain(doc.project.masterEffects) : { version: 1, bypass: false, chain: [] },
    tracks,
  };
}

async function runExport() {
  if (!canExportFormat.value) return;
  message.value = "";
  isError.value = false;

  try {
    if (format.value === "midi") {
      const path = await saveDialog({
        defaultPath: `${doc.project.name || "project"}.mid`,
        filters: [{ name: "MIDI", extensions: ["mid"] }],
      });
      if (typeof path !== "string") return;
      const secondsPerBeat = 60 / (doc.project.tempo || 120);
      await invoke("export_midi_file", {
        path,
        midi: {
          tempo: doc.project.tempo || 120,
          timeSignature: doc.project.timeSignature ?? [4, 4],
          tracks: doc.project.tracks
            .filter((tr) => tr.type !== "automation" && tr.clips.some((c) => c.notes?.length))
            .map((tr) => ({
              name: tr.name,
              notes: tr.clips.flatMap((c) =>
                (c.notes ?? []).map((n) => ({
                  midi: n.midi,
                  start: c.start / secondsPerBeat + n.start,
                  duration: n.duration,
                  velocity: n.velocity,
                  lyric: n.phonemes || n.lyric || "",
                })),
              ),
            })),
        },
      });
      message.value = t("exportDone", path);
      return;
    }

    if (format.value === "score") {
      const allNotes = doc.project.tracks
        .flatMap((tr) => tr.clips.flatMap((c) => c.notes ?? []))
        .sort((a, b) => a.start - b.start);
      if (!allNotes.length) {
        message.value = t("midiNoNotes");
        isError.value = true;
        return;
      }
      const score = {
        apiVersion: 1,
        language: "en",
        tempo: doc.project.tempo || 120,
        quality: "final",
        seed: 42,
        notes: allNotes.map((n) => ({
          startTick: beatsToTicks(n.start),
          durationTick: Math.max(60, beatsToTicks(n.duration)),
          midi: Math.max(36, Math.min(96, Math.round(n.midi))),
          lyric: n.phonemes || n.lyric || "la",
        })),
      };
      const blob = new Blob([JSON.stringify(score, null, 2)], { type: "application/json" });
      const a = document.createElement("a");
      a.href = URL.createObjectURL(blob);
      a.download = `${doc.project.name || "score"}.json`;
      a.click();
      URL.revokeObjectURL(a.href);
      message.value = t("scoreExported");
      return;
    }

    const toSec = rangeMode.value === "loop" ? doc.loopEnd : Math.max(timelineEnd(), 0.1);
    const render = buildRenderPayload();
    if (!render.tracks.length) {
      message.value = t("exportNoTracks");
      isError.value = true;
      return;
    }

    if (mode.value === "stems") {
      const dir = await openDialog({ directory: true, multiple: false });
      if (typeof dir !== "string") return;
      busy.value = true;
      progress.value = 0;
      const trackNames = doc.project.tracks
        .filter((tr) => tr.type !== "automation" && !tr.muted)
        .map((tr) => tr.name);
      const files = await invoke<string[]>("export_stems", {
        request: {
          format: format.value,
          outputDir: dir,
          toSec,
          applyEffects: applyEffects.value,
          bitrateKbps: bitrate.value,
          trackNames,
          render,
        },
      });
      message.value = t("stemsExported", files.length);
    } else {
      const path = await saveDialog({
        defaultPath: `${doc.project.name || "mix"}.${format.value}`,
        filters: [{ name: format.value.toUpperCase(), extensions: [format.value] }],
      });
      if (typeof path !== "string") return;
      busy.value = true;
      progress.value = 0;
      const out = await invoke<string>("export_mix_advanced", {
        request: {
          format: format.value,
          output: path,
          toSec,
          applyEffects: applyEffects.value,
          bitrateKbps: bitrate.value,
          render,
        },
      });
      message.value = t("exportDone", out);
    }
  } catch (e) {
    message.value = String(e);
    isError.value = true;
  } finally {
    busy.value = false;
  }
}

async function cancel() {
  await invoke("cancel_export");
}

onMounted(async () => {
  try {
    ffmpegAvailable.value = await invoke<boolean>("check_ffmpeg_available");
  } catch {
    ffmpegAvailable.value = false;
  }
  unlisten = await listen<{ percent: number; stage: string }>("export-progress", (e) => {
    progress.value = e.payload.percent;
    stage.value = e.payload.stage;
  });
});

onUnmounted(() => {
  unlisten?.();
});
</script>

<template>
  <div class="overlay" @keydown.stop @pointerdown.self="emit('close')">
    <section class="dialog" role="dialog" aria-modal="true" :aria-label="t('exportTitle')">
      <header>
        <h2>{{ t("exportTitle") }}</h2>
        <button class="btn" :disabled="busy" @click="emit('close')">{{ t("close") }}</button>
      </header>
      <main>
        <div class="m3e-group row">
          <button class="btn" :class="{ active: mode === 'mix' }" @click="mode = 'mix'">{{ t("exportMix") }}</button>
          <button class="btn" :class="{ active: mode === 'stems' }" @click="mode = 'stems'">{{ t("exportStems") }}</button>
        </div>

        <div class="grid">
          <label>{{ t("exportFormat") }}
            <select v-model="format" :disabled="busy">
              <option value="wav">WAV (PCM / Float32)</option>
              <option value="flac">FLAC (Lossless)</option>
              <option value="mp3">MP3 {{ ffmpegAvailable ? '' : '(FFmpeg required)' }}</option>
              <option value="ogg">OGG Vorbis {{ ffmpegAvailable ? '' : '(FFmpeg required)' }}</option>
              <option v-if="mode === 'mix'" value="midi">MIDI (.mid, PPQ 960)</option>
              <option v-if="mode === 'mix'" value="score">SingingScore (.json, PPQ 960)</option>
            </select>
          </label>

          <label v-if="format !== 'midi' && format !== 'score'">{{ t("sampleRate") }}
            <select v-model.number="sampleRate" :disabled="busy">
              <option :value="44100">44100 Hz</option>
              <option :value="48000">48000 Hz</option>
              <option :value="96000">96000 Hz</option>
            </select>
          </label>

          <label v-if="format === 'wav' || format === 'flac'">{{ t("bitDepth") }}
            <select v-model.number="bitDepth" :disabled="busy">
              <option :value="16">16-bit PCM</option>
              <option :value="24">24-bit PCM</option>
              <option v-if="format === 'wav'" :value="32">32-bit Float</option>
            </select>
          </label>

          <label v-if="needsFfmpeg">{{ t("bitrate") }}
            <select v-model.number="bitrate" :disabled="busy">
              <option :value="128">128 kbps</option>
              <option :value="192">192 kbps</option>
              <option :value="256">256 kbps</option>
              <option :value="320">320 kbps</option>
            </select>
          </label>

          <label v-if="format !== 'midi' && format !== 'score'">{{ t("exportRange") }}
            <select v-model="rangeMode" :disabled="busy">
              <option value="full">{{ t("rangeFull") }}</option>
              <option value="loop">{{ t("rangeLoop") }} ({{ doc.loopStart.toFixed(1) }}–{{ doc.loopEnd.toFixed(1) }} s)</option>
            </select>
          </label>
        </div>

        <div v-if="format !== 'midi' && format !== 'score'" class="checks">
          <label><input v-model="applyEffects" type="checkbox" :disabled="busy" /> {{ t("exportApplyFx") }}</label>
          <label><input v-model="includeTails" type="checkbox" :disabled="busy" /> {{ t("fxTails") }}</label>
        </div>

        <p v-if="needsFfmpeg && !ffmpegAvailable" class="warn">{{ t("ffmpegMissing") }}</p>

        <div v-if="busy" class="progress-wrap">
          <progress :value="progress" max="100"></progress>
          <span>{{ stage }} ({{ Math.round(progress) }}%)</span>
        </div>

        <p v-if="message" class="message" :class="{ err: isError }">{{ message }}</p>

        <footer class="actions">
          <button v-if="busy" class="btn danger" @click="cancel">{{ t("cancel") }}</button>
          <button v-else class="btn primary" :disabled="!canExportFormat" @click="runExport">{{ t("exportStart") }}</button>
        </footer>
      </main>
    </section>
  </div>
</template>

<style scoped>
.overlay { position: fixed; inset: 0; z-index: 1000; display: grid; place-items: center; background: color-mix(in srgb, var(--background) 68%, transparent); }
.dialog { width: min(560px, 92vw); background: var(--m3-glass-elevated); backdrop-filter: blur(var(--m3-blur-dialog)) saturate(140%); -webkit-backdrop-filter: blur(var(--m3-blur-dialog)) saturate(140%); color: var(--text); border: 1px solid var(--m3-outline); border-radius: var(--m3-radius-dialog); box-shadow: var(--m3-shadow-dialog); overflow: hidden; }
header { display: flex; justify-content: space-between; align-items: center; padding: 18px 24px; border-bottom: 1px solid var(--m3-outline-variant); }
h2 { margin: 0; font-size: 19px; font-weight: 600; }
main { padding: 18px 24px 22px; display: flex; flex-direction: column; gap: 14px; }
.row { display: flex; gap: 8px; }
.grid { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
label { display: flex; flex-direction: column; gap: 5px; font-size: 12px; color: var(--m3-text-muted); }
select { background: var(--m3-surface-control); color: var(--text); border: 1px solid var(--m3-outline-variant); border-radius: var(--m3-radius-control); padding: 7px 10px; font: inherit; font-size: 12.5px; }
.checks { display: flex; gap: 18px; }
.checks label { flex-direction: row; align-items: center; gap: 6px; color: var(--text); }
.warn { margin: 0; padding: 9px 12px; font-size: 12px; border-left: 3px solid #d48c3e; border-radius: 8px; background: var(--m3-surface-recessed); }
.progress-wrap { display: flex; flex-direction: column; gap: 6px; font-size: 12px; }
.progress-wrap progress { width: 100%; }
.message { margin: 0; font-size: 12px; color: var(--accent); overflow-wrap: anywhere; }
.message.err { color: #f08080; }
.actions { display: flex; justify-content: flex-end; gap: 8px; }
.btn { background: var(--m3-surface-control); color: var(--text); border: 1px solid var(--m3-outline-variant); border-radius: var(--m3-radius-pill); padding: 8px 16px; font: inherit; font-size: 12.5px; cursor: pointer; }
.btn.active { background: var(--m3-tonal-bg); border-color: color-mix(in srgb, var(--accent) 36%, transparent); color: var(--m3-on-primary-container); }
.btn.primary { background: var(--m3-primary); color: var(--m3-on-primary); border-color: transparent; font-weight: 600; }
.btn.danger { border-color: color-mix(in srgb, var(--m3-danger) 50%, transparent); color: #f08080; }
.btn:disabled { opacity: 0.4; cursor: default; }
</style>
