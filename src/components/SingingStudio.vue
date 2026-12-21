<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { doc, mutate, newId } from "../project";
import { t } from "../i18n";
import { demoScore, type SingingScore, type SingingStatus, type SingingTake } from "../singing";

const emit = defineEmits<{ close: [] }>();
const status = ref<SingingStatus>();
const score = ref<SingingScore>(demoScore());
const take = ref<SingingTake>();
const busy = ref(false);
const message = ref("");
const details = ref("");
const invalidNote = ref(-1);
const advanced = ref(false);
const installing = ref(false);
const progress = ref(0);
const stage = ref("");
const sourceTrack = ref("");
const sourceName = ref("");
const muteSource = ref(true);
let position = doc.playhead;
let jobId = "";
let projectSnapshot = "";
let takePosition = 0;
let takeSource = "";
let disposed = false;
let unlisten: UnlistenFn | undefined;
let player: HTMLAudioElement | undefined;
let objectUrl = "";
let playbackRevision = 0;
const phaseLabel = computed(() => {
  const keys = { verify: "singVerify", phonemes: "singPhonemes", expression: "singExpression", acoustic: "singAcoustic", vocoder: "singVocoder" } as const;
  return t(keys[stage.value as keyof typeof keys] ?? "singVerify");
});
function stop() { playbackRevision++; player?.pause(); player = undefined; if (objectUrl) URL.revokeObjectURL(objectUrl); objectUrl = ""; }
function clearTake() { stop(); take.value = undefined; message.value = ""; details.value = ""; invalidNote.value = -1; }
function loadDemo() { clearTake(); score.value = demoScore(); sourceTrack.value = ""; sourceName.value = ""; position = doc.playhead; }
function useSelected() {
  for (const track of doc.project.tracks) {
    const clip = track.clips.find(c => doc.selectedClips.includes(c.id) && c.notes?.length);
    if (!clip?.notes) continue;
    clearTake();
    score.value = { ...demoScore(), tempo: doc.project.tempo || 120, notes: clip.notes.map(n => ({
      startTick: Math.round(n.start * 960), durationTick: Math.round(n.duration * 960), midi: n.midi, lyric: n.lyric,
    })).sort((a, b) => a.startTick - b.startTick) };
    sourceTrack.value = track.id; sourceName.value = clip.name; position = clip.start; return;
  }
  message.value = t("singSelectClip");
}
async function refresh() { try { status.value = await invoke<SingingStatus>("singing_status"); } catch (e) { message.value = String(e); } }
async function terms(url: string) { try { await openUrl(url); } catch (e) { message.value = String(e); } }
async function installVoice() {
  installing.value = true;
  message.value = ""; details.value = "";
  try { status.value = await invoke<SingingStatus>("singing_install"); }
  catch (error) { message.value = t("installSingerError"); details.value = String(error); }
  finally { installing.value = false; }
}
async function configure() {
  try {
    const path = await open({ directory: true, multiple: false });
    if (typeof path === "string") status.value = await invoke<SingingStatus>("singing_configure", { path });
  } catch (e) { message.value = String(e); }
}
function addNote() {
  const last = score.value.notes[score.value.notes.length - 1];
  score.value.notes.push({ startTick: last ? last.startTick + last.durationTick : 0,
    durationTick: 960, midi: last?.midi ?? 60, lyric: "" });
  clearTake();
}
function noteName(midi: number) {
  return ["C","C♯","D","D♯","E","F","F♯","G","G♯","A","A♯","B"][midi % 12] + String(Math.floor(midi / 12) - 1);
}
async function render() {
  clearTake();
  const notes = score.value.notes;
  const blank = notes.findIndex(note => !note.lyric.trim());
  if (blank >= 0) { invalidNote.value = blank; message.value = t("emptyWord", blank + 1); return; }
  if (notes.length > 128 || notes.some((n,i) => (i > 0 && n.startTick < notes[i-1].startTick + notes[i-1].durationTick)
      || (n.startTick + n.durationTick) * 60 / (960 * score.value.tempo) > 30)) {
    message.value = t("phraseLimit"); return;
  }
  busy.value = true; progress.value = 0; stage.value = "verify";
  jobId = crypto.randomUUID();
  projectSnapshot = JSON.stringify(doc.project); takePosition = position; takeSource = sourceTrack.value;
  try {
    const result = await invoke<SingingTake>("singing_render", { score: JSON.parse(JSON.stringify(score.value)), jobId });
    if (!disposed) take.value = result;
  } catch (e) { if (!disposed) {
      const raw = String(e);
      const word = raw.match(/UNKNOWN_WORD: '(.+?)'\. Use explicit/);
      const location = raw.match(/NOTE (\d+):/);
      if (location) invalidNote.value = Number(location[1]) - 1;
      else if (word) invalidNote.value = notes.findIndex(n => n.lyric === word[1]);
      message.value = word ? t("wordMissing", word[1]) : t(raw === "CANCELLED" ? "singCancelled" : "renderError");
      details.value = raw === "CANCELLED" ? "" : raw;
    } }
  finally { busy.value = false; jobId = ""; }
}
async function cancel() { if (jobId) { try { await invoke("singing_cancel", { jobId }); } catch (e) { message.value = String(e); } } }
async function play() {
  if (!take.value) return;
  stop();
  const revision = playbackRevision;
  try {
    const data = await invoke<ArrayBuffer>("read_audio", { path: take.value.path });
    if (disposed || revision !== playbackRevision) return;
    objectUrl = URL.createObjectURL(new Blob([data], { type: "audio/wav" }));
    player = new Audio(objectUrl); player.volume = doc.masterVolume; await player.play();
  } catch (e) { message.value = String(e); }
}
function apply() {
  if (!take.value) return;
  if (JSON.stringify(doc.project) !== projectSnapshot) { message.value = t("singProjectChanged"); return; }
  const audio = take.value;
  mutate(() => {
    const trackId = newId(), clipId = newId();
    const source = doc.project.tracks.find(track => track.id === takeSource);
    if (source && muteSource.value) source.muted = true;
    doc.project.tracks.push({ id: trackId, type: "voice", name: "Qixuan / DiffSinger", voiceId: "diffsinger:qixuan-2.7",
      color: "#D4C185", height: "normal", volume: .8, pan: 0, muted: false, solo: source?.solo ?? false,
      clips: [{ id: clipId, name: score.value.notes.map(n => n.lyric).join(" ").slice(0, 64),
        start: takePosition, duration: audio.durationSec, path: audio.path, text: audio.attribution }] });
    doc.selectedTrack = trackId; doc.selectedClips = [clipId];
  });
  clearTake(); message.value = t("singAdded");
}
onMounted(async () => {
  if (doc.project.tracks.some(track => track.clips.some(c => doc.selectedClips.includes(c.id) && c.notes?.length))) useSelected();
  unlisten = await listen<{ jobId: string; progress: number; stage: string }>("singing-progress", e => {
    if (e.payload.jobId === jobId) { progress.value = e.payload.progress; stage.value = e.payload.stage; }
  });
  if (disposed) { unlisten(); return; }
  await refresh();
});
onUnmounted(() => { disposed = true; void cancel(); unlisten?.(); stop(); });
</script>

<template>
  <div class="overlay" @keydown.stop>
    <section class="dialog" role="dialog" aria-modal="true" :aria-label="t('singTitle')">
      <header><div><h2>{{ t('singTitle') }}</h2></div><button :disabled="busy || installing" @click="emit('close')">{{ t('close') }}</button></header>
      <main>
        <div class="engine"><div><strong>Qixuan · English</strong></div><span :class="{ ready: status?.ready }">{{ status?.ready ? t('singReady') : t('singMissing') }}</span></div>
        <div v-if="status && !status.ready"><p>{{ t('installSingerSize') }}</p><button class="primary" :disabled="installing" @click="installVoice">{{ t(installing ? 'installingSinger' : 'installSinger') }}</button></div>
        <details><summary>{{ t('singSetup') }}</summary><p>{{ t('singSetupHint') }}</p><code>py -3.12 tools/setup_singing.py</code><p class="path">{{ status?.root }}</p><button :disabled="busy || installing" @click="configure">{{ t('singChooseRuntime') }}</button><button :disabled="busy" @click="refresh">{{ t('vbRefresh') }}</button></details>
        <p class="hint">{{ t('simpleHint') }}</p>
        <div class="tools"><button :disabled="busy" @click="useSelected">{{ t('singUseSelected') }}</button><button :disabled="busy" @click="loadDemo">{{ t('singDemo') }}</button><span>{{ sourceName }}</span></div>
        <details :open="advanced" @toggle="advanced = ($event.target as HTMLDetailsElement).open"><summary>{{ t('advanced') }}</summary><p>{{ t('singLimits') }} {{ t('singEngineHint') }}</p><div class="options"><label>{{ t('singTempo') }}<input v-model.number="score.tempo" :disabled="busy" type="number" min="30" max="300" @input="clearTake" /></label><label>{{ t('singQuality') }}<select v-model="score.quality" :disabled="busy" @change="clearTake"><option value="draft">{{ t('singDraft') }}</option><option value="final">{{ t('singFinal') }}</option></select></label><label>{{ t('singSeed') }}<input v-model.number="score.seed" :disabled="busy" type="number" min="0" max="2147483647" @input="clearTake" /></label></div></details>
        <div class="score"><table><thead><tr><th>#</th><th>{{ t('noteName') }}</th><th v-if="advanced">{{ t('singStart') }}</th><th v-if="advanced">{{ t('singLength') }}</th><th>{{ t(advanced ? 'singLyric' : 'lyricWord') }}</th></tr></thead><tbody><tr v-for="(note, index) in score.notes" :key="index"><td>{{ index + 1 }}</td><td><select v-if="!advanced" v-model.number="note.midi" :disabled="busy" :aria-label="t('noteName') + ' ' + (index + 1)" @change="clearTake"><option v-for="n in 61" :value="35+n" :key="n">{{ noteName(35+n) }}</option></select><input v-else v-model.number="note.midi" :disabled="busy" type="number" min="36" max="96" :aria-label="`${t('singPitch')} ${index + 1}`" @input="clearTake" /></td><td v-if="advanced">{{ (note.startTick / 960).toFixed(2) }}</td><td v-if="advanced">{{ (note.durationTick / 960).toFixed(2) }}</td><td><input :aria-invalid="invalidNote === index" v-model="note.lyric" :disabled="busy" maxlength="128" :aria-label="`${t(advanced ? 'singLyric' : 'lyricWord')} ${index + 1}`" @input="clearTake" /></td></tr></tbody></table></div>
        <div class="tools note-actions"><button :disabled="busy || score.notes.length >= 128" @click="addNote">{{ t('newNote') }}</button><button :disabled="busy || score.notes.length <= 1" @click="score.notes.pop(); clearTake()">{{ t('removeNote') }}</button></div>
        <div v-if="busy" class="job" role="status"><span>{{ phaseLabel }}</span><progress :value="progress" max="1"></progress><button @click="cancel">{{ t('cancel') }}</button></div>
        <div class="actions"><button class="primary" :disabled="busy || !status?.ready" @click="render">{{ t('singRender') }}</button><template v-if="take"><button @click="play">{{ t('speechPreview') }}</button><button @click="stop">{{ t('stopTitle') }}</button><button class="primary" @click="apply">{{ t('speechAdd') }}</button></template></div>
        <template v-if="take"><p class="result">{{ t('singResult', take.durationSec.toFixed(2), take.elapsedSec.toFixed(1)) }} <span v-if="take.cacheHit">{{ t('singCache') }}</span></p><label v-if="sourceTrack" class="mute"><input v-model="muteSource" type="checkbox" />{{ t('singMuteSource') }}</label><div class="phonemes" :aria-label="t('singPhonemes')"><span v-for="(p, i) in take.phonemes.filter(p => p.phoneme !== 'SP')" :key="i" :title="`${p.startSec.toFixed(2)} s · ${p.durationSec.toFixed(2)} s`">{{ p.phoneme.replace('en/', '') }}</span></div></template>
        <p v-if="message" class="message" role="status">{{ message }}</p>
        <details v-if="details"><summary>{{ t('advanced') }}</summary><code>{{ details }}</code></details>
        <footer>{{ t('singLicense') }} <a href="https://github.com/yqzhishen/qixuan-diffsinger" @click.prevent="terms('https://github.com/yqzhishen/qixuan-diffsinger')">Qixuan</a> · <a href="https://openvpi.github.io/vocoders/" @click.prevent="terms('https://openvpi.github.io/vocoders/')">OpenVPI</a></footer>
      </main>
    </section>
  </div>
</template>

<style scoped>
.note-actions{margin-top:8px} input[aria-invalid=true]{outline:2px solid var(--accent)}
.overlay{position:fixed;inset:0;z-index:1000;display:grid;place-items:center;background:color-mix(in srgb,var(--background) 68%,transparent)}
.dialog{width:min(920px,94vw);max-height:92vh;overflow:auto;background:var(--m3-glass-elevated);backdrop-filter:blur(var(--m3-blur-dialog)) saturate(118%);-webkit-backdrop-filter:blur(var(--m3-blur-dialog)) saturate(118%);color:var(--text);border:1px solid var(--m3-outline);border-radius:var(--m3-radius-dialog);box-shadow:var(--m3-shadow-dialog)}
header{display:flex;align-items:center;justify-content:space-between;padding:20px 24px;border-bottom:1px solid var(--m3-outline-variant)}h2{margin:0;font-size:20px;font-weight:600}main{padding:20px 24px}button,input,select{background:var(--m3-surface-control);color:var(--text);border:1px solid var(--m3-outline-variant);border-radius:var(--m3-radius-control);padding:8px 12px;font:inherit}button{border-radius:var(--m3-radius-pill);cursor:pointer;font-size:12px}button:hover:not(:disabled){background:var(--m3-surface-control-hover)}button:disabled,input:disabled,select:disabled{opacity:.42;cursor:default}.primary{background:var(--m3-primary);color:var(--m3-on-primary);border-color:transparent;font-weight:600}.engine{display:flex;justify-content:space-between;align-items:center;background:var(--m3-surface-recessed);padding:14px 16px;border:1px solid var(--m3-outline-variant);border-radius:14px}.engine strong{font-size:13.5px}.engine span{font-size:11.5px;color:var(--m3-text-muted)}.ready{color:var(--accent)!important}p{font-size:12px;line-height:1.55}.engine p{margin:6px 0 0;opacity:.65}.hint{color:var(--m3-text-muted);margin:14px 0}.tools,.options,.actions{display:flex;align-items:center;gap:8px;flex-wrap:wrap}.tools span{font-size:12px;color:var(--m3-text-muted)}.options{margin:14px 0}.options label{display:flex;align-items:center;gap:8px;font-size:12px}.options input{width:82px}details{font-size:12px;margin-top:12px}summary{cursor:pointer}details button{margin-right:8px}.path{word-break:break-all;opacity:.6}code{display:block;background:var(--m3-surface-recessed);border-radius:10px;padding:10px}.score{max-height:230px;overflow:auto;border:1px solid var(--m3-outline-variant);border-radius:12px;background:var(--m3-surface-recessed)}table{border-collapse:collapse;width:100%;font-size:12px;text-align:left}th{color:var(--m3-text-muted);position:sticky;top:0;background:var(--m3-glass-strong);padding:9px 10px;font-size:11px;font-weight:500}td{padding:5px 10px;border-top:1px solid var(--m3-outline-variant)}td:first-child{opacity:.5;width:24px}td input[type=number]{width:62px}td:last-child input{color:var(--text);width:100%;box-sizing:border-box;background:var(--m3-surface-control)}.actions{margin-top:16px}.job{display:flex;align-items:center;gap:12px;margin-top:14px;font-size:12px}.job progress{flex:1}.message{white-space:pre-wrap;color:var(--accent)}.result{font-variant-numeric:tabular-nums}.mute{display:flex;align-items:center;gap:8px;font-size:12px}.phonemes{display:flex;gap:4px;flex-wrap:wrap;margin-top:12px}.phonemes span{color:var(--text);padding:5px 10px;background:var(--m3-tonal-bg);border-radius:var(--m3-radius-pill);font-size:11.5px}footer{border-top:1px solid var(--m3-outline-variant);margin-top:16px;padding-top:12px;font-size:11px;line-height:1.6;color:var(--m3-text-subtle)}a{color:var(--accent)}
</style>
