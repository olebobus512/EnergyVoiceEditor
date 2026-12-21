<script setup lang="ts">
import { computed, reactive, ref, watch } from "vue";
import {
  clearSolo,
  doc,
  mutate,
  toggleTrackFlag,
  type Track,
  type TrackType,
} from "../project";
import type { EffectChain, EffectInstance } from "../effects";
import { setMasterVolume } from "../instruments";
import { t } from "../i18n";
import M3Icon from "./M3Icon.vue";

const props = defineProps<{
  activeMeter?: { output: number };
  trackMeters?: Record<string, [number, number]>;
  masterStereo?: [number, number];
  masterMono?: boolean;
}>();

const emit = defineEmits<{
  openTrackFx: [trackId: string];
  openMasterFx: [];
  toggleMono: [];
  addTrack: [type: TrackType];
  close: [];
}>();

type FilterMode = "all" | "voice" | "instrument" | "audio";
const filter = ref<FilterMode>("all");
const INSTRUMENT_OPTIONS = ["piano", "electric", "bass", "guitar", "drums", "synth", "strings", "organ", "vocal"];

const peakHolds = reactive<Record<string, [number, number]>>({});
const clipFlags = reactive<Record<string, boolean>>({});

function updateHold(id: string, pair: [number, number]) {
  const prev = peakHolds[id] ?? [0, 0];
  const nextL = pair[0] >= prev[0] ? pair[0] : Math.max(0, prev[0] - 0.025);
  const nextR = pair[1] >= prev[1] ? pair[1] : Math.max(0, prev[1] - 0.025);
  peakHolds[id] = [nextL, nextR];
  if (pair[0] >= 0.99 || pair[1] >= 0.99) clipFlags[id] = true;
}

watch(
  () => props.trackMeters,
  (map) => {
    if (!map) return;
    for (const [id, pair] of Object.entries(map)) {
      updateHold(id, pair);
    }
  },
  { deep: false },
);

watch(
  () => props.masterStereo,
  (pair) => {
    if (pair) updateHold("__master__", pair);
  },
);

const anySolo = computed(() => doc.project.tracks.some((tr) => tr.solo));
const soloCount = computed(() => doc.project.tracks.filter((tr) => tr.solo).length);
const anyMuted = computed(() => doc.project.tracks.some((tr) => tr.muted));

const filteredTracks = computed(() => {
  if (filter.value === "all") return doc.project.tracks;
  if (filter.value === "instrument") {
    return doc.project.tracks.filter((tr) => tr.type === "instrument" || tr.type === "midi");
  }
  return doc.project.tracks.filter((tr) => tr.type === filter.value);
});

function isTrackAudiblyMuted(track: Track): boolean {
  return track.muted || (anySolo.value && !track.solo);
}

function setTrackVolume(track: Track, value: number) {
  mutate(() => {
    track.volume = Math.max(0, Math.min(2, value));
  });
}

function setTrackPan(track: Track, value: number) {
  mutate(() => {
    track.pan = Math.max(-1, Math.min(1, value));
  });
}

function setTrackInstrument(track: Track, event: Event) {
  const val = (event.target as HTMLSelectElement).value;
  mutate(() => {
    track.instrument = val;
  });
}

function onMasterChange(event: Event) {
  const val = Number((event.target as HTMLInputElement).value);
  doc.masterVolume = val;
  setMasterVolume(val);
}

function resetMaster() {
  doc.masterVolume = 0.8;
  setMasterVolume(0.8);
}

function unmuteAll() {
  mutate(() => {
    for (const tr of doc.project.tracks) tr.muted = false;
  });
}

function resetMix() {
  mutate(() => {
    for (const tr of doc.project.tracks) {
      tr.volume = 1.0;
      tr.pan = 0;
    }
  });
  doc.masterVolume = 0.8;
  setMasterVolume(0.8);
}

function resetPeaks() {
  for (const key of Object.keys(peakHolds)) delete peakHolds[key];
  for (const key of Object.keys(clipFlags)) delete clipFlags[key];
}

function toggleEffectBypass(chain: EffectChain | undefined, isMaster = false) {
  if (!chain) {
    if (isMaster) emit("openMasterFx");
    return;
  }
  mutate(() => {
    chain.bypass = !chain.bypass;
  });
}

function toggleEffectEnabled(effect: EffectInstance) {
  mutate(() => {
    effect.enabled = !effect.enabled;
  });
}

function fxShortLabel(type: string): string {
  const map: Record<string, string> = {
    eq: "EQ",
    compressor: "CMP",
    limiter: "LIM",
    gate: "GAT",
    reverb: "REV",
    delay: "DLY",
    chorus: "CHR",
    gain: "GN",
  };
  return map[type] ?? type.slice(0, 3).toUpperCase();
}

function panLabel(pan: number): string {
  const pct = Math.round(pan * 100);
  if (pct === 0) return "C";
  return pct < 0 ? `L${Math.abs(pct)}` : `R${pct}`;
}

function dbLabel(gain: number): string {
  if (gain <= 0.001) return "-∞";
  const db = 20 * Math.log10(gain);
  return `${db >= 0 ? "+" : ""}${db.toFixed(1)}`;
}

function meterPct(value: number): number {
  if (!Number.isFinite(value) || value <= 0.0005) return 0;
  // Logarithmic-feeling dB mapping (-48 dBFS .. 0 dBFS -> 0..100%)
  const db = Math.max(-48, 20 * Math.log10(Math.min(1.2, value)));
  return Math.max(0, Math.min(100, ((db + 48) / 48) * 100));
}

function trackMeterPair(id: string): [number, number] {
  return props.trackMeters?.[id] ?? [0, 0];
}

function masterMeterPair(): [number, number] {
  const pair = props.masterStereo;
  if (pair && (pair[0] > 0 || pair[1] > 0)) return pair;
  const fallback = props.activeMeter?.output ?? 0;
  return [fallback, fallback];
}

function peakDbText(id: string): string {
  const hold = peakHolds[id];
  if (!hold) return "-∞";
  const peak = Math.max(hold[0], hold[1]);
  return peak <= 0.0005 ? "-∞" : `${(20 * Math.log10(peak)).toFixed(1)}`;
}
</script>

<template>
  <aside class="mixer-panel" :aria-label="t('mixerTitle')">
    <header class="mixer-header">
      <div class="header-left">
        <M3Icon name="sliders" :size="15" class="accent-icon" />
        <span class="mixer-title">{{ t("mixerTitle") }}</span>
        <div class="m3e-group filter-group">
          <button :class="{ active: filter === 'all' }" @click="filter = 'all'">{{ t("mixerAll") }}</button>
          <button :class="{ active: filter === 'voice' }" @click="filter = 'voice'">{{ t("mixerVocals") }}</button>
          <button :class="{ active: filter === 'instrument' }" @click="filter = 'instrument'">{{ t("mixerInstruments") }}</button>
          <button :class="{ active: filter === 'audio' }" @click="filter = 'audio'">{{ t("mixerAudio") }}</button>
        </div>
      </div>

      <div class="header-right">
        <div class="m3e-group utility-group">
          <button @click="emit('addTrack', 'voice')">{{ t("mixerAddVoice") }}</button>
          <button @click="emit('addTrack', 'instrument')">{{ t("mixerAddInst") }}</button>
        </div>
        <div class="m3e-group utility-group">
          <button :disabled="!anySolo" :class="{ 'solo-warn': anySolo }" @click="clearSolo">
            {{ t("mixerClearSoloShort") }}{{ soloCount ? ` (${soloCount})` : "" }}
          </button>
          <button :disabled="!anyMuted" @click="unmuteAll">{{ t("mixerUnmuteAll") }}</button>
          <button @click="resetPeaks">{{ t("mixerResetPeaks") }}</button>
          <button @click="resetMix">{{ t("mixerResetMix") }}</button>
        </div>
        <button class="close-btn m3e-btn" :title="t('close')" :aria-label="t('close')" @click="emit('close')">
          <M3Icon name="close" :size="14" />
        </button>
      </div>
    </header>

    <div class="strips-scroll">
      <div v-if="!filteredTracks.length" class="empty-mixer">{{ t("mixerNoTracks") }}</div>

      <div
        v-for="track in filteredTracks"
        :key="track.id"
        class="strip"
        :class="{ selected: doc.selectedTrack === track.id, dimmed: isTrackAudiblyMuted(track) }"
        @pointerdown="doc.selectedTrack = track.id"
      >
        <div class="color-bar" :style="{ backgroundColor: track.color }"></div>
        <div class="strip-name" :title="track.name">{{ track.name }}</div>

        <select
          v-if="track.type === 'instrument' || track.type === 'midi'"
          class="inst-select"
          :value="track.instrument || 'piano'"
          :aria-label="`${track.name} ${t('instrument')}`"
          @change="setTrackInstrument(track, $event)"
          @click.stop
        >
          <option v-for="kind in INSTRUMENT_OPTIONS" :key="kind" :value="kind">{{ t(kind as any) }}</option>
        </select>
        <div v-else class="strip-type">{{ track.type }}</div>

        <!-- Live FX Inserts Rack -->
        <div class="fx-rack">
          <div class="fx-slots">
            <button
              v-for="fx in (track.effects?.chain ?? []).slice(0, 4)"
              :key="fx.id"
              class="fx-slot"
              :class="{ on: fx.enabled && !track.effects?.bypass }"
              :title="fx.type"
              @click.stop="toggleEffectEnabled(fx)"
            >
              {{ fxShortLabel(fx.type) }}
            </button>
            <span v-if="!(track.effects?.chain?.length)" class="fx-empty">{{ t("mixerNoFx") }}</span>
          </div>
          <div class="m3e-group fx-bar">
            <button class="fx-act" :title="t('fxTrack')" @click.stop="emit('openTrackFx', track.id)">
              {{ t("mixerAddFx") }}
            </button>
            <button
              class="fx-act byp"
              :class="{ active: track.effects?.bypass }"
              :disabled="!track.effects?.chain?.length"
              :title="t('fxBypass')"
              @click.stop="toggleEffectBypass(track.effects)"
            >
              {{ t("mixerBypassFx") }}
            </button>
          </div>
        </div>

        <div class="m3e-group ms-row">
          <button
            class="ms-btn mute"
            :class="{ active: track.muted }"
            :title="t('mute')"
            @click.stop="toggleTrackFlag(track.id, 'muted')"
          >M</button>
          <button
            class="ms-btn solo"
            :class="{ active: track.solo }"
            :title="t('solo')"
            @click.stop="toggleTrackFlag(track.id, 'solo')"
          >S</button>
        </div>

        <label class="pan-wrap" :title="t('doubleClickReset')">
          <span class="tiny-val">{{ panLabel(track.pan) }}</span>
          <input
            type="range"
            min="-1"
            max="1"
            step="0.02"
            :value="track.pan"
            :aria-label="`${track.name} ${t('pan')}`"
            @input="setTrackPan(track, Number(($event.target as HTMLInputElement).value))"
            @dblclick.stop="setTrackPan(track, 0)"
          />
        </label>

        <button
          v-if="clipFlags[track.id]"
          class="clip-badge"
          @click.stop="delete clipFlags[track.id]"
        >{{ t("mixerClip") }}</button>

        <div class="meter-fader-area">
          <div class="db-scale" aria-hidden="true">
            <span>+6</span><span>+3</span><span>0</span><span>-6</span><span>-∞</span>
          </div>
          <div class="fader-wrap">
            <input
              type="range"
              class="v-fader"
              min="0"
              max="2"
              step="0.01"
              :value="track.volume"
              :title="t('doubleClickReset')"
              :aria-label="`${track.name} ${t('volume')}`"
              @input="setTrackVolume(track, Number(($event.target as HTMLInputElement).value))"
              @dblclick.stop="setTrackVolume(track, 1)"
            />
          </div>
          <div class="dual-meters" aria-hidden="true">
            <div v-for="(val, ch) in trackMeterPair(track.id)" :key="ch" class="meter-track">
              <div class="meter-fill" :class="{ clip: val >= 0.99 }" :style="{ height: `${meterPct(val)}%` }"></div>
              <div
                v-if="(peakHolds[track.id]?.[ch] ?? 0) > 0.01"
                class="peak-hold"
                :style="{ bottom: `${meterPct(peakHolds[track.id]![ch]!)}%` }"
              ></div>
            </div>
          </div>
        </div>

        <div class="readout-row">
          <span class="db-val">{{ dbLabel(track.volume) }}</span>
          <span class="pk-val">{{ peakDbText(track.id) }}</span>
        </div>
      </div>

      <!-- Master channel strip -->
      <div class="strip master-strip">
        <div class="color-bar master-bar"></div>
        <div class="strip-name">{{ t("fxMasterBus") }}</div>
        <div class="strip-type">BUS · STEREO</div>

        <div class="fx-rack">
          <div class="fx-slots">
            <button
              v-for="fx in (doc.project.masterEffects?.chain ?? []).slice(0, 4)"
              :key="fx.id"
              class="fx-slot"
              :class="{ on: fx.enabled && !doc.project.masterEffects?.bypass }"
              :title="fx.type"
              @click.stop="toggleEffectEnabled(fx)"
            >
              {{ fxShortLabel(fx.type) }}
            </button>
            <span v-if="!(doc.project.masterEffects?.chain?.length)" class="fx-empty">{{ t("mixerNoFx") }}</span>
          </div>
          <div class="m3e-group fx-bar">
            <button class="fx-act" :title="t('fxMaster')" @click.stop="emit('openMasterFx')">
              {{ t("mixerAddFx") }}
            </button>
            <button
              class="fx-act byp"
              :class="{ active: doc.project.masterEffects?.bypass }"
              :disabled="!doc.project.masterEffects?.chain?.length"
              :title="t('fxBypass')"
              @click.stop="toggleEffectBypass(doc.project.masterEffects, true)"
            >
              {{ t("mixerBypassFx") }}
            </button>
          </div>
        </div>

        <button
          class="mono-btn m3e-btn"
          :class="{ active: masterMono }"
          :aria-pressed="masterMono"
          @click.stop="emit('toggleMono')"
        >
          {{ t("mixerMonoCheck") }}
        </button>

        <button
          v-if="clipFlags.__master__"
          class="clip-badge"
          @click.stop="delete clipFlags.__master__"
        >{{ t("mixerClip") }}</button>

        <div class="meter-fader-area master-area">
          <div class="db-scale" aria-hidden="true">
            <span>0</span><span>-3</span><span>-6</span><span>-12</span><span>-∞</span>
          </div>
          <div class="fader-wrap">
            <input
              type="range"
              class="v-fader"
              min="0"
              max="1"
              step="0.01"
              :value="doc.masterVolume"
              :title="t('doubleClickReset')"
              :aria-label="t('masterVolume')"
              @input="onMasterChange"
              @dblclick.stop="resetMaster"
            />
          </div>
          <div class="dual-meters wide" aria-hidden="true">
            <div v-for="(val, ch) in masterMeterPair()" :key="ch" class="meter-track">
              <div class="meter-fill" :class="{ clip: val >= 0.99 }" :style="{ height: `${meterPct(val)}%` }"></div>
              <div
                v-if="(peakHolds.__master__?.[ch] ?? 0) > 0.01"
                class="peak-hold"
                :style="{ bottom: `${meterPct(peakHolds.__master__![ch]!)}%` }"
              ></div>
            </div>
          </div>
        </div>

        <div class="readout-row">
          <span class="db-val">{{ dbLabel(doc.masterVolume) }}</span>
          <span class="pk-val">{{ peakDbText("__master__") }}</span>
        </div>
      </div>
    </div>
  </aside>
</template>

<style scoped>
.mixer-panel {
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
  color: var(--text);
}

.mixer-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 6px 10px;
  background: var(--m3-surface-recessed);
  border-bottom: 1px solid var(--m3-outline-variant);
  flex: none;
  overflow-x: auto;
}

.header-left,
.header-right {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: none;
}

.accent-icon {
  color: var(--accent);
}

.mixer-title {
  font-size: 12px;
  font-weight: 600;
  white-space: nowrap;
}

.filter-group > button,
.utility-group > button {
  height: 24px;
  padding: 0 9px;
  border: 1px solid transparent;
  background: var(--m3-surface-control);
  color: var(--m3-text-muted);
  font: inherit;
  font-size: 11px;
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
}

.filter-group > button:hover:not(:disabled),
.utility-group > button:hover:not(:disabled) {
  background: var(--m3-surface-control-hover);
  color: var(--text);
}

.filter-group > button.active {
  background: var(--m3-tonal-bg);
  color: var(--m3-on-primary-container);
  border-color: color-mix(in srgb, var(--accent) 34%, transparent);
}

.utility-group > button.solo-warn {
  background: var(--accent);
  color: #181304;
  font-weight: 600;
}

.utility-group > button:disabled {
  opacity: 0.36;
  cursor: default;
}

.close-btn {
  width: 24px;
  height: 24px;
  border: 1px solid transparent;
  background: var(--m3-surface-control);
  color: var(--m3-text-muted);
  cursor: pointer;
}

.close-btn:hover {
  background: var(--m3-surface-control-hover);
  color: var(--text);
}

.strips-scroll {
  display: flex;
  gap: 7px;
  padding: 8px;
  flex: 1;
  min-height: 0;
  overflow-x: auto;
  overflow-y: hidden;
  align-items: stretch;
}

.empty-mixer {
  display: grid;
  place-items: center;
  flex: 1;
  color: var(--m3-text-muted);
  font-size: 12px;
}

.strip {
  width: 114px;
  flex: none;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 5px;
  padding: 7px 7px 6px;
  background: var(--m3-surface-recessed);
  border: 1px solid var(--m3-outline-variant);
  border-radius: 14px;
  box-sizing: border-box;
  transition: opacity 150ms ease, border-color 140ms ease;
}

.strip.selected {
  border-color: var(--accent);
}

.strip.dimmed {
  opacity: 0.62;
}

.master-strip {
  width: 128px;
  margin-left: auto;
  border-color: color-mix(in srgb, var(--accent) 44%, transparent);
  background: color-mix(in srgb, var(--panel) 84%, var(--background));
}

.color-bar {
  width: 100%;
  height: 4px;
  border-radius: var(--m3-radius-pill);
  flex: none;
}

.master-bar {
  background: var(--accent);
}

.strip-name {
  font-size: 11.5px;
  font-weight: 600;
  max-width: 100%;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.strip-type {
  font-size: 9px;
  text-transform: uppercase;
  letter-spacing: 0.04em;
  color: var(--m3-text-subtle);
  font-family: "JetBrains Mono", monospace;
}

.inst-select {
  width: 100%;
  height: 20px;
  padding: 0 4px;
  font: inherit;
  font-size: 10px;
  color: var(--text);
  background: var(--m3-surface-control);
  border: 1px solid var(--m3-outline-variant);
  border-radius: 6px;
  outline: none;
}

.fx-rack {
  width: 100%;
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 4px;
  background: color-mix(in srgb, var(--background) 42%, transparent);
  border: 1px solid var(--m3-outline-variant);
  border-radius: 8px;
  box-sizing: border-box;
}

.fx-slots {
  display: flex;
  flex-wrap: wrap;
  gap: 2px;
  min-height: 17px;
  justify-content: center;
  align-items: center;
}

.fx-slot {
  height: 15px;
  padding: 0 4px;
  border-radius: 4px;
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-control);
  color: var(--m3-text-subtle);
  font-size: 8.5px;
  font-weight: 600;
  font-family: "JetBrains Mono", monospace;
  cursor: pointer;
}

.fx-slot.on {
  background: color-mix(in srgb, var(--accent) 22%, transparent);
  border-color: color-mix(in srgb, var(--accent) 50%, transparent);
  color: var(--accent);
}

.fx-empty {
  font-size: 9px;
  color: var(--m3-text-subtle);
}

.fx-bar {
  width: 100%;
  display: flex;
}

.fx-act {
  flex: 1;
  height: 19px;
  padding: 0 4px;
  border: 1px solid transparent;
  background: var(--m3-surface-control);
  color: var(--m3-text-muted);
  font: inherit;
  font-size: 9.5px;
  font-weight: 600;
  cursor: pointer;
}

.fx-act:hover:not(:disabled) {
  background: var(--m3-surface-control-hover);
  color: var(--text);
}

.fx-act.byp.active {
  background: #8f6324;
  color: #fff;
}

.fx-act:disabled {
  opacity: 0.35;
  cursor: default;
}

.ms-row {
  display: flex;
  width: 100%;
}

.ms-btn {
  flex: 1;
  height: 22px;
  font-size: 10.5px;
  font-weight: 700;
  border: 1px solid transparent;
  background: var(--m3-surface-control);
  color: var(--m3-text-muted);
  cursor: pointer;
}

.ms-btn:hover {
  background: var(--m3-surface-control-hover);
  color: var(--text);
}

.ms-btn.mute.active {
  background: #c94a4a;
  color: #fff;
}

.ms-btn.solo.active {
  background: var(--accent);
  color: #181304;
}

.mono-btn {
  width: 100%;
  height: 22px;
  font-size: 10px;
  font-weight: 700;
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-control);
  color: var(--m3-text-muted);
  cursor: pointer;
}

.mono-btn.active {
  background: var(--m3-tonal-bg);
  color: var(--accent);
  border-color: color-mix(in srgb, var(--accent) 45%, transparent);
}

.pan-wrap {
  display: flex;
  flex-direction: column;
  align-items: center;
  width: 100%;
  gap: 1px;
}

.pan-wrap input {
  width: 100%;
  height: 14px;
}

.pan-wrap input::-webkit-slider-runnable-track {
  height: 4px;
}

.pan-wrap input::-webkit-slider-thumb {
  width: 5px;
  height: 12px;
  margin-top: -4px;
}

.tiny-val {
  font-size: 9.5px;
  font-family: "JetBrains Mono", monospace;
  color: var(--m3-text-muted);
}

.clip-badge {
  width: 100%;
  height: 16px;
  padding: 0;
  border: none;
  border-radius: 4px;
  background: #d94343;
  color: #fff;
  font-size: 9px;
  font-weight: 700;
  letter-spacing: 0.05em;
  cursor: pointer;
}

.meter-fader-area {
  flex: 1;
  min-height: 82px;
  width: 100%;
  display: flex;
  align-items: stretch;
  justify-content: space-between;
  gap: 4px;
  padding: 2px 2px 0;
  box-sizing: border-box;
}

.db-scale {
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  font-size: 8px;
  font-family: "JetBrains Mono", monospace;
  color: var(--m3-text-subtle);
  text-align: right;
  min-width: 18px;
  padding: 2px 0;
}

.fader-wrap {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 76px;
}

.v-fader {
  writing-mode: vertical-lr;
  direction: rtl;
  height: 100%;
  width: 20px;
  cursor: pointer;
}

.dual-meters {
  display: flex;
  gap: 3px;
  align-items: stretch;
  height: 100%;
}

.dual-meters.wide .meter-track {
  width: 9px;
}

.meter-track {
  position: relative;
  width: 6px;
  background: color-mix(in srgb, var(--background) 70%, transparent);
  border: 1px solid var(--m3-outline-variant);
  border-radius: 3px;
  display: flex;
  align-items: flex-end;
  overflow: hidden;
}

.meter-fill {
  width: 100%;
  background: linear-gradient(to top, #4ac47e 0%, #c9c958 68%, var(--accent) 82%, #e05252 100%);
  transition: height 55ms linear;
}

.meter-fill.clip {
  background: #e05252;
}

.peak-hold {
  position: absolute;
  left: 0;
  right: 0;
  height: 2px;
  background: #fff;
  opacity: 0.85;
  pointer-events: none;
}

.readout-row {
  width: 100%;
  display: flex;
  justify-content: space-between;
  font-size: 9.5px;
  font-family: "JetBrains Mono", monospace;
  font-variant-numeric: tabular-nums;
  padding-top: 2px;
  border-top: 1px solid var(--m3-outline-variant);
}

.db-val {
  color: var(--text);
  font-weight: 600;
}

.pk-val {
  color: var(--m3-text-subtle);
}
</style>
