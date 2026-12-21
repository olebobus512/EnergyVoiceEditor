<script setup lang="ts">
import { onMounted, reactive, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { LOCALES, t, type MessageKey } from "../i18n";
import {
  COLOR_KEYS,
  PRESETS,
  cloneSettings,
  persistSettings,
  settings,
  type ColorKey,
  type Preset,
} from "../settings";

interface AudioDeviceInfo {
  name: string;
  isDefault: boolean;
  sampleRates: number[];
  channels: number[];
}

const emit = defineEmits<{ saved: []; close: [] }>();

const draft = reactive(cloneSettings(settings));
const error = ref("");
const audioDevices = ref<AudioDeviceInfo[]>([]);
const UI_SCALES = [0.85, 1, 1.15, 1.25];
const BUFFER_SIZES = [128, 256, 512, 1024, 2048];
const SAMPLE_RATES = [44100, 48000, 96000];

onMounted(async () => {
  try {
    audioDevices.value = await invoke<AudioDeviceInfo[]>("list_audio_devices");
  } catch {
    audioDevices.value = [];
  }
});

const PRESET_IDS: Preset[] = ["concept", "light", "ocean", "custom"];
const PRESET_LABELS: Record<Preset, MessageKey> = {
  concept: "presetConcept",
  light: "presetLight",
  ocean: "presetOcean",
  custom: "presetCustom",
};
const COLOR_LABELS: Record<ColorKey, MessageKey> = {
  background: "colorBackground",
  panel: "colorPanel",
  bar: "colorBar",
  barText: "colorBarText",
  button: "colorButton",
  buttonText: "colorButtonText",
  text: "colorText",
  accent: "colorAccent",
};

function applyPreset(preset: Exclude<Preset, "custom">) {
  draft.theme.preset = preset;
  draft.theme.colors = { ...PRESETS[preset].colors };
}

function setColor(key: ColorKey, value: string) {
  draft.theme.colors[key] = value;
  draft.theme.preset = "custom";
}

async function save() {
  error.value = "";
  try {
    // Start from the latest settings so workspace and recent projects changed while the dialog was open survive.
    const latest = cloneSettings(settings);
    await persistSettings({
      ...latest,
      workspace: {
        ...latest.workspace,
        pianoRoll: draft.workspace.pianoRoll,
        terminal: draft.workspace.terminal,
        uiScale: draft.workspace.uiScale,
      },
      audio: cloneSettings(draft).audio,
      language: draft.language,
      theme: cloneSettings(draft).theme,
    });
    emit("saved");
  } catch (e) {
    error.value = t("saveFailed", String(e));
  }
}

function inputValue(event: Event): string {
  return (event.target as HTMLInputElement).value;
}
</script>

<template>
  <div class="overlay" @pointerdown.self="emit('close')">
    <div class="dialog" role="dialog" :aria-label="t('settingsTitle')">
      <div class="dialog-header">
        <span>{{ t("settingsTitle") }}</span>
        <button class="btn small" :title="t('close')" @click="emit('close')">×</button>
      </div>

      <div class="dialog-body">
        <section>
          <h3>{{ t("language") }}</h3>
          <div class="m3e-group row">
            <button
              v-for="locale in LOCALES"
              :key="locale.code"
              class="btn"
              :aria-pressed="draft.language === locale.code"
              :class="{ active: draft.language === locale.code }"
              @click="draft.language = locale.code"
            >{{ locale.label }}</button>
          </div>
        </section>

        <section>
          <h3>{{ t("theme") }}</h3>
          <div class="row">
            <span class="label">{{ t("preset") }}</span>
            <div class="m3e-group">
              <button
                v-for="preset in PRESET_IDS"
                :key="preset"
                class="btn"
                :class="{ active: draft.theme.preset === preset }"
                :disabled="preset === 'custom'"
                @click="applyPreset(preset as Exclude<Preset, 'custom'>)"
              >{{ t(PRESET_LABELS[preset]) }}</button>
            </div>
          </div>
        </section>

        <section>
          <h3>{{ t("panels") }}</h3>
          <div class="row">
            <label><input type="checkbox" v-model="draft.workspace.pianoRoll" /> {{ t("showPianoRoll") }}</label>
            <label><input type="checkbox" v-model="draft.workspace.terminal" /> {{ t("showTerminal") }}</label>
          </div>
          <div class="row" style="margin-top: 8px;">
            <span class="label">{{ t("uiScale") }}</span>
            <div class="m3e-group">
              <button
                v-for="scale in UI_SCALES"
                :key="scale"
                class="btn"
                :class="{ active: Math.abs((draft.workspace.uiScale ?? 1) - scale) < 0.01 }"
                @click="draft.workspace.uiScale = scale"
              >{{ Math.round(scale * 100) }}%</button>
            </div>
          </div>
        </section>

        <section>
          <h3>{{ t("diagAudio") }}</h3>
          <div class="audio-grid">
            <label class="audio-field">
              <span>{{ t("outputDevice") }}</span>
              <select v-model="draft.audio.outputDevice" class="select-input">
                <option :value="null">{{ t("systemDefault") }}</option>
                <option v-for="dev in audioDevices" :key="dev.name" :value="dev.name">
                  {{ dev.name }}{{ dev.isDefault ? " ★" : "" }}
                </option>
              </select>
            </label>
            <label class="audio-field">
              <span>{{ t("bufferSize") }}</span>
              <select v-model.number="draft.audio.bufferSize" class="select-input">
                <option v-for="sz in BUFFER_SIZES" :key="sz" :value="sz">{{ sz }}</option>
              </select>
            </label>
            <label class="audio-field">
              <span>{{ t("sampleRate") }}</span>
              <select v-model.number="draft.audio.sampleRate" class="select-input">
                <option v-for="sr in SAMPLE_RATES" :key="sr" :value="sr">{{ sr }} Hz</option>
              </select>
            </label>
          </div>
        </section>
        <details>
          <summary>{{ t("manualColors") }}</summary>
          <div class="grid">
            <label v-for="key in COLOR_KEYS" :key="key" class="color-item">
              <input
                type="color"
                :value="draft.theme.colors[key]"
                @input="setColor(key, inputValue($event))"
              />
              <span>{{ t(COLOR_LABELS[key]) }}</span>
              <code>{{ draft.theme.colors[key] }}</code>
            </label>
          </div>
        </details>

        <p v-if="error" class="error">{{ error }}</p>
      </div>

      <div class="dialog-footer">
        <button class="btn" @click="applyPreset('concept')">{{ t("reset") }}</button>
        <span class="spacer"></span>
        <button class="btn" @click="emit('close')">{{ t("cancel") }}</button>
        <button class="btn active" @click="save">{{ t("save") }}</button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.overlay {
  position: fixed;
  inset: 0;
  z-index: 40;
  display: flex;
  align-items: center;
  justify-content: center;
  background: rgba(0, 0, 0, 0.55);
}

.dialog {
  width: min(640px, 92vw);
  max-height: 86vh;
  display: flex;
  flex-direction: column;
  background: var(--m3-glass-elevated);
  backdrop-filter: blur(var(--m3-blur-dialog)) saturate(140%);
  -webkit-backdrop-filter: blur(var(--m3-blur-dialog)) saturate(140%);
  color: var(--text);
  border: 1px solid var(--m3-outline);
  border-radius: var(--m3-radius-dialog);
  overflow: hidden;
  box-shadow: var(--m3-shadow-dialog);
}

.dialog .btn {
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-control);
  color: var(--text);
  padding: 7px 14px;
  font: inherit;
  font-size: 12.5px;
  font-weight: 500;
  cursor: pointer;
}

.dialog .btn.active {
  background: var(--m3-primary);
  color: var(--m3-on-primary);
  border-color: transparent;
  font-weight: 600;
}

.audio-grid {
  display: grid;
  grid-template-columns: 2fr 1fr 1fr;
  gap: 10px;
}

.audio-field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 12px;
}

.select-input {
  background: var(--button);
  color: var(--text);
  border: 1px solid var(--bar);
  border-radius: 4px;
  padding: 5px 8px;
  font-size: 12px;
}

.dialog-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 8px 12px;
  background: var(--bar);
  color: var(--bar-text);
  font-size: 16px;
  font-weight: 600;
}

.dialog-body {
  display: flex;
  flex-direction: column;
  gap: 18px;
  padding: 18px 20px;
  overflow-y: auto;
}

h3 {
  margin: 0 0 8px;
  font-size: 14px;
}

.row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.label {
  opacity: 0.7;
  margin-right: 4px;
}

summary { cursor:pointer; padding:8px 0; }
.grid {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  gap: 10px 20px;
}

.color-item {
  display: flex;
  align-items: center;
  gap: 10px;
  font-size: 13px;
}

.color-item input[type="color"] {
  width: 40px;
  height: 28px;
  padding: 0;
  border: none;
  background: transparent;
  cursor: pointer;
}

.color-item code {
  margin-left: auto;
  opacity: 0.7;
}

.dialog-footer {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 12px 20px;
  border-top: 1px solid var(--button);
}

.spacer {
  flex: 1;
}

.error {
  color: #ff6b6b;
  margin: 0;
}

.btn {
  height: 30px;
  padding: 0 14px;
  border: 2px solid transparent;
  border-radius: 5px;
  background: var(--button);
  color: var(--button-text);
  font: 500 13px Inter, Avenir, Helvetica, Arial, sans-serif;
  cursor: pointer;
}

.btn.small {
  height: 26px;
  padding: 0 8px;
}

.btn.active {
  border-color: var(--accent);
}

.btn:disabled {
  opacity: 0.5;
  cursor: default;
}
</style>
