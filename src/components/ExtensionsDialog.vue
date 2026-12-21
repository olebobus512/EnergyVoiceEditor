<script setup lang="ts">
import { onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { t } from "../i18n";
import { instrumentPlugins, refreshInstruments } from "../extensions";
import { doc, insertClip, mutate, newId, selectedTrackObject, type Note } from "../project";

const emit = defineEmits<{ close: [] }>();

interface PluginManifest {
  id: string;
  name: string;
  version: string;
  apiVersion: number;
  description: string;
  author: string;
  entry: string;
  capabilities: string[];
  dependencies: string[];
  permissions: string[];
}

interface InstalledPlugin {
  manifest: PluginManifest;
  enabled: boolean;
  path: string;
}

interface DependencyStatus {
  name: string;
  installed: boolean;
}

const busy = ref(false);
const message = ref("");
const script = ref("");
const trusted = ref(false);
const result = ref<{ name: string; tempo?: number; notes: Omit<Note, "id" | "velocity">[] } | null>(null);
const plugins = ref<InstalledPlugin[]>([]);
const depResults = ref<Record<string, DependencyStatus[]>>({});
let source = "";
let targetId = "";

async function refreshPlugins() {
  try {
    plugins.value = await invoke<InstalledPlugin[]>("plugin_list");
  } catch {
    plugins.value = [];
  }
}

async function installPlugin() {
  try {
    const path = await open({
      filters: [{ name: "EVE Plugin (manifest / zip)", extensions: ["json", "zip"] }],
    });
    if (typeof path !== "string") return;
    busy.value = true;
    await invoke("plugin_install", { path });
    await refreshPlugins();
    message.value = t("pluginInstalled");
  } catch (e) {
    message.value = String(e);
  } finally {
    busy.value = false;
  }
}

async function togglePlugin(p: InstalledPlugin) {
  try {
    await invoke("plugin_set_enabled", { id: p.manifest.id, enabled: !p.enabled });
    await refreshPlugins();
  } catch (e) {
    message.value = String(e);
  }
}

async function uninstallPlugin(id: string) {
  try {
    await invoke("plugin_uninstall", { id });
    await refreshPlugins();
    message.value = t("pluginRemoved");
  } catch (e) {
    message.value = String(e);
  }
}

async function checkDeps(id: string) {
  busy.value = true;
  try {
    depResults.value[id] = await invoke<DependencyStatus[]>("plugin_check_dependencies", { id });
  } catch (e) {
    message.value = String(e);
  } finally {
    busy.value = false;
  }
}

async function install() {
  try {
    const path = await open({ filters: [{ name: "Energy instrument", extensions: ["json"] }] });
    if (typeof path !== "string") return;
    busy.value = true;
    await invoke("install_instrument", { path });
    await refreshInstruments();
    message.value = t("extInstalled");
  } catch (e) {
    message.value = String(e);
  } finally {
    busy.value = false;
  }
}

async function chooseScript() {
  try {
    const path = await open({ filters: [{ name: "Python", extensions: ["py"] }] });
    if (typeof path === "string") {
      script.value = path;
      trusted.value = false;
      result.value = null;
    }
  } catch (e) {
    message.value = String(e);
  }
}

async function run() {
  if (!trusted.value || !script.value) return;
  busy.value = true;
  result.value = null;
  message.value = "";
  source = JSON.stringify(doc.project);
  targetId = selectedTrackObject()?.id ?? "";
  try {
    result.value = await invoke("run_python_preset", {
      path: script.value,
      input: JSON.stringify({ apiVersion: 1, project: doc.project, selectedTrackId: targetId }),
    });
  } catch (e) {
    message.value = String(e);
  } finally {
    busy.value = false;
  }
}

function apply() {
  if (!result.value) return;
  if (source !== JSON.stringify(doc.project)) {
    message.value = t("extProjectChanged");
    return;
  }
  const preset = result.value;
  mutate(() => {
    let track = doc.project.tracks.find((track) => track.id === targetId && track.type !== "audio");
    if (!track) {
      track = {
        id: newId(),
        name: preset.name,
        type: "instrument",
        instrument: "piano",
        color: "#D4C185",
        height: "normal",
        volume: 0.8,
        pan: 0,
        muted: false,
        solo: false,
        clips: [],
      };
      doc.project.tracks.push(track);
    }
    const tempo = preset.tempo ?? doc.project.tempo ?? 120;
    const scale = (doc.project.tempo ?? 120) / tempo;
    const notes = preset.notes.map((note) => ({
      ...note,
      id: newId(),
      velocity: 1,
      start: note.start * scale,
      duration: note.duration * scale,
    }));
    const clip = {
      id: newId(),
      name: preset.name,
      start: doc.playhead,
      duration: (Math.max(...notes.map((note) => note.start + note.duration)) * 60) / (doc.project.tempo ?? 120),
      path: "",
      notes,
    };
    insertClip(track, clip);
    doc.selectedTrack = track.id;
    doc.activeClipId = clip.id;
    doc.selectedClips = [clip.id];
  });
  result.value = null;
  message.value = t("extApplied");
}

onMounted(async () => {
  await Promise.all([
    refreshInstruments().catch((e) => (message.value = String(e))),
    refreshPlugins(),
  ]);
});
</script>

<template>
  <div class="overlay" @keydown.stop>
    <section class="dialog" role="dialog" aria-modal="true" :aria-label="t('extensions')">
      <header>
        <div>
          <h2>{{ t('extensions') }}</h2>
        </div>
        <button :disabled="busy" @click="emit('close')">{{ t('close') }}</button>
      </header>
      <main>
        <!-- Instrument Presets (v1) -->
        <section>
          <h3>{{ t('extInstruments') }}</h3>
          <p>{{ t('extInstrumentHint') }}</p>
          <button :disabled="busy" @click="install">{{ t('extInstall') }}</button>
          <div v-for="item in instrumentPlugins" :key="item.id" class="item">
            <strong>{{ item.name }}</strong>
            <code>plugin:{{ item.id }}</code>
            <span>v{{ item.version }}</span>
          </div>
          <p v-if="!instrumentPlugins.length">{{ t('extEmpty') }}</p>
        </section>

        <!-- Python Plugin Manager (v2) -->
        <section>
          <h3>{{ t('pluginManagerTitle') }}</h3>
          <p>{{ t('pluginIsolationNote') }}</p>
          <button :disabled="busy" @click="installPlugin">{{ t('pluginInstall') }}</button>
          <div v-for="p in plugins" :key="p.manifest.id" class="plugin-card">
            <div class="plugin-head">
              <strong>{{ p.manifest.name }}</strong>
              <code>{{ p.manifest.id }} · v{{ p.manifest.version }} (API v{{ p.manifest.apiVersion }})</code>
              <button @click="togglePlugin(p)">{{ p.enabled ? t('pluginDisable') : t('pluginEnable') }}</button>
              <button @click="checkDeps(p.manifest.id)">{{ t('pluginCheckDeps') }}</button>
              <button class="danger" @click="uninstallPlugin(p.manifest.id)">{{ t('pluginRemove') }}</button>
            </div>
            <p v-if="p.manifest.description" class="desc">{{ p.manifest.description }}</p>
            <div v-if="p.manifest.permissions.length" class="tags">
              <span>{{ t('pluginPermissions') }}:</span>
              <code v-for="perm in p.manifest.permissions" :key="perm">{{ perm }}</code>
            </div>
            <div v-if="depResults[p.manifest.id]" class="tags">
              <code v-for="d in depResults[p.manifest.id]" :key="d.name" :class="{ ok: d.installed, miss: !d.installed }">
                {{ d.name }}: {{ d.installed ? "OK" : "MISSING" }}
              </code>
            </div>
          </div>
          <p v-if="!plugins.length">{{ t('pluginEmpty') }}</p>
        </section>

        <!-- Standalone Python script (v1) -->
        <section>
          <h3>{{ t('extPython') }}</h3>
          <p>{{ t('extPythonHint') }}</p>
          <button :disabled="busy" @click="chooseScript">{{ t('extChoose') }}</button>
          <code class="path">{{ script }}</code>
          <label v-if="script">
            <input v-model="trusted" type="checkbox" :disabled="busy" />
            {{ t('extTrust') }}
          </label>
          <button class="primary" :disabled="busy || !trusted || !script" @click="run">
            {{ busy ? t('extRunning') : t('extRun') }}
          </button>
          <div v-if="result" class="result">
            <strong>{{ result.name }}</strong>
            <p>{{ t('extResult', result.notes.length) }}</p>
            <button class="primary" @click="apply">{{ t('extApply') }}</button>
          </div>
        </section>

        <p v-if="message" role="status" class="message">{{ message }}</p>
      </main>
    </section>
  </div>
</template>

<style scoped>
.overlay { position: fixed; inset: 0; z-index: 1000; display: grid; place-items: center; background: color-mix(in srgb, var(--background) 68%, transparent); }
.dialog { width: min(760px, 90vw); max-height: 88vh; overflow: auto; color: var(--text); background: var(--m3-glass-elevated); backdrop-filter: blur(var(--m3-blur-dialog)) saturate(118%); -webkit-backdrop-filter: blur(var(--m3-blur-dialog)) saturate(118%); border: 1px solid var(--m3-outline); border-radius: var(--m3-radius-dialog); box-shadow: var(--m3-shadow-dialog); }
header { display: flex; align-items: center; justify-content: space-between; padding: 20px 24px; border-bottom: 1px solid var(--m3-outline-variant); }
h2 { margin: 0; font-size: 20px; font-weight: 600; }
main { padding: 0 24px 20px; }
section section { padding: 16px 0; border-bottom: 1px solid var(--m3-outline-variant); }
h3 { margin: 0 0 8px; font-size: 13.5px; font-weight: 600; }
p { font-size: 12px; line-height: 1.55; color: var(--m3-text-muted); margin: 4px 0 10px; }
button { border: 1px solid var(--m3-outline-variant); border-radius: var(--m3-radius-pill); background: var(--m3-surface-control); color: var(--text); padding: 7px 14px; font: inherit; font-size: 12px; cursor: pointer; }
button:hover:not(:disabled) { background: var(--m3-surface-control-hover); }
button:disabled { opacity: 0.4; cursor: default; }
button.danger { border-color: color-mix(in srgb, var(--m3-danger) 50%, transparent); color: #f08080; }
.primary { background: var(--m3-primary); color: var(--m3-on-primary); font-weight: 600; border-color: transparent; }
.item { display: flex; gap: 16px; align-items: center; padding: 10px 0; font-size: 12px; }
.item code { flex: 1; opacity: 0.65; }
.plugin-card { margin-top: 10px; padding: 10px 12px; background: var(--background); border: 1px solid rgba(255,255,255,0.08); border-radius: 4px; }
.plugin-head { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; font-size: 12px; }
.plugin-head code { flex: 1; opacity: 0.65; }
.desc { margin: 6px 0 0; }
.tags { display: flex; gap: 6px; flex-wrap: wrap; align-items: center; margin-top: 6px; font-size: 11px; }
.tags code { padding: 2px 6px; background: var(--panel); border-radius: 3px; }
.tags code.ok { color: #7cd992; }
.tags code.miss { color: #f08080; }
label { display: flex; align-items: start; gap: 8px; font-size: 12px; line-height: 1.5; margin: 12px 0; }
.path { display: block; font-size: 11px; overflow-wrap: anywhere; margin: 10px 0; }
.result { margin-top: 12px; padding: 12px; border: 1px solid var(--accent); border-radius: 4px; }
.message { color: var(--accent); white-space: pre-wrap; font-size: 12px; margin-top: 12px; }
</style>
