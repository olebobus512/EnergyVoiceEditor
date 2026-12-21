<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { t } from "../i18n";
import M3Icon from "./M3Icon.vue";

interface VoiceProviderInfo {
  id: string;
  name: string;
  kind: "local" | "cloud";
  capabilities: ("textToSpeech" | "voiceConversion" | "singingSynthesis")[];
  available: boolean;
  requiresApiKey: boolean;
  configured: boolean;
  statusMessage: string;
}

const emit = defineEmits<{
  close: [];
  openElevenlabs: [];
  openSinging: [];
  openSpeech: [];
  openCatalog: [];
  openVoicebanks: [];
  openDiagnostics: [];
}>();

const providers = ref<VoiceProviderInfo[]>([]);
const loading = ref(false);
const error = ref("");

const singingProviders = computed(() =>
  providers.value.filter((p) => p.capabilities.includes("singingSynthesis")),
);
const ttsProviders = computed(() =>
  providers.value.filter((p) => !p.capabilities.includes("singingSynthesis")),
);

async function refresh() {
  loading.value = true;
  error.value = "";
  try {
    providers.value = await invoke<VoiceProviderInfo[]>("list_voice_providers");
  } catch (e) {
    error.value = String(e);
  } finally {
    loading.value = false;
  }
}

function badgeLabel(provider: VoiceProviderInfo): string {
  if (provider.configured && provider.available) return t("providersReady");
  if (provider.requiresApiKey && !provider.configured) return t("providersNeedsKey");
  return t("providersNeedsSetup");
}

function openProvider(provider: VoiceProviderInfo) {
  if (provider.id === "elevenlabs") emit("openElevenlabs");
  else if (provider.id === "local-singing") emit("openSinging");
  else if (provider.id === "local-speech") emit("openSpeech");
}

onMounted(() => {
  void refresh();
});
</script>

<template>
  <div class="overlay" @keydown.stop>
    <section class="dialog" role="dialog" aria-modal="true" :aria-label="t('providersTitle')">
      <header class="dialog-head">
        <div class="head-title">
          <span class="head-icon"><M3Icon name="providers" :size="18" /></span>
          <div>
            <h2>{{ t("providersTitle") }}</h2>
            <p class="subtitle">{{ t("providersSubtitle") }}</p>
          </div>
        </div>
        <div class="head-actions">
          <button class="pill-btn ghost" :disabled="loading" @click="refresh">
            <M3Icon name="refresh" :size="14" />
            <span>{{ t("providersRefresh") }}</span>
          </button>
          <button class="pill-btn" @click="emit('close')">{{ t("close") }}</button>
        </div>
      </header>

      <main class="dialog-body">
        <p v-if="error" class="error-banner" role="alert">{{ error }}</p>

        <!-- Singing Synthesis Section -->
        <section class="section">
          <div class="section-head">
            <M3Icon name="music" :size="15" class="accent-icon" />
            <h3>{{ t("providersSingingSection") }}</h3>
          </div>
          <div class="provider-list">
            <article v-for="p in singingProviders" :key="p.id" class="provider-card">
              <div class="card-icon local"><M3Icon name="cpu" :size="18" /></div>
              <div class="card-info">
                <div class="card-title-row">
                  <strong>{{ p.name }}</strong>
                  <span class="chip kind">{{ t("providersLocalBadge") }}</span>
                  <span class="chip status" :class="{ ok: p.configured && p.available }">
                    {{ badgeLabel(p) }}
                  </span>
                </div>
                <p class="card-desc">{{ p.statusMessage }}</p>
              </div>
              <div class="card-actions">
                <button class="pill-btn primary" @click="openProvider(p)">
                  {{ t("providersOpenStudio") }}
                </button>
              </div>
            </article>
            <div class="quick-links">
              <button class="pill-btn ghost sm" @click="emit('openVoicebanks')">
                <M3Icon name="folder" :size="13" />
                <span>{{ t("providersOpenVoicebanks") }}</span>
              </button>
            </div>
          </div>
        </section>

        <!-- TTS / Speech Section -->
        <section class="section">
          <div class="section-head">
            <M3Icon name="mic" :size="15" class="accent-icon" />
            <h3>{{ t("providersTtsSection") }}</h3>
          </div>
          <p class="section-note">{{ t("providersNotSingingHint") }}</p>
          <div class="provider-list">
            <article v-for="p in ttsProviders" :key="p.id" class="provider-card">
              <div class="card-icon" :class="p.kind">
                <M3Icon :name="p.kind === 'cloud' ? 'cloud' : 'cpu'" :size="18" />
              </div>
              <div class="card-info">
                <div class="card-title-row">
                  <strong>{{ p.name }}</strong>
                  <span class="chip kind" :class="p.kind">
                    {{ p.kind === "cloud" ? t("providersCloudBadge") : t("providersLocalBadge") }}
                  </span>
                  <span class="chip status" :class="{ ok: p.configured && p.available }">
                    {{ badgeLabel(p) }}
                  </span>
                </div>
                <p class="card-desc">{{ p.statusMessage }}</p>
              </div>
              <div class="card-actions">
                <button v-if="p.id === 'local-speech'" class="pill-btn ghost" @click="emit('openCatalog')">
                  {{ t("providersOpenCatalog") }}
                </button>
                <button
                  class="pill-btn"
                  :class="p.id === 'elevenlabs' ? 'primary' : ''"
                  @click="openProvider(p)"
                >
                  {{ p.id === "elevenlabs" ? t("providersConfigure") : t("providersOpenSpeech") }}
                </button>
              </div>
            </article>
          </div>
        </section>

        <footer class="dialog-foot">
          <button class="pill-btn ghost sm" @click="emit('openDiagnostics')">
            <M3Icon name="tune" :size="13" />
            <span>{{ t("diagnostics") }}</span>
          </button>
        </footer>
      </main>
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
  background: color-mix(in srgb, var(--background) 64%, transparent);
}

.dialog {
  width: min(760px, 92vw);
  max-height: 88vh;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--m3-glass-elevated);
  backdrop-filter: blur(var(--m3-blur-dialog)) saturate(140%);
  -webkit-backdrop-filter: blur(var(--m3-blur-dialog)) saturate(140%);
  color: var(--text);
  border: 1px solid var(--m3-outline);
  border-radius: var(--m3-radius-dialog);
  box-shadow: var(--m3-shadow-dialog);
}

.dialog-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 18px 22px;
  border-bottom: 1px solid var(--m3-outline-variant);
}

.head-title {
  display: flex;
  align-items: center;
  gap: 12px;
}

.head-icon {
  width: 36px;
  height: 36px;
  display: grid;
  place-items: center;
  border-radius: 12px;
  background: var(--m3-tonal-bg);
  color: var(--accent);
}

h2 {
  margin: 0;
  font-size: 18px;
  font-weight: 600;
}

.subtitle {
  margin: 2px 0 0;
  font-size: 12px;
  color: var(--m3-text-muted);
}

.head-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.dialog-body {
  padding: 18px 22px 20px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 20px;
}

.section {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.section-head {
  display: flex;
  align-items: center;
  gap: 8px;
}

.accent-icon {
  color: var(--accent);
}

h3 {
  margin: 0;
  font-size: 12.5px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.04em;
  color: var(--m3-text-muted);
}

.section-note {
  margin: -4px 0 2px;
  font-size: 11.5px;
  color: var(--m3-text-subtle);
}

.provider-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.provider-card {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 14px 16px;
  background: var(--m3-surface-recessed);
  border: 1px solid var(--m3-outline-variant);
  border-radius: 16px;
  transition: border-color 140ms ease, background-color 140ms ease;
}

.provider-card:hover {
  border-color: color-mix(in srgb, var(--accent) 32%, var(--m3-outline-variant));
}

.card-icon {
  width: 38px;
  height: 38px;
  flex: none;
  display: grid;
  place-items: center;
  border-radius: 12px;
  background: var(--m3-surface-control);
  color: var(--text);
}

.card-icon.cloud {
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  color: var(--accent);
}

.card-info {
  flex: 1;
  min-width: 0;
}

.card-title-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}

.card-title-row strong {
  font-size: 13.5px;
  font-weight: 600;
}

.card-desc {
  margin: 4px 0 0;
  font-size: 12px;
  color: var(--m3-text-muted);
}

.chip {
  font-size: 10.5px;
  font-weight: 600;
  padding: 2px 8px;
  border-radius: var(--m3-radius-pill);
  border: 1px solid var(--m3-outline-variant);
  color: var(--m3-text-muted);
  background: var(--m3-surface-control);
}

.chip.cloud {
  color: var(--m3-on-primary-container);
  background: color-mix(in srgb, var(--accent) 12%, transparent);
  border-color: color-mix(in srgb, var(--accent) 28%, transparent);
}

.chip.status.ok {
  color: #66d99a;
  background: color-mix(in srgb, #66d99a 14%, transparent);
  border-color: color-mix(in srgb, #66d99a 32%, transparent);
}

.card-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: none;
}

.quick-links {
  display: flex;
  gap: 8px;
  margin-top: 2px;
}

.pill-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  height: 32px;
  padding: 0 14px;
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  border-radius: var(--m3-radius-pill);
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-control);
  color: var(--text);
  cursor: pointer;
  white-space: nowrap;
  transition: background-color 140ms ease, border-radius 220ms var(--m3e-spring), transform 140ms var(--m3e-spring);
}

.pill-btn:hover:not(:disabled) {
  background: var(--m3-surface-control-hover);
}

.pill-btn:active:not(:disabled) {
  border-radius: 10px;
  transform: scale(0.97);
}

.pill-btn:disabled {
  opacity: 0.42;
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

.pill-btn.sm {
  height: 28px;
  padding: 0 11px;
  font-size: 11.5px;
}

.error-banner {
  margin: 0;
  padding: 10px 14px;
  border-radius: 12px;
  background: color-mix(in srgb, #e05252 16%, transparent);
  border: 1px solid color-mix(in srgb, #e05252 40%, transparent);
  color: #f5b5b5;
  font-size: 12px;
}

.dialog-foot {
  display: flex;
  justify-content: flex-end;
  border-top: 1px solid var(--m3-outline-variant);
  padding-top: 14px;
}
</style>
