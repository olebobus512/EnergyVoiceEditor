<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { doc, insertClip, mutate, newId, selectedTrackObject } from "../project";
import { t } from "../i18n";

const emit = defineEmits<{ close: [] }>();

interface SubscriptionInfo {
  ok: boolean;
  tier: string;
  characterCount: number;
  characterLimit: number;
  nextResetUnix: number | null;
}

interface ElevenLabsVoice {
  voiceId: string;
  name: string;
  category: string;
  previewUrl: string | null;
}

interface ElevenLabsModel {
  modelId: string;
  name: string;
  description: string;
  canUseStyle: boolean;
  canUseSpeakerBoost: boolean;
  languages: string[];
}

interface SynthesisResult {
  path: string;
  durationSec: number;
  sampleRate: number;
  cached: boolean;
  charactersUsed: number;
}

const hasKey = ref(false);
const apiKeyInput = ref("");
const subscription = ref<SubscriptionInfo | null>(null);
const voices = ref<ElevenLabsVoice[]>([]);
const models = ref<ElevenLabsModel[]>([]);
const voiceId = ref("");
const modelId = ref("");
const text = ref("");
const stability = ref(0.5);
const similarityBoost = ref(0.75);
const style = ref(0.0);
const useSpeakerBoost = ref(true);
const busy = ref(false);
const message = ref("");
const isError = ref(false);
const take = ref<SynthesisResult | null>(null);
const confirmQuota = ref(false);

let previewAudio: HTMLAudioElement | undefined;
let previewUrl = "";
let disposed = false;

const selectedVoice = computed(() => voices.value.find((v) => v.voiceId === voiceId.value));
const selectedModel = computed(() => models.value.find((m) => m.modelId === modelId.value));
const quotaPct = computed(() => {
  if (!subscription.value || subscription.value.characterLimit <= 0) return 0;
  return Math.min(100, Math.round((subscription.value.characterCount / subscription.value.characterLimit) * 100));
});

function setMsg(textMsg: string, err = false) {
  message.value = textMsg;
  isError.value = err;
}

function stopPreview() {
  previewAudio?.pause();
  previewAudio = undefined;
  if (previewUrl) URL.revokeObjectURL(previewUrl);
  previewUrl = "";
}

async function refreshState() {
  try {
    hasKey.value = await invoke<boolean>("elevenlabs_has_api_key");
    if (hasKey.value) {
      await testConnection();
      await loadCatalog();
    }
  } catch (e) {
    setMsg(String(e), true);
  }
}

async function saveKey() {
  if (!apiKeyInput.value.trim()) return;
  busy.value = true;
  try {
    await invoke("elevenlabs_set_api_key", { apiKey: apiKeyInput.value });
    apiKeyInput.value = "";
    hasKey.value = true;
    setMsg(t("elKeySaved"));
    await testConnection();
    await loadCatalog();
  } catch (e) {
    setMsg(String(e), true);
  } finally {
    busy.value = false;
  }
}

async function removeKey() {
  busy.value = true;
  try {
    await invoke("elevenlabs_delete_api_key");
    hasKey.value = false;
    subscription.value = null;
    voices.value = [];
    models.value = [];
    setMsg(t("elKeyRemoved"));
  } catch (e) {
    setMsg(String(e), true);
  } finally {
    busy.value = false;
  }
}

async function testConnection() {
  busy.value = true;
  try {
    subscription.value = await invoke<SubscriptionInfo>("elevenlabs_test_connection");
    setMsg(t("elConnected", subscription.value.tier));
  } catch (e) {
    subscription.value = null;
    setMsg(String(e), true);
  } finally {
    busy.value = false;
  }
}

async function loadCatalog() {
  busy.value = true;
  try {
    const [vList, mList] = await Promise.all([
      invoke<ElevenLabsVoice[]>("elevenlabs_list_voices"),
      invoke<ElevenLabsModel[]>("elevenlabs_list_models"),
    ]);
    voices.value = vList;
    models.value = mList;
    if (!voices.value.some((v) => v.voiceId === voiceId.value)) {
      voiceId.value = voices.value[0]?.voiceId ?? "";
    }
    if (!models.value.some((m) => m.modelId === modelId.value)) {
      modelId.value =
        models.value.find((m) => m.modelId === "eleven_multilingual_v2")?.modelId ??
        models.value[0]?.modelId ??
        "";
    }
  } catch (e) {
    setMsg(String(e), true);
  } finally {
    busy.value = false;
  }
}

async function auditionVoice() {
  const url = selectedVoice.value?.previewUrl;
  if (!url) return;
  stopPreview();
  try {
    const bytes = await invoke<ArrayBuffer>("elevenlabs_preview_voice", { previewUrl: url });
    if (disposed) return;
    previewUrl = URL.createObjectURL(new Blob([bytes], { type: "audio/mpeg" }));
    previewAudio = new Audio(previewUrl);
    previewAudio.volume = doc.masterVolume;
    await previewAudio.play();
  } catch (e) {
    setMsg(String(e), true);
  }
}

function requestGenerate() {
  if (!voiceId.value || !modelId.value || !text.value.trim()) return;
  confirmQuota.value = true;
}

async function runGenerate() {
  confirmQuota.value = false;
  busy.value = true;
  take.value = null;
  stopPreview();
  setMsg("");
  try {
    const model = selectedModel.value;
    const res = await invoke<SynthesisResult>("elevenlabs_synthesize", {
      request: {
        voiceId: voiceId.value,
        modelId: modelId.value,
        text: text.value.trim(),
        stability: stability.value,
        similarityBoost: similarityBoost.value,
        style: model?.canUseStyle ? style.value : null,
        useSpeakerBoost: model?.canUseSpeakerBoost ? useSpeakerBoost.value : null,
      },
    });
    if (!disposed) {
      take.value = res;
      setMsg(res.cached ? t("elCachedHit") : t("elGenerated", res.charactersUsed));
      if (!res.cached) {
        void testConnection();
      }
    }
  } catch (e) {
    setMsg(String(e), true);
  } finally {
    busy.value = false;
  }
}

async function cancelGeneration() {
  await invoke("elevenlabs_cancel");
}

async function playTake() {
  if (!take.value) return;
  stopPreview();
  try {
    const data = await invoke<ArrayBuffer>("read_audio", { path: take.value.path });
    if (disposed) return;
    previewUrl = URL.createObjectURL(new Blob([data], { type: "audio/wav" }));
    previewAudio = new Audio(previewUrl);
    previewAudio.volume = doc.masterVolume;
    await previewAudio.play();
  } catch (e) {
    setMsg(String(e), true);
  }
}

function addToTimeline() {
  if (!take.value) return;
  const result = take.value;
  mutate(() => {
    let track = selectedTrackObject();
    if (!track || (track.type !== "voice" && track.type !== "audio")) {
      track = {
        id: newId(),
        name: `ElevenLabs · ${selectedVoice.value?.name ?? "TTS"}`,
        type: "voice",
        color: "#5BC0EB",
        height: "normal",
        volume: 0.85,
        pan: 0,
        muted: false,
        solo: false,
        clips: [],
      };
      doc.project.tracks.push(track);
    }
    const clip = {
      id: newId(),
      name: text.value.trim().slice(0, 32) || "ElevenLabs TTS",
      text: text.value.trim(),
      path: result.path,
      start: doc.playhead,
      duration: result.durationSec,
    };
    insertClip(track, clip);
    doc.selectedTrack = track.id;
    doc.selectedClips = [clip.id];
  });
  take.value = null;
  stopPreview();
  setMsg(t("speechAdded"));
}

onMounted(() => void refreshState());
onUnmounted(() => {
  disposed = true;
  stopPreview();
});
</script>

<template>
  <div class="overlay" @keydown.stop @pointerdown.self="emit('close')">
    <section class="dialog" role="dialog" aria-modal="true" :aria-label="t('elTitle')">
      <header>
        <div>
          <h2>{{ t("elTitle") }}</h2>
        </div>
        <button class="btn" :disabled="busy" @click="emit('close')">{{ t("close") }}</button>
      </header>

      <main>
        <p class="notice">{{ t("elTtsNotice") }}</p>

        <!-- API Key section -->
        <section class="block">
          <h3>{{ t("elApiKey") }}</h3>
          <div class="row" v-if="!hasKey">
            <input
              v-model="apiKeyInput"
              type="password"
              autocomplete="off"
              :placeholder="t('elKeyPlaceholder')"
              class="text-input"
            />
            <button class="btn primary" :disabled="busy || !apiKeyInput.trim()" @click="saveKey">{{ t("save") }}</button>
          </div>
          <div class="row" v-else>
            <span class="key-badge">{{ t("elKeyStored") }}</span>
            <button class="btn" :disabled="busy" @click="testConnection">{{ t("elTestConn") }}</button>
            <button class="btn" :disabled="busy" @click="loadCatalog">{{ t("vbRefresh") }}</button>
            <button class="btn danger" :disabled="busy" @click="removeKey">{{ t("elRemoveKey") }}</button>
          </div>

          <div v-if="subscription" class="quota-box">
            <div class="quota-head">
              <span>{{ subscription.tier.toUpperCase() }}</span>
              <span>{{ subscription.characterCount }} / {{ subscription.characterLimit }} chars</span>
            </div>
            <div class="quota-bar"><div class="quota-fill" :style="{ width: `${quotaPct}%` }"></div></div>
          </div>
        </section>

        <!-- Synthesis section -->
        <section v-if="hasKey" class="block">
          <div class="row">
            <label class="field">{{ t("voice") }}
              <select v-model="voiceId" :disabled="busy || !voices.length">
                <option v-for="v in voices" :key="v.voiceId" :value="v.voiceId">{{ v.name }} · {{ v.category }}</option>
              </select>
            </label>
            <button class="btn" :disabled="busy || !selectedVoice?.previewUrl" @click="auditionVoice">{{ t("speechPreview") }}</button>
          </div>

          <div class="row" style="margin-top: 10px;">
            <label class="field">{{ t("elModel") }}
              <select v-model="modelId" :disabled="busy || !models.length">
                <option v-for="m in models" :key="m.modelId" :value="m.modelId">{{ m.name }}</option>
              </select>
            </label>
          </div>

          <textarea
            v-model="text"
            :disabled="busy"
            maxlength="2500"
            :placeholder="t('textPlaceholder')"
          ></textarea>
          <div class="count">{{ text.length }} / 2500</div>

          <div class="sliders">
            <label>{{ t("elStability") }}: {{ stability.toFixed(2) }}
              <input v-model.number="stability" type="range" min="0" max="1" step="0.01" :disabled="busy" />
            </label>
            <label>{{ t("elSimilarity") }}: {{ similarityBoost.toFixed(2) }}
              <input v-model.number="similarityBoost" type="range" min="0" max="1" step="0.01" :disabled="busy" />
            </label>
            <label v-if="selectedModel?.canUseStyle">{{ t("elStyle") }}: {{ style.toFixed(2) }}
              <input v-model.number="style" type="range" min="0" max="1" step="0.01" :disabled="busy" />
            </label>
            <label v-if="selectedModel?.canUseSpeakerBoost" class="check-row">
              <input v-model="useSpeakerBoost" type="checkbox" :disabled="busy" />
              {{ t("elSpeakerBoost") }}
            </label>
          </div>

          <!-- Quota confirmation banner -->
          <div v-if="confirmQuota" class="quota-warn">
            <p>{{ t("elQuotaWarn", text.trim().length) }}</p>
            <div class="row">
              <button class="btn primary" @click="runGenerate">{{ t("elConfirmGenerate") }}</button>
              <button class="btn" @click="confirmQuota = false">{{ t("cancel") }}</button>
            </div>
          </div>

          <div class="row actions">
            <button v-if="!busy" class="btn primary" :disabled="!voiceId || !modelId || !text.trim()" @click="requestGenerate">{{ t("generate") }}</button>
            <button v-else class="btn danger" @click="cancelGeneration">{{ t("cancel") }}</button>
            <template v-if="take">
              <span class="meta">{{ take.durationSec.toFixed(2) }} s · {{ take.cached ? "CACHE" : "API" }}</span>
              <button class="btn" @click="playTake">{{ t("speechPreview") }}</button>
              <button class="btn" @click="stopPreview">{{ t("stopTitle") }}</button>
              <button class="btn primary" @click="addToTimeline">{{ t("speechAdd") }}</button>
            </template>
          </div>
        </section>

        <p v-if="message" role="status" class="message" :class="{ err: isError }">{{ message }}</p>
      </main>
    </section>
  </div>
</template>

<style scoped>
.overlay { position: fixed; inset: 0; z-index: 1000; display: grid; place-items: center; background: color-mix(in srgb, var(--background) 68%, transparent); }
.dialog { width: min(740px, 92vw); max-height: 88vh; overflow: auto; background: var(--m3-glass-elevated); backdrop-filter: blur(var(--m3-blur-dialog)) saturate(118%); -webkit-backdrop-filter: blur(var(--m3-blur-dialog)) saturate(118%); color: var(--text); border: 1px solid var(--m3-outline); border-radius: var(--m3-radius-dialog); box-shadow: var(--m3-shadow-dialog); }
header { display: flex; align-items: center; justify-content: space-between; padding: 18px 24px; border-bottom: 1px solid var(--m3-outline-variant); }
h2 { margin: 0; font-size: 20px; font-weight: 600; }
h3 { margin: 0 0 8px; font-size: 12.5px; font-weight: 600; color: var(--m3-text-muted); }
main { padding: 18px 24px 22px; display: flex; flex-direction: column; gap: 14px; }
.notice { margin: 0; padding: 10px 14px; font-size: 12px; background: var(--m3-surface-recessed); border-left: 3px solid var(--accent); border-radius: 10px; color: var(--m3-text-muted); }
.block { padding: 14px; background: var(--m3-surface-recessed); border: 1px solid var(--m3-outline-variant); border-radius: 14px; }
.row { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; }
.field { flex: 1; display: flex; flex-direction: column; gap: 6px; font-size: 12px; }
.text-input, select { background: var(--button); color: var(--text); border: 1px solid var(--bar); border-radius: 4px; padding: 7px 10px; font-size: 12px; }
.text-input { flex: 1; }
textarea { box-sizing: border-box; width: 100%; height: 110px; resize: vertical; margin-top: 12px; border: 1px solid var(--bar); background: var(--panel); color: var(--text); border-radius: 4px; padding: 10px; font: 13px/1.5 inherit; }
.count { font-size: 10px; text-align: right; opacity: 0.6; margin: 4px 0 10px; }
.sliders { display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 12px; font-size: 12px; }
.sliders label { display: flex; flex-direction: column; gap: 4px; }
.sliders .check-row { flex-direction: row; align-items: center; gap: 8px; }
input[type="range"], input[type="checkbox"] { accent-color: var(--accent); }
.btn { background: var(--m3-surface-control); color: var(--text); border: 1px solid var(--m3-outline-variant); border-radius: var(--m3-radius-pill); padding: 7px 14px; font: inherit; font-size: 12px; cursor: pointer; }
.btn:hover:not(:disabled) { background: var(--m3-surface-control-hover); }
.btn:disabled { opacity: 0.4; cursor: default; }
.btn.primary { background: var(--m3-primary); color: var(--m3-on-primary); border-color: transparent; font-weight: 600; }
.btn.danger { border-color: #c94a4a; color: #f08080; }
.key-badge { font-size: 12px; color: var(--accent); flex: 1; }
.quota-box { margin-top: 10px; }
.quota-head { display: flex; justify-content: space-between; font-size: 11px; font-family: "JetBrains Mono", monospace; margin-bottom: 4px; }
.quota-bar { height: 6px; background: var(--button); border-radius: 3px; overflow: hidden; }
.quota-fill { height: 100%; background: var(--accent); }
.quota-warn { margin-top: 12px; padding: 10px 12px; border: 1px solid var(--accent); border-radius: 4px; font-size: 12px; }
.quota-warn p { margin: 0 0 8px; }
.actions { margin-top: 12px; }
.meta { font-size: 11px; font-family: "JetBrains Mono", monospace; opacity: 0.75; }
.message { margin: 0; font-size: 12px; color: var(--accent); }
.message.err { color: #f08080; }
</style>
