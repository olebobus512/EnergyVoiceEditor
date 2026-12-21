<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, reactive, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { LOCALES, t, type MessageKey } from "../i18n";
import {
  ACCENT_SWATCHES,
  COLOR_KEYS,
  DEFAULT_AUDIO,
  DEFAULT_FILES,
  DEFAULT_GENERAL,
  DEFAULT_PERFORMANCE,
  DEFAULT_PRIVACY,
  DEFAULT_THEME,
  DEFAULT_WORKSPACE,
  PRESETS,
  applySettings,
  cloneSettings,
  exportThemeJson,
  parseThemeJson,
  persistSettings,
  settings,
  type ColorKey,
  type Preset,
} from "../settings";
import {
  SHORTCUTS,
  eventToCombo,
  findShortcutConflicts,
  getAllShortcuts,
  setShortcutOverrides,
  type ActionId,
} from "../shortcuts";
import M3Icon, { type M3IconName } from "./M3Icon.vue";

type CategoryId =
  | "general"
  | "appearance"
  | "editor"
  | "audio"
  | "engines"
  | "performance"
  | "plugins"
  | "shortcuts"
  | "files"
  | "privacy"
  | "about";

interface AudioDeviceInfo {
  name: string;
  isDefault: boolean;
  sampleRates: number[];
  channels: number[];
}

interface AudioEnvInfo {
  backend: string;
  outputDevices: AudioDeviceInfo[];
  inputDevices: AudioDeviceInfo[];
}

interface VoiceEngineStatus {
  id: string;
  name: string;
  kind: "local" | "cloud";
  category: "speech" | "singing";
  status: "ready" | "missing_dependency" | "not_configured" | "disabled" | "unavailable";
  detail: string;
  voicesCount: number | null;
  path: string | null;
}

interface InstalledPlugin {
  id: string;
  name: string;
  version: string;
  description: string;
  enabled: boolean;
  dependencies: string[];
  permissions: string[];
}

interface StorageStats {
  rendersCacheBytes: number;
  singingCacheBytes: number;
  speechGeneratedBytes: number;
  elevenlabsCacheBytes: number;
  autosaveBytes: number;
  totalCacheBytes: number;
  configDir: string;
  dataDir: string;
  voicesDir: string;
  voicebanksDir: string;
  cpuCores: number;
  memoryRssMb: number | null;
}

interface UpdateCheckResult {
  currentVersion: string;
  latestVersion: string | null;
  updateAvailable: boolean;
  releaseUrl: string;
  message: string;
}

const emit = defineEmits<{
  saved: [];
  close: [];
  openVoicebanks: [];
  openElevenlabs: [];
  openSinging: [];
  openCatalog: [];
  openDiagnostics: [];
  openExtensions: [];
  resetWorkspace: [];
}>();

const originalSnapshot = cloneSettings(settings);
const draft = reactive(cloneSettings(settings));
const activeCategory = ref<CategoryId>("general");
const searchQuery = ref("");
const shortcutSearch = ref("");
const capturingAction = ref<ActionId | null>(null);
const error = ref("");
const statusMsg = ref("");
const audioMsg = ref("");
const audioError = ref("");
const themeMsg = ref("");
const updateMsg = ref("");
const testingAudio = ref(false);
const checkingUpdates = ref(false);
const hasElevenLabsKey = ref(false);
const appVersion = ref("0.1.0");
const gpuRenderer = ref("—");
const midiDevices = ref<{ name: string; state: string; type: string }[]>([]);
const midiUnsupported = ref(false);

const audioEnv = ref<AudioEnvInfo>({ backend: "—", outputDevices: [], inputDevices: [] });
const engines = ref<VoiceEngineStatus[]>([]);
const onnxProviders = ref<string[]>(["CPUExecutionProvider"]);
const plugins = ref<InstalledPlugin[]>([]);
const pluginDepsMsg = ref<Record<string, string>>({});
const storage = ref<StorageStats | null>(null);

const contentRef = ref<HTMLElement | null>(null);
const scrollMemory = reactive<Partial<Record<CategoryId, number>>>({});
const dialogSize = reactive<{ w: number | null; h: number | null }>({ w: null, h: null });
let resizeState: { startX: number; startY: number; startW: number; startH: number } | null = null;
let savedSuccessfully = false;

const CATEGORIES: { id: CategoryId; label: MessageKey; icon: M3IconName; keywords: string }[] = [
  { id: "general", label: "stCatGeneral", icon: "settings", keywords: "language startup autosave update язык запуск обновления" },
  { id: "appearance", label: "stCatAppearance", icon: "palette", keywords: "theme color blur glass opacity spotlight glow font compact scale light ocean amoled custom тема цвет стекло свечение курсор масштаб шрифт" },
  { id: "editor", label: "stCatEditor", icon: "music", keywords: "piano roll timeline snap grid zoom panel terminal layout редактор сетка терминал панель" },
  { id: "audio", label: "stCatAudio", icon: "audioWave", keywords: "audio midi device sample rate buffer latency test wasapi аудио устройство задержка буфер тест" },
  { id: "engines", label: "stCatEngines", icon: "mic", keywords: "sapi piper diffsinger qixuan elevenlabs evbank voicebank engine голос движок синтез" },
  { id: "performance", label: "stCatPerformance", icon: "bolt", keywords: "cpu gpu onnx threads cache low power memory rss производительность потоки кэш" },
  { id: "plugins", label: "stCatPlugins", icon: "puzzle", keywords: "python plugin extension dependency permission плагины расширения python" },
  { id: "shortcuts", label: "stCatShortcuts", icon: "keyboard", keywords: "keyboard shortcut keybind hotkey conflict клавиши сочетания" },
  { id: "files", label: "stCatFiles", icon: "folder", keywords: "project export folder autosave backup cache storage файлы папки автосохранение бэкап кэш" },
  { id: "privacy", label: "stCatPrivacy", icon: "shield", keywords: "privacy cloud telemetry network api key vault конфиденциальность облако ключ" },
  { id: "about", label: "stCatAbout", icon: "info", keywords: "about version license github suharik о программе версия лицензия" },
];

const UI_SCALES = [0.85, 1, 1.15, 1.25];
const FONT_SIZES = [12, 13, 14, 15, 16, 18];
const BUFFER_SIZES = [128, 256, 512, 1024, 2048];
const SAMPLE_RATES = [44100, 48000, 88200, 96000, 192000];
const GRID_DIVS = [4, 8, 16, 32];
const AUTOSAVE_OPTIONS = [0, 30, 60, 120, 300];
const THUMB_PRESETS: Exclude<Preset, "custom">[] = ["concept", "light", "ocean", "amoled"];

const PRESET_LABELS: Record<Preset, MessageKey> = {
  concept: "stPresetEnergy",
  light: "presetLight",
  ocean: "presetOcean",
  amoled: "stPresetAmoled",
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

const ACTION_LABELS: Record<ActionId, MessageKey> = {
  newProject: "newProject",
  openProject: "openProject",
  save: "save",
  saveAs: "saveAs",
  undo: "undo",
  redo: "redo",
  cut: "cut",
  copy: "copy",
  paste: "paste",
  duplicate: "duplicate",
  delete: "delete",
  selectAll: "selectAll",
  playPause: "playClipTitle",
  escape: "close",
};

const filteredCategories = computed(() => {
  const q = searchQuery.value.trim().toLowerCase();
  if (!q) return CATEGORIES;
  return CATEGORIES.filter((cat) => {
    const label = t(cat.label).toLowerCase();
    return label.includes(q) || cat.keywords.toLowerCase().includes(q);
  });
});

const latencyMs = computed(() => {
  const sr = draft.audio.sampleRate || 48000;
  return ((draft.audio.bufferSize / sr) * 1000).toFixed(1);
});

const shortcutConflicts = computed(() => findShortcutConflicts(draft.shortcuts));
const resolvedShortcuts = computed(() => getAllShortcuts(draft.shortcuts));

const filteredActions = computed(() => {
  const q = shortcutSearch.value.trim().toLowerCase();
  return (Object.keys(SHORTCUTS) as ActionId[]).filter((id) => {
    if (!q) return true;
    return t(ACTION_LABELS[id]).toLowerCase().includes(q) || resolvedShortcuts.value[id].toLowerCase().includes(q);
  });
});

const isDirty = computed(() => JSON.stringify(draft) !== JSON.stringify(originalSnapshot));

const dialogStyle = computed(() => {
  if (!dialogSize.w || !dialogSize.h) return {};
  return { width: `${dialogSize.w}px`, height: `${dialogSize.h}px` };
});

// Live preview of visual appearance settings + instant language/RTL preview!
watch(
  () => ({
    language: draft.language,
    theme: draft.theme,
    uiScale: draft.workspace.uiScale,
    lowPower: draft.performance.lowPowerMode,
  }),
  () => {
    applySettings(draft);
  },
  { deep: true },
);

async function switchCategory(id: CategoryId) {
  if (contentRef.value) {
    scrollMemory[activeCategory.value] = contentRef.value.scrollTop;
  }
  activeCategory.value = id;
  capturingAction.value = null;
  await nextTick();
  if (contentRef.value) {
    contentRef.value.scrollTop = scrollMemory[id] ?? 0;
  }
  if (id === "engines" && !engines.value.length) void loadEngines();
  if (id === "plugins" && !plugins.value.length) void loadPlugins();
  if ((id === "files" || id === "performance") && !storage.value) void loadStorage();
  if (id === "privacy") void loadVaultStatus();
}

function applyPreset(preset: Exclude<Preset, "custom">) {
  draft.theme.preset = preset;
  draft.theme.colors = { ...PRESETS[preset].colors };
}

function setColor(key: ColorKey, value: string) {
  draft.theme.colors[key] = value;
  draft.theme.preset = "custom";
}

function resetCategory() {
  switch (activeCategory.value) {
    case "general":
      Object.assign(draft.general, DEFAULT_GENERAL);
      draft.language = "en";
      break;
    case "appearance":
      Object.assign(draft.theme, { ...DEFAULT_THEME, colors: { ...PRESETS.concept.colors } });
      draft.workspace.uiScale = 1;
      break;
    case "editor":
      Object.assign(draft.workspace, { ...DEFAULT_WORKSPACE, uiScale: draft.workspace.uiScale });
      break;
    case "audio":
      Object.assign(draft.audio, DEFAULT_AUDIO);
      break;
    case "performance":
      Object.assign(draft.performance, DEFAULT_PERFORMANCE);
      break;
    case "shortcuts":
      draft.shortcuts = {};
      break;
    case "files":
      Object.assign(draft.files, DEFAULT_FILES);
      break;
    case "privacy":
      Object.assign(draft.privacy, DEFAULT_PRIVACY);
      break;
  }
  statusMsg.value = t("stApplied");
}

function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${bytes} B`;
}

function autosaveLabel(sec: number): string {
  if (sec === 0) return t("stAutosaveOff");
  if (sec >= 60) return t("stAutosaveMinutes", sec / 60);
  return t("stAutosaveSeconds", sec);
}

async function loadAudioEnv() {
  try {
    audioEnv.value = await invoke<AudioEnvInfo>("list_audio_environment");
  } catch {
    try {
      const devices = await invoke<AudioDeviceInfo[]>("list_audio_devices");
      audioEnv.value = { backend: "Default", outputDevices: devices, inputDevices: [] };
    } catch {
      audioEnv.value = { backend: "—", outputDevices: [], inputDevices: [] };
    }
  }
}

async function scanMidi() {
  midiDevices.value = [];
  midiUnsupported.value = false;
  const nav = navigator as Navigator & { requestMIDIAccess?: () => Promise<any> };
  if (typeof nav.requestMIDIAccess !== "function") {
    midiUnsupported.value = true;
    return;
  }
  try {
    const access = await nav.requestMIDIAccess();
    const list: { name: string; state: string; type: string }[] = [];
    for (const input of access.inputs.values()) {
      list.push({ name: input.name || input.id, state: input.state, type: "Input" });
    }
    for (const output of access.outputs.values()) {
      list.push({ name: output.name || output.id, state: output.state, type: "Output" });
    }
    midiDevices.value = list;
  } catch {
    midiUnsupported.value = true;
  }
}

async function testAudioOutput() {
  testingAudio.value = true;
  audioMsg.value = "";
  audioError.value = "";
  try {
    const res = await invoke<string>("test_audio_output", {
      deviceName: draft.audio.outputDevice,
      sampleRate: draft.audio.sampleRate,
    });
    audioMsg.value = res;
  } catch (e) {
    audioError.value = String(e);
  } finally {
    testingAudio.value = false;
  }
}

async function applyAudioOnly() {
  audioMsg.value = "";
  audioError.value = "";
  try {
    const latest = cloneSettings(settings);
    latest.audio = cloneSettings(draft).audio;
    await persistSettings(latest);
    originalSnapshot.audio = cloneSettings(draft).audio;
    audioMsg.value = t("stApplied");
  } catch (e) {
    audioError.value = String(e);
  }
}

async function loadEngines() {
  try {
    engines.value = await invoke<VoiceEngineStatus[]>("get_voice_engines_status");
  } catch (e) {
    error.value = String(e);
  }
}

async function loadOnnxProviders() {
  try {
    const list = await invoke<string[]>("singing_onnx_providers");
    if (Array.isArray(list) && list.length) onnxProviders.value = list;
  } catch {
    onnxProviders.value = ["CPUExecutionProvider"];
  }
}

async function loadPlugins() {
  try {
    plugins.value = await invoke<InstalledPlugin[]>("plugin_list");
  } catch {
    plugins.value = [];
  }
}

async function togglePlugin(p: InstalledPlugin) {
  try {
    await invoke("plugin_set_enabled", { id: p.id, enabled: !p.enabled });
    await loadPlugins();
  } catch (e) {
    error.value = String(e);
  }
}

async function checkPluginDeps(id: string) {
  try {
    const res = await invoke<Record<string, boolean>>("plugin_check_dependencies", { id });
    const summary = Object.entries(res)
      .map(([k, ok]) => `${k}: ${ok ? "OK" : "missing"}`)
      .join(", ");
    pluginDepsMsg.value[id] = summary || "OK";
  } catch (e) {
    pluginDepsMsg.value[id] = String(e);
  }
}

async function installPlugin() {
  try {
    const picked = await openDialog({
      multiple: false,
      filters: [{ name: "EVE Plugin", extensions: ["json", "zip"] }],
    });
    if (typeof picked !== "string") return;
    await invoke("plugin_install", { path: picked });
    await loadPlugins();
  } catch (e) {
    error.value = String(e);
  }
}

async function removePlugin(id: string) {
  try {
    await invoke("plugin_uninstall", { id });
    await loadPlugins();
  } catch (e) {
    error.value = String(e);
  }
}

async function loadStorage() {
  try {
    storage.value = await invoke<StorageStats>("get_storage_stats");
  } catch {
    storage.value = null;
  }
}

async function clearCaches() {
  try {
    const res = await invoke<{ removedFiles: number; freedBytes: number }>("clear_app_caches");
    statusMsg.value = t("stCachesCleared", res.removedFiles, formatBytes(res.freedBytes));
    await loadStorage();
  } catch (e) {
    error.value = String(e);
  }
}

async function pickFolder(field: "projectsDir" | "exportsDir") {
  const picked = await openDialog({ directory: true, multiple: false });
  if (typeof picked === "string") {
    draft.files[field] = picked;
  }
}

async function openFolderPath(path: string) {
  if (!path) return;
  try {
    await revealItemInDir(path);
  } catch (e) {
    error.value = String(e);
  }
}

async function loadVaultStatus() {
  try {
    hasElevenLabsKey.value = await invoke<boolean>("elevenlabs_has_api_key");
  } catch {
    hasElevenLabsKey.value = false;
  }
}

async function deleteElevenLabsKey() {
  try {
    await invoke("elevenlabs_delete_api_key");
    hasElevenLabsKey.value = false;
    statusMsg.value = t("elKeyRemoved");
  } catch (e) {
    error.value = String(e);
  }
}

async function checkUpdates() {
  checkingUpdates.value = true;
  updateMsg.value = "";
  try {
    const res = await invoke<UpdateCheckResult>("check_for_updates");
    updateMsg.value = res.message;
  } catch (e) {
    updateMsg.value = String(e);
  } finally {
    checkingUpdates.value = false;
  }
}

async function exportTheme() {
  const path = await saveDialog({
    defaultPath: `eve-theme-${draft.theme.preset}.json`,
    filters: [{ name: "EVE Theme JSON", extensions: ["json"] }],
  });
  if (!path) return;
  try {
    const blob = new Blob([exportThemeJson(draft.theme)], { type: "application/json" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `eve-theme-${draft.theme.preset}.json`;
    a.click();
    URL.revokeObjectURL(a.href);
  } catch (e) {
    themeMsg.value = String(e);
  }
}

async function importTheme() {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = ".json,application/json";
  input.onchange = async () => {
    const file = input.files?.[0];
    if (!file) return;
    const raw = await file.text();
    const parsed = parseThemeJson(raw);
    if (!parsed) {
      themeMsg.value = t("stThemeInvalid");
      return;
    }
    Object.assign(draft.theme, parsed);
    themeMsg.value = t("stThemeImported");
  };
  input.click();
}

function conflictListFor(id: ActionId): string[] {
  const combo = resolvedShortcuts.value[id].toLowerCase();
  const group = shortcutConflicts.value[combo];
  if (!group) return [];
  return group.filter((other) => other !== id).map((other) => t(ACTION_LABELS[other]));
}

function onShortcutKeydown(event: KeyboardEvent) {
  if (!capturingAction.value) return;
  event.preventDefault();
  event.stopPropagation();
  if (event.key === "Escape") {
    capturingAction.value = null;
    return;
  }
  const combo = eventToCombo(event);
  if (!combo) return;
  draft.shortcuts[capturingAction.value] = combo;
  capturingAction.value = null;
}

function exportShortcutsProfile() {
  const blob = new Blob([JSON.stringify(draft.shortcuts, null, 2)], { type: "application/json" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = "eve-shortcuts.json";
  a.click();
  URL.revokeObjectURL(a.href);
}

function importShortcutsProfile() {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = ".json,application/json";
  input.onchange = async () => {
    const file = input.files?.[0];
    if (!file) return;
    try {
      const parsed = JSON.parse(await file.text()) as Record<string, unknown>;
      const next: Record<string, string> = {};
      for (const id of Object.keys(SHORTCUTS) as ActionId[]) {
        if (typeof parsed[id] === "string" && (parsed[id] as string).trim()) {
          next[id] = (parsed[id] as string).trim();
        }
      }
      draft.shortcuts = next;
    } catch {
      error.value = "Invalid shortcut profile JSON.";
    }
  };
  input.click();
}

function detectGpuRenderer() {
  try {
    const canvas = document.createElement("canvas");
    const gl = canvas.getContext("webgl") || canvas.getContext("experimental-webgl");
    if (!gl) return;
    const ext = (gl as WebGLRenderingContext).getExtension("WEBGL_debug_renderer_info");
    if (ext) {
      gpuRenderer.value = String((gl as WebGLRenderingContext).getParameter(ext.UNMASKED_RENDERER_WEBGL));
    }
  } catch {
    gpuRenderer.value = "—";
  }
}

function startResize(event: PointerEvent) {
  const el = (event.currentTarget as HTMLElement).closest(".settings-shell") as HTMLElement | null;
  if (!el) return;
  const rect = el.getBoundingClientRect();
  resizeState = { startX: event.clientX, startY: event.clientY, startW: rect.width, startH: rect.height };
  window.addEventListener("pointermove", onResizeMove);
  window.addEventListener("pointerup", onResizeEnd);
}

function onResizeMove(event: PointerEvent) {
  if (!resizeState) return;
  const rtl = document.documentElement.dir === "rtl";
  const dx = rtl ? resizeState.startX - event.clientX : event.clientX - resizeState.startX;
  dialogSize.w = Math.max(740, Math.min(window.innerWidth - 24, resizeState.startW + dx));
  dialogSize.h = Math.max(500, Math.min(window.innerHeight - 24, resizeState.startH + (event.clientY - resizeState.startY)));
}

function onResizeEnd() {
  resizeState = null;
  window.removeEventListener("pointermove", onResizeMove);
  window.removeEventListener("pointerup", onResizeEnd);
}

function engineBadgeLabel(status: VoiceEngineStatus["status"]): string {
  const map: Record<VoiceEngineStatus["status"], MessageKey> = {
    ready: "stEngineReady",
    missing_dependency: "stEngineMissing",
    not_configured: "stEngineNotConfigured",
    disabled: "stEngineDisabled",
    unavailable: "stEngineUnavailable",
  };
  return t(map[status]);
}

function cancelAndClose() {
  applySettings(originalSnapshot);
  emit("close");
}

async function save() {
  error.value = "";
  try {
    const latest = cloneSettings(settings);
    const merged = {
      ...latest,
      language: draft.language,
      general: cloneSettings(draft).general,
      theme: cloneSettings(draft).theme,
      workspace: {
        ...latest.workspace,
        trackPanel: draft.workspace.trackPanel,
        pianoRoll: draft.workspace.pianoRoll,
        terminal: draft.workspace.terminal,
        uiScale: draft.workspace.uiScale,
        defaultSnap: draft.workspace.defaultSnap,
        snapDivision: draft.workspace.snapDivision,
        zoomWheelStep: draft.workspace.zoomWheelStep,
        noteColorMode: draft.workspace.noteColorMode,
        rememberLayout: draft.workspace.rememberLayout,
      },
      audio: cloneSettings(draft).audio,
      performance: cloneSettings(draft).performance,
      files: cloneSettings(draft).files,
      privacy: cloneSettings(draft).privacy,
      shortcuts: cloneSettings(draft).shortcuts,
    };
    await persistSettings(merged);
    setShortcutOverrides(merged.shortcuts);
    savedSuccessfully = true;
    emit("saved");
  } catch (e) {
    error.value = t("saveFailed", String(e));
  }
}

onMounted(async () => {
  detectGpuRenderer();
  window.addEventListener("keydown", onShortcutKeydown, true);
  void loadAudioEnv();
  void loadOnnxProviders();
  void loadStorage();
  void loadVaultStatus();
  void invoke<{ version: string }>("get_app_info")
    .then((info) => { if (info?.version) appVersion.value = info.version; })
    .catch(() => {});
});

onUnmounted(() => {
  window.removeEventListener("keydown", onShortcutKeydown, true);
  onResizeEnd();
  if (!savedSuccessfully) {
    applySettings(originalSnapshot);
  }
});
</script>

<template>
  <div class="overlay" @pointerdown.self="cancelAndClose" @keydown.stop>
    <div
      class="settings-shell"
      role="dialog"
      aria-modal="true"
      :aria-label="t('settingsTitle')"
      :style="dialogStyle"
    >
      <!-- Top Header -->
      <header class="shell-header">
        <div class="header-title">
          <span class="gear-badge"><M3Icon name="settings" :size="18" /></span>
          <div>
            <h2>{{ t("stTitle") }}</h2>
          </div>
        </div>

        <label class="search-box">
          <M3Icon name="search" :size="14" class="search-icon" />
          <input
            v-model="searchQuery"
            type="search"
            :placeholder="t('stSearchPlaceholder')"
            :aria-label="t('stSearchPlaceholder')"
          />
        </label>

        <div class="header-right">
          <span class="brand-tag">{{ t("stSubtitle") }}</span>
          <button class="icon-close m3e-btn" :title="t('close')" :aria-label="t('close')" @click="cancelAndClose">
            <M3Icon name="close" :size="15" />
          </button>
        </div>
      </header>

      <!-- Main Body: Left Navigation Rail + Right Content -->
      <div class="shell-body">
        <nav class="nav-rail" :aria-label="t('settingsTitle')">
          <button
            v-for="cat in filteredCategories"
            :key="cat.id"
            class="nav-item"
            :class="{ active: activeCategory === cat.id }"
            :aria-current="activeCategory === cat.id ? 'page' : undefined"
            @click="switchCategory(cat.id)"
          >
            <M3Icon :name="cat.icon" :size="16" class="nav-icon" />
            <span>{{ t(cat.label) }}</span>
          </button>
          <p v-if="!filteredCategories.length" class="nav-empty">{{ t("stNoSearchResults") }}</p>
        </nav>

        <main ref="contentRef" class="content-pane">
          <div class="content-head">
            <h3>{{ t(CATEGORIES.find((c) => c.id === activeCategory)?.label ?? "stCatGeneral") }}</h3>
            <button
              v-if="['general','appearance','editor','audio','performance','shortcuts','files','privacy'].includes(activeCategory)"
              class="pill-btn ghost sm"
              @click="resetCategory"
            >
              <M3Icon name="reset" :size="13" />
              <span>{{ t("stResetCategory") }}</span>
            </button>
          </div>

          <Transition name="st-fade" mode="out-in">
            <div :key="activeCategory" class="section-stack">
              <!-- 1. GENERAL -->
              <template v-if="activeCategory === 'general'">
                <div class="st-group">
                  <div class="group-label">{{ t("language") }}</div>
                  <div class="m3e-group wrap-group">
                    <button
                      v-for="locale in LOCALES"
                      :key="locale.code"
                      class="seg-btn"
                      :aria-pressed="draft.language === locale.code"
                      :class="{ active: draft.language === locale.code }"
                      @click="draft.language = locale.code"
                    >{{ locale.label }}</button>
                  </div>
                </div>

                <div class="st-group">
                  <div class="group-label">{{ t("stStartupBehavior") }}</div>
                  <div class="m3e-group">
                    <button
                      class="seg-btn"
                      :class="{ active: draft.general.startupBehavior === 'empty' }"
                      @click="draft.general.startupBehavior = 'empty'"
                    >{{ t("stStartupEmpty") }}</button>
                    <button
                      class="seg-btn"
                      :class="{ active: draft.general.startupBehavior === 'restoreLast' }"
                      @click="draft.general.startupBehavior = 'restoreLast'"
                    >{{ t("stStartupRestore") }}</button>
                  </div>
                </div>

                <label class="toggle-row">
                  <span>{{ t("stRestoreAutosave") }}</span>
                  <input type="checkbox" v-model="draft.general.restoreAutosave" />
                </label>

                <div class="st-card">
                  <div class="card-row">
                    <div>
                      <strong>{{ t("stUpdates") }}</strong>
                      <p class="hint" v-if="!draft.privacy.allowUpdateChecks">{{ t("stUpdateDisabledHint") }}</p>
                      <p class="hint" v-else-if="updateMsg">{{ updateMsg }}</p>
                    </div>
                    <button class="pill-btn sm" :disabled="checkingUpdates || !draft.privacy.allowUpdateChecks" @click="checkUpdates">
                      {{ t("stCheckUpdatesBtn") }}
                    </button>
                  </div>
                </div>
              </template>

              <!-- 2. APPEARANCE -->
              <template v-else-if="activeCategory === 'appearance'">
                <div class="st-group">
                  <div class="group-label">{{ t("stAppTheme") }}</div>
                  <div class="theme-grid">
                    <button
                      v-for="preset in THUMB_PRESETS"
                      :key="preset"
                      class="theme-card"
                      :class="{ active: draft.theme.preset === preset }"
                      @click="applyPreset(preset)"
                    >
                      <div class="mini-daw" :style="{ background: PRESETS[preset].colors.background }">
                        <div class="mini-top" :style="{ background: PRESETS[preset].colors.bar }">
                          <span class="mini-pill" :style="{ background: PRESETS[preset].colors.accent }"></span>
                        </div>
                        <div class="mini-body">
                          <div class="mini-side" :style="{ background: PRESETS[preset].colors.panel }"></div>
                          <div class="mini-main">
                            <div class="mini-lane" :style="{ background: PRESETS[preset].colors.panel }"></div>
                            <div class="mini-roll" :style="{ background: PRESETS[preset].colors.panel }">
                              <span :style="{ background: PRESETS[preset].colors.accent }"></span>
                              <span :style="{ background: PRESETS[preset].colors.accent }"></span>
                              <span :style="{ background: PRESETS[preset].colors.accent }"></span>
                            </div>
                          </div>
                        </div>
                      </div>
                      <div class="theme-card-foot">
                        <span>{{ t(PRESET_LABELS[preset]) }}</span>
                        <M3Icon v-if="draft.theme.preset === preset" name="checkCircle" :size="15" class="accent-check" />
                      </div>
                    </button>
                  </div>
                </div>

                <div class="st-group">
                  <div class="group-label">{{ t("stAccentColor") }}</div>
                  <div class="swatch-row">
                    <button
                      v-for="hex in ACCENT_SWATCHES"
                      :key="hex"
                      class="swatch-circle"
                      :class="{ active: draft.theme.colors.accent.toUpperCase() === hex }"
                      :style="{ background: hex }"
                      :aria-label="hex"
                      @click="setColor('accent', hex)"
                    >
                      <M3Icon v-if="draft.theme.colors.accent.toUpperCase() === hex" name="check" :size="14" />
                    </button>
                  </div>
                </div>

                <div class="st-group">
                  <div class="group-label">{{ t("stVisualEffects") }}</div>
                  <label class="toggle-row">
                    <span>{{ t("stFrostedGlass") }}</span>
                    <input type="checkbox" v-model="draft.theme.frostedGlass" />
                  </label>
                  <label class="toggle-row">
                    <span>{{ t("stAnimations") }}</span>
                    <input type="checkbox" v-model="draft.theme.animations" />
                  </label>
                  <label class="toggle-row">
                    <div class="row-copy">
                      <span>{{ t("stCursorSpotlight") }}</span>
                      <small>{{ t("stCursorSpotlightHint") }}</small>
                    </div>
                    <input type="checkbox" v-model="draft.theme.cursorSpotlight" />
                  </label>
                  <label class="toggle-row">
                    <span>{{ t("stCompactMode") }}</span>
                    <input type="checkbox" v-model="draft.theme.compactMode" />
                  </label>

                  <label class="slider-row">
                    <div class="slider-top">
                      <span>{{ t("stPanelOpacity") }}</span>
                      <span class="mono">{{ draft.theme.panelOpacity }}%</span>
                    </div>
                    <input v-model.number="draft.theme.panelOpacity" type="range" min="45" max="100" step="1" :disabled="!draft.theme.frostedGlass" />
                  </label>

                  <label class="slider-row">
                    <div class="slider-top">
                      <span>{{ t("stBlurIntensity") }}</span>
                      <span class="mono">{{ draft.theme.blurIntensity }} px</span>
                    </div>
                    <input v-model.number="draft.theme.blurIntensity" type="range" min="0" max="40" step="1" :disabled="!draft.theme.frostedGlass" />
                  </label>
                </div>

                <div class="st-group">
                  <div class="group-label">{{ t("uiScale") }}</div>
                  <div class="m3e-group">
                    <button
                      v-for="scale in UI_SCALES"
                      :key="scale"
                      class="seg-btn"
                      :class="{ active: Math.abs((draft.workspace.uiScale ?? 1) - scale) < 0.01 }"
                      @click="draft.workspace.uiScale = scale"
                    >{{ Math.round(scale * 100) }}%</button>
                  </div>
                </div>

                <div class="st-group">
                  <div class="group-label">{{ t("stFontSize") }}</div>
                  <div class="m3e-group">
                    <button
                      v-for="sz in FONT_SIZES"
                      :key="sz"
                      class="seg-btn"
                      :class="{ active: draft.theme.fontSize === sz }"
                      @click="draft.theme.fontSize = sz"
                    >{{ sz }}px</button>
                  </div>
                </div>

                <details class="st-details">
                  <summary>{{ t("manualColors") }}</summary>
                  <div class="color-grid">
                    <label v-for="key in COLOR_KEYS" :key="key" class="color-item">
                      <input type="color" :value="draft.theme.colors[key]" @input="setColor(key, ($event.target as HTMLInputElement).value)" />
                      <span>{{ t(COLOR_LABELS[key]) }}</span>
                      <code>{{ draft.theme.colors[key] }}</code>
                    </label>
                  </div>
                  <div class="inline-actions">
                    <button class="pill-btn sm" @click="importTheme">{{ t("stImportTheme") }}</button>
                    <button class="pill-btn sm" @click="exportTheme">{{ t("stExportTheme") }}</button>
                    <span v-if="themeMsg" class="hint">{{ themeMsg }}</span>
                  </div>
                </details>
              </template>

              <!-- 3. EDITOR -->
              <template v-else-if="activeCategory === 'editor'">
                <div class="st-group">
                  <div class="group-label">{{ t("panels") }}</div>
                  <label class="toggle-row">
                    <span>{{ t("showTrackPanel") }}</span>
                    <input type="checkbox" v-model="draft.workspace.trackPanel" />
                  </label>
                  <label class="toggle-row">
                    <span>{{ t("showPianoRoll") }}</span>
                    <input type="checkbox" v-model="draft.workspace.pianoRoll" />
                  </label>
                  <label class="toggle-row">
                    <span>{{ t("showTerminal") }}</span>
                    <input type="checkbox" v-model="draft.workspace.terminal" />
                  </label>
                  <label class="toggle-row">
                    <span>{{ t("stRememberLayout") }}</span>
                    <input type="checkbox" v-model="draft.workspace.rememberLayout" />
                  </label>
                </div>

                <div class="st-group">
                  <label class="toggle-row">
                    <span>{{ t("stDefaultSnap") }}</span>
                    <input type="checkbox" v-model="draft.workspace.defaultSnap" />
                  </label>
                  <div class="field-row">
                    <span>{{ t("stDefaultGrid") }}</span>
                    <div class="m3e-group">
                      <button
                        v-for="d in GRID_DIVS"
                        :key="d"
                        class="seg-btn"
                        :class="{ active: draft.workspace.snapDivision === d }"
                        @click="draft.workspace.snapDivision = d"
                      >1/{{ d }}</button>
                    </div>
                  </div>
                  <div class="field-row">
                    <span>{{ t("stZoomWheelStep") }}</span>
                    <div class="m3e-group">
                      <button
                        v-for="step in [1.15, 1.25, 1.4]"
                        :key="step"
                        class="seg-btn"
                        :class="{ active: Math.abs(draft.workspace.zoomWheelStep - step) < 0.02 }"
                        @click="draft.workspace.zoomWheelStep = step"
                      >{{ step }}×</button>
                    </div>
                  </div>
                  <div class="field-row">
                    <span>{{ t("stNoteColors") }}</span>
                    <div class="m3e-group">
                      <button
                        class="seg-btn"
                        :class="{ active: draft.workspace.noteColorMode === 'track' }"
                        @click="draft.workspace.noteColorMode = 'track'"
                      >{{ t("stNoteColorTrack") }}</button>
                      <button
                        class="seg-btn"
                        :class="{ active: draft.workspace.noteColorMode === 'accent' }"
                        @click="draft.workspace.noteColorMode = 'accent'"
                      >{{ t("stNoteColorAccent") }}</button>
                    </div>
                  </div>
                </div>

                <div class="inline-actions">
                  <button class="pill-btn sm" @click="emit('resetWorkspace')">{{ t("stResetLayout") }}</button>
                </div>
              </template>

              <!-- 4. AUDIO & MIDI -->
              <template v-else-if="activeCategory === 'audio'">
                <div class="st-card">
                  <div class="card-row">
                    <span>{{ t("stAudioBackend") }}</span>
                    <span class="badge ok">{{ audioEnv.backend }}</span>
                  </div>
                  <div class="card-row">
                    <span>{{ t("stBufferLatency") }}</span>
                    <span class="mono accent">{{ latencyMs }} ms</span>
                  </div>
                </div>

                <div class="form-grid">
                  <label class="field">
                    <span>{{ t("outputDevice") }}</span>
                    <select v-model="draft.audio.outputDevice" class="select-input">
                      <option :value="null">{{ t("systemDefault") }}</option>
                      <option v-for="dev in audioEnv.outputDevices" :key="dev.name" :value="dev.name">
                        {{ dev.name }}{{ dev.isDefault ? " ★" : "" }}
                      </option>
                    </select>
                  </label>

                  <label class="field">
                    <span>{{ t("stInputDevice") }}</span>
                    <select v-model="draft.audio.inputDevice" class="select-input">
                      <option :value="null">{{ t("systemDefault") }}</option>
                      <option v-for="dev in audioEnv.inputDevices" :key="dev.name" :value="dev.name">
                        {{ dev.name }}{{ dev.isDefault ? " ★" : "" }}
                      </option>
                    </select>
                  </label>

                  <label class="field">
                    <span>{{ t("sampleRate") }}</span>
                    <select v-model.number="draft.audio.sampleRate" class="select-input">
                      <option v-for="sr in SAMPLE_RATES" :key="sr" :value="sr">{{ sr }} Hz</option>
                    </select>
                  </label>

                  <label class="field">
                    <span>{{ t("bufferSize") }}</span>
                    <select v-model.number="draft.audio.bufferSize" class="select-input">
                      <option v-for="sz in BUFFER_SIZES" :key="sz" :value="sz">{{ sz }}</option>
                    </select>
                  </label>
                </div>

                <div class="inline-actions">
                  <button class="pill-btn primary sm" @click="applyAudioOnly">{{ t("stApplyAudio") }}</button>
                  <button class="pill-btn sm" :disabled="testingAudio" @click="testAudioOutput">{{ t("stTestOutput") }}</button>
                  <button class="pill-btn ghost sm" @click="emit('openDiagnostics')">{{ t("stOpenDiagnostics") }}</button>
                </div>
                <p v-if="audioMsg" class="hint ok">{{ audioMsg }}</p>
                <p v-if="audioError" class="hint err">{{ audioError }}</p>

                <div class="st-group">
                  <div class="card-row">
                    <span class="group-label">{{ t("stMidiDevices") }}</span>
                    <button class="pill-btn ghost sm" @click="scanMidi">{{ t("stMidiScan") }}</button>
                  </div>
                  <p v-if="midiUnsupported" class="hint">{{ t("stMidiUnsupported") }}</p>
                  <p v-else-if="!midiDevices.length" class="hint">{{ t("stMidiNone") }}</p>
                  <div v-else class="list-stack">
                    <div v-for="(dev, idx) in midiDevices" :key="idx" class="st-card compact">
                      <strong>{{ dev.name }}</strong>
                      <span class="badge">{{ dev.type }} · {{ dev.state }}</span>
                    </div>
                  </div>
                </div>
              </template>

              <!-- 5. VOICE ENGINES -->
              <template v-else-if="activeCategory === 'engines'">
                <div class="card-row">
                  <p class="hint" style="margin: 0;">{{ t("stEnginesHint") }}</p>
                  <button class="pill-btn ghost sm" @click="loadEngines">{{ t("stRefreshEngines") }}</button>
                </div>

                <div class="list-stack">
                  <article v-for="eng in engines" :key="eng.id" class="st-card engine-row">
                    <div class="engine-info">
                      <div class="engine-head">
                        <strong>{{ eng.name }}</strong>
                        <span class="badge">{{ eng.kind === "cloud" ? "Cloud" : "Local" }}</span>
                        <span
                          class="badge"
                          :class="{
                            ok: eng.status === 'ready',
                            warn: eng.status === 'missing_dependency',
                            muted: eng.status === 'not_configured' || eng.status === 'disabled',
                          }"
                        >{{ engineBadgeLabel(eng.status) }}</span>
                      </div>
                      <p class="hint">{{ eng.detail }}</p>
                      <code v-if="eng.path" class="path-line">{{ eng.path }}</code>
                    </div>
                    <div class="engine-actions">
                      <button v-if="eng.id === 'diffsinger'" class="pill-btn sm" @click="emit('openSinging')">{{ t("stOpenStudio") }}</button>
                      <button v-else-if="eng.id === 'elevenlabs'" class="pill-btn sm" @click="emit('openElevenlabs')">{{ t("providersConfigure") }}</button>
                      <button v-else-if="eng.id === 'piper'" class="pill-btn sm" @click="emit('openCatalog')">{{ t("vcTitle") }}</button>
                      <button v-else-if="eng.id === 'evbank'" class="pill-btn sm" @click="emit('openVoicebanks')">{{ t("stOpenManager") }}</button>
                    </div>
                  </article>
                </div>
              </template>

              <!-- 6. PERFORMANCE -->
              <template v-else-if="activeCategory === 'performance'">
                <div class="stats-grid">
                  <div class="st-card compact">
                    <span>{{ t("stCpuCores") }}</span>
                    <strong class="mono">{{ storage?.cpuCores ?? "—" }}</strong>
                  </div>
                  <div class="st-card compact">
                    <span>{{ t("stMemoryUsage") }}</span>
                    <strong class="mono">{{ storage?.memoryRssMb ? `${storage.memoryRssMb.toFixed(1)} MB` : "—" }}</strong>
                  </div>
                </div>
                <div class="st-card compact">
                  <span>{{ t("stGpuRenderer") }}</span>
                  <small class="mono">{{ gpuRenderer }}</small>
                </div>

                <label class="slider-row">
                  <div class="slider-top">
                    <span>{{ t("stOnnxThreads") }}</span>
                    <span class="mono">{{ draft.performance.onnxThreads }}</span>
                  </div>
                  <input v-model.number="draft.performance.onnxThreads" type="range" min="1" :max="Math.max(4, Math.min(16, storage?.cpuCores ?? 8))" step="1" />
                </label>

                <label class="field">
                  <span>{{ t("stOnnxProvider") }}</span>
                  <select v-model="draft.performance.onnxProvider" class="select-input">
                    <option value="cpu">CPU (CPUExecutionProvider)</option>
                    <option v-if="onnxProviders.includes('DmlExecutionProvider')" value="dml">DirectML GPU (DmlExecutionProvider)</option>
                  </select>
                </label>

                <label class="slider-row">
                  <div class="slider-top">
                    <span>{{ t("stWaveformCache") }}</span>
                    <span class="mono">{{ draft.performance.waveformCacheLimit }}</span>
                  </div>
                  <input v-model.number="draft.performance.waveformCacheLimit" type="range" min="64" max="1024" step="64" />
                </label>

                <label class="toggle-row">
                  <span>{{ t("stSingingCache") }}</span>
                  <input type="checkbox" v-model="draft.performance.singingCacheEnabled" />
                </label>

                <label class="toggle-row">
                  <div class="row-copy">
                    <span>{{ t("stLowPower") }}</span>
                    <small>{{ t("stLowPowerHint") }}</small>
                  </div>
                  <input type="checkbox" v-model="draft.performance.lowPowerMode" />
                </label>
              </template>

              <!-- 7. PLUGINS -->
              <template v-else-if="activeCategory === 'plugins'">
                <div class="inline-actions">
                  <button class="pill-btn primary sm" @click="installPlugin">{{ t("stPluginInstallBtn") }}</button>
                  <button class="pill-btn sm" @click="emit('openExtensions')">{{ t("stOpenExtensions") }}</button>
                </div>

                <p v-if="!plugins.length" class="hint">{{ t("pluginEmpty") }}</p>
                <div v-else class="list-stack">
                  <article v-for="p in plugins" :key="p.id" class="st-card engine-row">
                    <div class="engine-info">
                      <div class="engine-head">
                        <strong>{{ p.name }}</strong>
                        <span class="badge">v{{ p.version }}</span>
                      </div>
                      <p class="hint">{{ p.description }}</p>
                      <div v-if="p.permissions.length" class="badge-row">
                        <span v-for="perm in p.permissions" :key="perm" class="badge muted">{{ perm }}</span>
                      </div>
                      <p v-if="pluginDepsMsg[p.id]" class="hint mono">{{ pluginDepsMsg[p.id] }}</p>
                    </div>
                    <div class="engine-actions">
                      <input type="checkbox" :checked="p.enabled" :aria-label="p.name" @change="togglePlugin(p)" />
                      <button class="pill-btn sm" @click="checkPluginDeps(p.id)">{{ t("stPluginDepsBtn") }}</button>
                      <button class="pill-btn danger sm" @click="removePlugin(p.id)">{{ t("pluginRemove") }}</button>
                    </div>
                  </article>
                </div>
              </template>

              <!-- 8. KEYBOARD SHORTCUTS -->
              <template v-else-if="activeCategory === 'shortcuts'">
                <div class="inline-actions spread">
                  <input v-model="shortcutSearch" type="search" class="text-input" :placeholder="t('stShortcutSearch')" />
                  <div class="m3e-group">
                    <button class="seg-btn" @click="importShortcutsProfile">{{ t("stShortcutImport") }}</button>
                    <button class="seg-btn" @click="exportShortcutsProfile">{{ t("stShortcutExport") }}</button>
                    <button class="seg-btn" @click="draft.shortcuts = {}">{{ t("stShortcutResetAll") }}</button>
                  </div>
                </div>

                <div class="list-stack">
                  <div v-for="id in filteredActions" :key="id" class="st-card compact shortcut-row">
                    <div>
                      <strong>{{ t(ACTION_LABELS[id]) }}</strong>
                      <small v-if="conflictListFor(id).length" class="err-inline">
                        {{ t("stShortcutConflict", conflictListFor(id).join(", ")) }}
                      </small>
                    </div>
                    <div class="inline-actions">
                      <button
                        class="keycap-btn"
                        :class="{ capturing: capturingAction === id, conflict: conflictListFor(id).length > 0 }"
                        @click="capturingAction = capturingAction === id ? null : id"
                      >
                        {{ capturingAction === id ? t("stShortcutPressKey") : resolvedShortcuts[id] }}
                      </button>
                      <button v-if="draft.shortcuts[id]" class="pill-btn ghost sm" @click="delete draft.shortcuts[id]">
                        {{ t("stShortcutResetOne") }}
                      </button>
                    </div>
                  </div>
                </div>
              </template>

              <!-- 9. FILES & PROJECTS -->
              <template v-else-if="activeCategory === 'files'">
                <div class="st-group">
                  <label class="field">
                    <span>{{ t("stProjectsDir") }}</span>
                    <div class="path-picker">
                      <input v-model="draft.files.projectsDir" type="text" class="text-input" :placeholder="t('systemDefault')" />
                      <button class="pill-btn sm" @click="pickFolder('projectsDir')">{{ t("browse") }}</button>
                    </div>
                  </label>
                  <label class="field">
                    <span>{{ t("stExportsDir") }}</span>
                    <div class="path-picker">
                      <input v-model="draft.files.exportsDir" type="text" class="text-input" :placeholder="t('systemDefault')" />
                      <button class="pill-btn sm" @click="pickFolder('exportsDir')">{{ t("browse") }}</button>
                    </div>
                  </label>
                </div>

                <div class="form-grid">
                  <div class="field">
                    <span>{{ t("stAutosaveInterval") }}</span>
                    <div class="m3e-group wrap-group">
                      <button
                        v-for="sec in AUTOSAVE_OPTIONS"
                        :key="sec"
                        class="seg-btn"
                        :class="{ active: draft.files.autosaveIntervalSec === sec }"
                        @click="draft.files.autosaveIntervalSec = sec"
                      >{{ autosaveLabel(sec) }}</button>
                    </div>
                  </div>
                  <label class="slider-row">
                    <div class="slider-top">
                      <span>{{ t("stMaxBackups") }}</span>
                      <span class="mono">{{ draft.files.maxBackups }}</span>
                    </div>
                    <input v-model.number="draft.files.maxBackups" type="range" min="0" max="20" step="1" />
                  </label>
                </div>

                <div v-if="storage" class="st-card">
                  <div class="card-row">
                    <strong>{{ t("stStorageCache") }} · {{ formatBytes(storage.totalCacheBytes) }}</strong>
                    <button class="pill-btn sm" @click="clearCaches">{{ t("stClearCaches") }}</button>
                  </div>
                  <div class="stats-grid">
                    <div class="mini-stat"><span>{{ t("stCacheRenders") }}</span><strong class="mono">{{ formatBytes(storage.rendersCacheBytes) }}</strong></div>
                    <div class="mini-stat"><span>{{ t("stCacheSinging") }}</span><strong class="mono">{{ formatBytes(storage.singingCacheBytes) }}</strong></div>
                    <div class="mini-stat"><span>{{ t("stCacheSpeech") }}</span><strong class="mono">{{ formatBytes(storage.speechGeneratedBytes) }}</strong></div>
                    <div class="mini-stat"><span>{{ t("stCacheEleven") }}</span><strong class="mono">{{ formatBytes(storage.elevenlabsCacheBytes) }}</strong></div>
                  </div>
                  <div class="inline-actions">
                    <button class="pill-btn ghost sm" @click="openFolderPath(storage.dataDir)">{{ t("stOpenFolder") }} Data</button>
                    <button class="pill-btn ghost sm" @click="openFolderPath(storage.configDir)">{{ t("stOpenFolder") }} Config</button>
                  </div>
                </div>
              </template>

              <!-- 10. PRIVACY -->
              <template v-else-if="activeCategory === 'privacy'">
                <label class="toggle-row">
                  <span>{{ t("stAllowCloud") }}</span>
                  <input type="checkbox" v-model="draft.privacy.allowCloudProviders" />
                </label>
                <label class="toggle-row">
                  <span>{{ t("stAllowUpdates") }}</span>
                  <input type="checkbox" v-model="draft.privacy.allowUpdateChecks" />
                </label>
                <label class="toggle-row">
                  <span>{{ t("stVerboseLogs") }}</span>
                  <input type="checkbox" v-model="draft.privacy.verboseDiagnosticsLog" />
                </label>

                <div class="st-card">
                  <strong>{{ t("stNetworkInfo") }}</strong>
                  <p class="hint">{{ t("stNetworkNone") }}</p>
                  <p class="hint">{{ t("stNetworkHosts") }}</p>
                </div>

                <div class="st-card">
                  <div class="card-row">
                    <div>
                      <strong>{{ t("stVaultTitle") }}</strong>
                      <p class="hint">{{ hasElevenLabsKey ? t("stVaultPresent") : t("stVaultMissing") }}</p>
                    </div>
                    <div class="inline-actions">
                      <button class="pill-btn sm" @click="emit('openElevenlabs')">{{ t("providersConfigure") }}</button>
                      <button v-if="hasElevenLabsKey" class="pill-btn danger sm" @click="deleteElevenLabsKey">{{ t("stDeleteKey") }}</button>
                    </div>
                  </div>
                </div>
              </template>

              <!-- 11. ABOUT -->
              <template v-else-if="activeCategory === 'about'">
                <div class="about-hero">
                  <img src="/energy.png" alt="Energy Voice Editor" width="56" height="56" class="about-logo" />
                  <div>
                    <h3>Energy Voice Editor</h3>
                    <p class="hint">{{ t("aboutVersion", appVersion) }} · {{ t("stAboutBrand") }}</p>
                  </div>
                </div>

                <div class="st-card">
                  <div class="group-label">{{ t("stAboutTech") }}</div>
                  <div class="badge-row">
                    <span class="badge">Tauri 2</span>
                    <span class="badge">Rust</span>
                    <span class="badge">Vue 3</span>
                    <span class="badge">TypeScript</span>
                    <span class="badge">cpal</span>
                    <span class="badge">ONNX Runtime</span>
                    <span class="badge">Python 3.12</span>
                  </div>
                </div>

                <details class="st-details">
                  <summary>{{ t("stAboutLicenses") }}</summary>
                  <p class="hint">Energy Voice Editor — © Suharik Studios. Optional Qixuan DiffSinger voice model and OpenVPI vocoder (CC BY-NC-SA 4.0) are downloaded and licensed separately.</p>
                </details>

                <div class="inline-actions">
                  <button class="pill-btn sm" @click="openUrl('https://github.com/olebobus512/EnergyVoiceEditor')">{{ t("stAboutRepo") }}</button>
                  <button class="pill-btn primary sm" :disabled="checkingUpdates || !draft.privacy.allowUpdateChecks" @click="checkUpdates">
                    {{ t("stCheckUpdatesBtn") }}
                  </button>
                </div>
                <p v-if="updateMsg" class="hint">{{ updateMsg }}</p>
              </template>
            </div>
          </Transition>

          <p v-if="statusMsg" class="hint ok">{{ statusMsg }}</p>
          <p v-if="error" class="hint err">{{ error }}</p>
        </main>
      </div>

      <!-- Footer -->
      <footer class="shell-footer">
        <span class="footer-note">
          {{ isDirty ? t("stUnsaved") : t("stTitle") }}
        </span>
        <div class="footer-actions">
          <button class="pill-btn" @click="cancelAndClose">{{ t("cancel") }}</button>
          <button class="pill-btn primary" @click="save">{{ t("save") }}</button>
        </div>
      </footer>

      <div class="resize-handle" aria-hidden="true" @pointerdown.prevent="startResize"></div>
    </div>
  </div>
</template>

<style scoped>
.overlay {
  position: fixed;
  inset: 0;
  z-index: 900;
  display: grid;
  place-items: center;
  background: color-mix(in srgb, var(--background) 62%, transparent);
}

.settings-shell {
  position: relative;
  width: min(1040px, 94vw);
  height: min(760px, 92vh);
  min-width: 720px;
  min-height: 480px;
  display: flex;
  flex-direction: column;
  background: var(--m3-glass-elevated);
  backdrop-filter: blur(var(--m3-blur-dialog)) saturate(135%);
  -webkit-backdrop-filter: blur(var(--m3-blur-dialog)) saturate(135%);
  color: var(--text);
  border: 1px solid var(--m3-outline);
  border-radius: var(--m3-radius-dialog);
  overflow: hidden;
  box-shadow: var(--m3-shadow-dialog);
}

.shell-header {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 14px 20px;
  border-bottom: 1px solid var(--m3-outline-variant);
  flex: none;
}

.header-title {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 190px;
}

.gear-badge {
  width: 32px;
  height: 32px;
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

.search-box {
  flex: 1;
  max-width: 360px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 12px;
  height: 32px;
  border-radius: var(--m3-radius-pill);
  background: var(--m3-surface-recessed);
  border: 1px solid var(--m3-outline-variant);
}

.search-icon {
  color: var(--m3-text-subtle);
}

.search-box input {
  flex: 1;
  border: none;
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: 12.5px;
  outline: none;
}

.header-right {
  margin-inline-start: auto;
  display: flex;
  align-items: center;
  gap: 12px;
}

.brand-tag {
  font-size: 12px;
  color: var(--m3-text-muted);
}

.icon-close {
  width: 30px;
  height: 30px;
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-control);
  color: var(--text);
  cursor: pointer;
}

.shell-body {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: 230px minmax(0, 1fr);
}

.nav-rail {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 12px;
  border-inline-end: 1px solid var(--m3-outline-variant);
  background: color-mix(in srgb, var(--background) 34%, transparent);
  overflow-y: auto;
}

.nav-item {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 9px 12px;
  border-radius: 12px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--m3-text-muted);
  font: inherit;
  font-size: 13px;
  font-weight: 500;
  text-align: start;
  cursor: pointer;
  transition: background-color 140ms ease, color 140ms ease, border-color 140ms ease;
}

.nav-item:hover {
  background: var(--m3-surface-control);
  color: var(--text);
}

.nav-item.active {
  background: color-mix(in srgb, var(--accent) 16%, var(--m3-surface-control));
  border-color: color-mix(in srgb, var(--accent) 26%, transparent);
  color: var(--m3-on-primary-container);
  font-weight: 600;
}

.nav-icon {
  opacity: 0.85;
}

.nav-empty {
  margin: 12px;
  font-size: 12px;
  color: var(--m3-text-subtle);
}

.content-pane {
  padding: 20px 26px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.content-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

h3 {
  margin: 0;
  font-size: 20px;
  font-weight: 600;
}

.section-stack {
  display: flex;
  flex-direction: column;
  gap: 18px;
}

.st-group {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.group-label {
  font-size: 11px;
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--m3-text-subtle);
}

.wrap-group {
  flex-wrap: wrap;
}

.seg-btn {
  height: 32px;
  padding: 0 13px;
  border: 1px solid transparent;
  background: var(--m3-surface-control);
  color: var(--m3-text-muted);
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
}

.seg-btn:hover {
  background: var(--m3-surface-control-hover);
  color: var(--text);
}

.seg-btn.active {
  background: var(--m3-tonal-bg);
  color: var(--m3-on-primary-container);
  border-color: color-mix(in srgb, var(--accent) 36%, transparent);
  font-weight: 600;
}

/* THEME THUMBNAILS */
.theme-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
}

.theme-card {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 8px;
  border-radius: 16px;
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-recessed);
  color: var(--text);
  font: inherit;
  cursor: pointer;
  transition: border-color 140ms ease, transform 140ms ease;
}

.theme-card:hover {
  border-color: var(--m3-outline-strong);
}

.theme-card.active {
  border-color: var(--accent);
  box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent) 45%, transparent);
}

.mini-daw {
  width: 100%;
  height: 82px;
  border-radius: 10px;
  overflow: hidden;
  padding: 6px;
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  gap: 5px;
  border: 1px solid rgba(128, 128, 128, 0.2);
}

.mini-top {
  height: 14px;
  border-radius: 5px;
  display: flex;
  align-items: center;
  justify-content: flex-end;
  padding: 0 4px;
}

.mini-pill {
  width: 24px;
  height: 7px;
  border-radius: 999px;
}

.mini-body {
  flex: 1;
  display: grid;
  grid-template-columns: 28% 1fr;
  gap: 5px;
}

.mini-side,
.mini-lane,
.mini-roll {
  border-radius: 5px;
}

.mini-main {
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.mini-lane {
  flex: 1;
}

.mini-roll {
  flex: 1;
  display: flex;
  align-items: center;
  gap: 5px;
  padding: 0 8px;
}

.mini-roll span {
  height: 5px;
  flex: 1;
  border-radius: 999px;
}

.theme-card-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 4px 2px;
  font-size: 12.5px;
  font-weight: 500;
}

.accent-check {
  color: var(--accent);
}

/* ACCENT SWATCHES */
.swatch-row {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
}

.swatch-circle {
  width: 30px;
  height: 30px;
  border-radius: 999px;
  border: 2px solid transparent;
  display: grid;
  place-items: center;
  color: #151208;
  cursor: pointer;
  transition: transform 150ms var(--m3e-spring);
}

.swatch-circle:hover {
  transform: scale(1.1);
}

.swatch-circle.active {
  border-color: #fff;
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 60%, transparent);
}

/* ROWS & CARDS */
.toggle-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  font-size: 13px;
  cursor: pointer;
}

.row-copy {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.row-copy small {
  font-size: 11.5px;
  color: var(--m3-text-subtle);
}

.field-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  font-size: 13px;
}

.slider-row {
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: 13px;
}

.slider-top {
  display: flex;
  justify-content: space-between;
}

.slider-row input[type="range"] {
  width: 100%;
}

.st-card {
  padding: 12px 14px;
  border-radius: 14px;
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-recessed);
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.st-card.compact {
  flex-direction: row;
  align-items: center;
  justify-content: space-between;
  padding: 10px 14px;
}

.card-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.engine-row {
  flex-direction: row;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
}

.engine-info {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.engine-head {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}

.engine-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: none;
}

.form-grid,
.stats-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: 12.5px;
}

.select-input,
.text-input {
  height: 34px;
  padding: 0 10px;
  border-radius: 10px;
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-control);
  color: var(--text);
  font: inherit;
  font-size: 12.5px;
  outline: none;
}

.path-picker {
  display: flex;
  gap: 8px;
}

.path-picker .text-input {
  flex: 1;
}

.list-stack {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.inline-actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}

.inline-actions.spread {
  justify-content: space-between;
}

.badge-row {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.badge {
  font-size: 10.5px;
  font-weight: 600;
  padding: 2px 8px;
  border-radius: var(--m3-radius-pill);
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-control);
  color: var(--m3-text-muted);
}

.badge.ok {
  color: #66d99a;
  border-color: color-mix(in srgb, #66d99a 35%, transparent);
  background: color-mix(in srgb, #66d99a 12%, transparent);
}

.badge.warn {
  color: #f5b5b5;
  border-color: color-mix(in srgb, #e05252 45%, transparent);
  background: color-mix(in srgb, #e05252 16%, transparent);
}

.mono {
  font-family: "JetBrains Mono", monospace;
  font-variant-numeric: tabular-nums;
}

.accent {
  color: var(--accent);
}

.hint {
  margin: 0;
  font-size: 12px;
  color: var(--m3-text-muted);
}

.hint.ok {
  color: #66d99a;
}

.hint.err,
.err-inline {
  color: #f5b5b5;
  display: block;
  font-size: 11px;
}

.path-line {
  font-size: 11px;
  color: var(--m3-text-subtle);
  word-break: break-all;
}

.mini-stat {
  display: flex;
  justify-content: space-between;
  font-size: 12px;
}

.st-details {
  border: 1px solid var(--m3-outline-variant);
  border-radius: 12px;
  padding: 10px 14px;
  background: var(--m3-surface-recessed);
}

.st-details summary {
  cursor: pointer;
  font-size: 13px;
  font-weight: 500;
}

.color-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px 16px;
  margin: 12px 0;
}

.color-item {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12.5px;
}

.color-item input[type="color"] {
  width: 34px;
  height: 24px;
  padding: 0;
  border: none;
  background: transparent;
  cursor: pointer;
}

.color-item code {
  margin-inline-start: auto;
  font-size: 11px;
  color: var(--m3-text-muted);
}

.keycap-btn {
  height: 28px;
  padding: 0 12px;
  border-radius: 8px;
  border: 1px solid var(--m3-outline);
  background: var(--m3-surface-control);
  color: var(--text);
  font-family: "JetBrains Mono", monospace;
  font-size: 11.5px;
  cursor: pointer;
}

.keycap-btn.capturing {
  border-color: var(--accent);
  color: var(--accent);
}

.keycap-btn.conflict {
  border-color: #e05252;
  color: #f5b5b5;
}

.about-hero {
  display: flex;
  align-items: center;
  gap: 16px;
}

.about-logo {
  border-radius: 14px;
}

/* FOOTER */
.shell-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px 20px;
  border-top: 1px solid var(--m3-outline-variant);
  background: color-mix(in srgb, var(--background) 32%, transparent);
  flex: none;
}

.footer-note {
  font-size: 12px;
  color: var(--m3-text-muted);
}

.footer-actions {
  display: flex;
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
}

.pill-btn:hover:not(:disabled) {
  background: var(--m3-surface-control-hover);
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

.resize-handle {
  position: absolute;
  inset-inline-end: 2px;
  bottom: 2px;
  width: 14px;
  height: 14px;
  cursor: nwse-resize;
  border-inline-end: 2px solid var(--m3-outline);
  border-bottom: 2px solid var(--m3-outline);
  border-end-end-radius: 6px;
  opacity: 0.5;
}

.st-fade-enter-active,
.st-fade-leave-active {
  transition: opacity 120ms ease, transform 120ms ease;
}

.st-fade-enter-from {
  opacity: 0;
  transform: translateY(4px);
}

.st-fade-leave-to {
  opacity: 0;
}
</style>
