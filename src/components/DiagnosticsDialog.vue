<script setup lang="ts">
import { onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { logStore } from "../logger";
import { t } from "../i18n";

const emit = defineEmits<{ close: [] }>();

interface DiagnosticsReport {
  appVersion: string;
  os: string;
  arch: string;
  memoryRssMb: number | null;
  pythonExecutable: string;
  pythonVersion: string | null;
  speechWorkerRunning: boolean;
  ffmpegAvailable: boolean;
  settings: { audio: { outputDevice: string | null; bufferSize: number; sampleRate: number } };
  audioDevices: { name: string; isDefault: boolean; sampleRates: number[]; channels: number[] }[];
  voiceProviders: { id: string; name: string; kind: string; available: boolean; configured: boolean; statusMessage: string }[];
  plugins: { manifest: { id: string; name: string; version: string; apiVersion: number }; enabled: boolean }[];
}

const report = ref<DiagnosticsReport | null>(null);
const error = ref("");
const copied = ref(false);

async function load() {
  error.value = "";
  try {
    report.value = await invoke<DiagnosticsReport>("get_diagnostics");
  } catch (e) {
    error.value = String(e);
  }
}

async function copyReport() {
  if (!report.value) return;
  try {
    await navigator.clipboard.writeText(JSON.stringify(report.value, null, 2));
    copied.value = true;
    window.setTimeout(() => (copied.value = false), 2000);
  } catch {
    // ignore clipboard errors
  }
}

onMounted(() => void load());
</script>

<template>
  <div class="overlay" @keydown.stop @pointerdown.self="emit('close')">
    <section class="dialog" role="dialog" aria-modal="true" :aria-label="t('diagTitle')">
      <header>
        <h2>{{ t("diagTitle") }}</h2>
        <div class="hdr-btns">
          <button class="btn" @click="load">{{ t("vbRefresh") }}</button>
          <button class="btn" :disabled="!report" @click="copyReport">{{ copied ? t("copied") : t("diagCopy") }}</button>
          <button class="btn" @click="emit('close')">{{ t("close") }}</button>
        </div>
      </header>

      <main v-if="report">
        <div class="grid">
          <div class="card">
            <h3>{{ t("diagSystem") }}</h3>
            <dl>
              <dt>{{ t("diagVersion") }}</dt><dd>EVE {{ report.appVersion }}</dd>
              <dt>OS / Arch</dt><dd>{{ report.os }} / {{ report.arch }}</dd>
              <dt>{{ t("diagMemory") }}</dt><dd>{{ report.memoryRssMb !== null ? `${report.memoryRssMb.toFixed(1)} MiB` : "N/A" }}</dd>
              <dt>FFmpeg</dt><dd>{{ report.ffmpegAvailable ? "Available" : "Not found on PATH" }}</dd>
            </dl>
          </div>

          <div class="card">
            <h3>{{ t("diagAudio") }}</h3>
            <dl>
              <dt>{{ t("sampleRate") }}</dt><dd>{{ report.settings.audio.sampleRate }} Hz</dd>
              <dt>{{ t("bufferSize") }}</dt><dd>{{ report.settings.audio.bufferSize }} samples</dd>
              <dt>{{ t("outputDevice") }}</dt><dd>{{ report.settings.audio.outputDevice || "System default" }}</dd>
              <dt>{{ t("diagDevicesCount") }}</dt><dd>{{ report.audioDevices.length }}</dd>
            </dl>
          </div>

          <div class="card">
            <h3>Python</h3>
            <dl>
              <dt>Executable</dt><dd>{{ report.pythonExecutable }}</dd>
              <dt>{{ t("diagVersion") }}</dt><dd>{{ report.pythonVersion || "Not found" }}</dd>
              <dt>{{ t("diagWorker") }}</dt><dd>{{ report.speechWorkerRunning ? "Running" : "Idle" }}</dd>
              <dt>{{ t("diagPlugins") }}</dt><dd>{{ report.plugins.length }}</dd>
            </dl>
          </div>
        </div>

        <section class="section">
          <h3>{{ t("diagProviders") }}</h3>
          <div v-for="p in report.voiceProviders" :key="p.id" class="row-item">
            <strong>{{ p.name }}</strong>
            <code>{{ p.kind }}</code>
            <span :class="p.configured ? 'ok' : 'muted'">{{ p.statusMessage }}</span>
          </div>
        </section>

        <section class="section" v-if="report.plugins.length">
          <h3>{{ t("diagPlugins") }}</h3>
          <div v-for="pl in report.plugins" :key="pl.manifest.id" class="row-item">
            <strong>{{ pl.manifest.name }}</strong>
            <code>v{{ pl.manifest.version }} (API v{{ pl.manifest.apiVersion }})</code>
            <span :class="pl.enabled ? 'ok' : 'muted'">{{ pl.enabled ? "Enabled" : "Disabled" }}</span>
          </div>
        </section>

        <section class="section">
          <h3>{{ t("diagLogs") }}</h3>
          <div class="log-box">
            <div v-for="(entry, idx) in logStore.entries.slice(-40).reverse()" :key="idx" class="log-line" :class="entry.level.toLowerCase()">
              <code>[{{ entry.level }}]</code> {{ entry.message }}
            </div>
            <p v-if="!logStore.entries.length" class="muted">{{ t("diagNoLogs") }}</p>
          </div>
        </section>
      </main>
      <p v-if="error" class="err">{{ error }}</p>
    </section>
  </div>
</template>

<style scoped>
.overlay { position: fixed; inset: 0; z-index: 1000; display: grid; place-items: center; background: color-mix(in srgb, var(--background) 80%, transparent); }
.dialog { width: min(820px, 94vw); max-height: 88vh; overflow: auto; background: var(--panel); color: var(--text); border: 1px solid var(--bar); border-radius: 8px; }
header { display: flex; justify-content: space-between; align-items: center; padding: 14px 20px; border-bottom: 1px solid var(--bar); }
h2 { margin: 0; font-size: 18px; }
h3 { margin: 0 0 8px; font-size: 12px; text-transform: uppercase; letter-spacing: 0.6px; color: var(--accent); }
.hdr-btns { display: flex; gap: 6px; }
main { padding: 16px 20px; display: flex; flex-direction: column; gap: 16px; }
.grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 12px; }
.card, .section { padding: 12px; background: var(--background); border: 1px solid rgba(255,255,255,0.06); border-radius: 6px; }
dl { display: grid; grid-template-columns: auto 1fr; gap: 6px 12px; margin: 0; font-size: 12px; }
dt { opacity: 0.6; }
dd { margin: 0; font-family: "JetBrains Mono", monospace; text-align: right; overflow-wrap: anywhere; }
.row-item { display: flex; gap: 12px; align-items: center; font-size: 12px; padding: 5px 0; border-bottom: 1px solid rgba(255,255,255,0.04); }
.row-item code { opacity: 0.65; }
.row-item span { margin-left: auto; }
.ok { color: #7cd992; }
.muted { opacity: 0.55; }
.log-box { max-height: 180px; overflow-y: auto; font-size: 11px; font-family: "JetBrains Mono", monospace; display: flex; flex-direction: column; gap: 3px; }
.log-line.error { color: #f08080; }
.log-line.warning { color: #f2cd65; }
.btn { background: var(--button); color: var(--button-text); border: 1px solid var(--bar); border-radius: 4px; padding: 6px 12px; font-size: 12px; cursor: pointer; }
.err { padding: 12px 20px; color: #f08080; }
</style>
