<script setup lang="ts">
import { doc, mutate, toggleTrackFlag, type Track } from "../project";
import { t } from "../i18n";

const emit = defineEmits<{
  openTrackFx: [trackId: string];
  openMasterFx: [];
  close: [];
}>();

defineProps<{
  activeMeter?: { output: number };
}>();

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
</script>

<template>
  <aside class="mixer-panel" :aria-label="t('mixerTitle')">
    <header class="mixer-header">
      <span class="mixer-title">{{ t("mixerTitle") }}</span>
      <button class="close-btn" :title="t('close')" @click="emit('close')">×</button>
    </header>

    <div class="strips-scroll">
      <div
        v-for="track in doc.project.tracks"
        :key="track.id"
        class="strip"
        :class="{ selected: doc.selectedTrack === track.id }"
        @pointerdown="doc.selectedTrack = track.id"
      >
        <div class="color-bar" :style="{ backgroundColor: track.color }"></div>
        <div class="strip-name" :title="track.name">{{ track.name }}</div>
        <div class="strip-type">{{ track.instrument || track.type }}</div>

        <button class="fx-btn" :title="t('fxTrack')" @click.stop="emit('openTrackFx', track.id)">FX</button>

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

        <label class="pan-wrap">
          <span class="tiny-val">{{ panLabel(track.pan) }}</span>
          <input
            type="range"
            min="-1"
            max="1"
            step="0.05"
            :value="track.pan"
            :aria-label="`${track.name} ${t('pan')}`"
            @input="setTrackPan(track, Number(($event.target as HTMLInputElement).value))"
          />
        </label>

        <div class="fader-wrap">
          <input
            type="range"
            class="v-fader"
            min="0"
            max="2"
            step="0.01"
            :value="track.volume"
            :aria-label="`${track.name} ${t('volume')}`"
            @input="setTrackVolume(track, Number(($event.target as HTMLInputElement).value))"
          />
        </div>
        <div class="db-val">{{ dbLabel(track.volume) }} dB</div>
      </div>

      <!-- Master channel strip -->
      <div class="strip master-strip">
        <div class="color-bar master-bar"></div>
        <div class="strip-name">{{ t("fxMasterBus") }}</div>
        <div class="strip-type">BUS</div>

        <button class="fx-btn" :title="t('fxMaster')" @click.stop="emit('openMasterFx')">FX</button>

        <div class="master-meter-wrap">
          <div class="meter-track">
            <div
              class="meter-fill"
              :class="{ clip: (activeMeter?.output ?? 0) >= 0.99 }"
              :style="{ height: `${Math.min(100, Math.round((activeMeter?.output ?? 0) * 100))}%` }"
            ></div>
          </div>
          <div class="fader-wrap">
            <input
              type="range"
              class="v-fader"
              min="0"
              max="1"
              step="0.01"
              v-model.number="doc.masterVolume"
              :aria-label="t('masterVolume')"
            />
          </div>
        </div>
        <div class="db-val">{{ dbLabel(doc.masterVolume) }} dB</div>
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
  padding: 8px 14px;
  background: var(--m3-surface-recessed);
  border-bottom: 1px solid var(--m3-outline-variant);
  flex: none;
}

.mixer-title {
  font-size: 12px;
  font-weight: 600;
  color: var(--text);
}

.close-btn {
  width: 24px;
  height: 24px;
  border: none;
  border-radius: var(--m3-radius-pill);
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
  gap: 6px;
  padding: 8px;
  flex: 1;
  overflow-x: auto;
  overflow-y: hidden;
  align-items: stretch;
}

.strip {
  width: 84px;
  flex: none;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  padding: 8px 7px;
  background: var(--m3-surface-recessed);
  border: 1px solid var(--m3-outline-variant);
  border-radius: 12px;
  box-sizing: border-box;
}

.strip.selected {
  border-color: var(--accent);
}

.master-strip {
  margin-left: auto;
  border-color: color-mix(in srgb, var(--accent) 45%, transparent);
  background: color-mix(in srgb, var(--background) 85%, var(--panel));
}

.color-bar {
  width: 100%;
  height: 4px;
  border-radius: 2px;
}

.master-bar {
  background: var(--accent);
}

.strip-name {
  font-size: 11px;
  font-weight: 600;
  max-width: 100%;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.strip-type {
  font-size: 9px;
  text-transform: uppercase;
  opacity: 0.55;
  font-family: "JetBrains Mono", monospace;
}

.fx-btn {
  width: 100%;
  height: 20px;
  font-size: 10px;
  font-weight: 700;
  border: 1px solid var(--bar);
  border-radius: 3px;
  background: var(--button);
  color: var(--text);
  cursor: pointer;
}
.fx-btn:hover {
  border-color: var(--accent);
  color: var(--accent);
}

.ms-row {
  display: flex;
  gap: 4px;
  width: 100%;
}

.ms-btn {
  flex: 1;
  height: 20px;
  font-size: 10px;
  font-weight: 700;
  border: 1px solid var(--bar);
  border-radius: 3px;
  background: var(--button);
  color: var(--text);
  cursor: pointer;
}
.ms-btn.mute.active {
  background: #c94a4a;
  color: #fff;
  border-color: #c94a4a;
}
.ms-btn.solo.active {
  background: var(--accent);
  color: #1a1405;
  border-color: var(--accent);
}

.pan-wrap {
  display: flex;
  flex-direction: column;
  align-items: center;
  width: 100%;
  gap: 2px;
}
.pan-wrap input {
  width: 100%;
  accent-color: var(--accent);
}

.tiny-val {
  font-size: 10px;
  font-family: "JetBrains Mono", monospace;
  opacity: 0.7;
}

.fader-wrap {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 90px;
}

.v-fader {
  writing-mode: vertical-lr;
  direction: rtl;
  height: 100%;
  accent-color: var(--accent);
  cursor: pointer;
}

.master-meter-wrap {
  flex: 1;
  display: flex;
  align-items: stretch;
  gap: 8px;
  min-height: 90px;
}

.meter-track {
  width: 8px;
  background: rgba(255, 255, 255, 0.08);
  border-radius: 2px;
  display: flex;
  align-items: flex-end;
  overflow: hidden;
}

.meter-fill {
  width: 100%;
  background: var(--accent);
  transition: height 60ms linear;
}
.meter-fill.clip {
  background: #e05252;
}

.db-val {
  font-size: 10px;
  font-family: "JetBrains Mono", monospace;
  opacity: 0.75;
  white-space: nowrap;
}
</style>
