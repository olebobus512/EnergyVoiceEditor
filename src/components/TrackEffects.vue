<script setup lang="ts">
import { computed, nextTick, ref, shallowRef, watch, watchEffect } from "vue";
import { invoke } from "@tauri-apps/api/core";
import {
  chainPresets, clampParameter, definition, effectPresets, effectsRegistry, emptyChain,
  MAX_EFFECTS, newEffect, type EffectChain, type EffectDefinition, type EffectInstance,
  type EffectParameter, type MeterFrame,
} from "../effects";
import { beginChange, canRedo, canUndo, doc, mutate, newId, plain, redo, undo, type Track } from "../project";
import { t, type MessageKey } from "../i18n";

const props = defineProps<{ track?: Track; meter?: MeterFrame; playing: boolean; busy: boolean; open: boolean }>();
const emit = defineEmits<{ close: []; audition: []; monitor: [id: string | undefined] }>();

const stored = computed(() => props.track ? props.track.effects : doc.project.masterEffects);
const editable = computed(() => !stored.value || stored.value.version === 1);
const chain = computed(() => editable.value ? stored.value?.chain ?? [] : []);
const selectedId = ref("");
const selected = computed(() => chain.value.find((effect) => effect.id === selectedId.value) ?? chain.value[0]);
const selectedDefinition = computed(() => selected.value && definition(selected.value));
const showCatalog = ref(false);
const searchBox = ref<HTMLInputElement>();
const search = ref("");
const category = ref<MessageKey | "">("");
const categories = [...new Set(effectsRegistry.map((effect) => effect.category))];
const results = computed(() => {
  const query = search.value.trim().toLocaleLowerCase();
  return effectsRegistry.filter((effect) =>
    (!category.value || category.value === effect.category) &&
    [effect.id, t(effect.label), t(effect.description)].some((text) => text.toLocaleLowerCase().includes(query)));
});
const dragging = ref("");
const dropTarget = ref("");
const dropAfter = ref(false);
const band = ref<MessageKey>("fxBell2");
const parameters = computed(() => selectedDefinition.value?.params.filter((param) => !param.group || param.group === band.value) ?? []);
const availablePresets = computed(() => effectPresets[selected.value?.type ?? ""] ?? []);
const presetChoice = ref("");
const presetForm = ref<"save" | "rename" | null>(null);
const presetName = ref("");
const userPresets = computed(() => doc.project.effectPresets ?? []);
const userPreset = computed(() => userPresets.value.find((item) => `user:${item.id}` === presetChoice.value));
// The dock stays mounted when closed so copies are available on another track.
const copiedChain = shallowRef<EffectChain>();
const copiedEffect = shallowRef<EffectInstance>();
const presetSource = computed(() => userPreset.value?.effects ??
  (presetChoice.value === "clipboard" ? copiedChain.value : undefined));
const canPasteSettings = computed(() => copiedEffect.value?.type === selected.value?.type &&
  copiedEffect.value?.version === selected.value?.version && Boolean(copiedEffect.value));

watch(() => props.track?.id, () => {
  selectedId.value = "";
  band.value = "fxBell2";
  showCatalog.value = false;
  presetForm.value = null;
  presetChoice.value = "";
});
watch(() => selected.value?.id, (id) => emit("monitor", id), { immediate: true });

function getChain(): EffectChain {
  if (stored.value) return stored.value;
  if (props.track) return props.track.effects = emptyChain();
  return doc.project.masterEffects = emptyChain();
}

function isKnown(effect: EffectInstance) {
  return Boolean(definition(effect));
}

function effectName(effect: EffectInstance) {
  const spec = definition(effect);
  return spec ? t(spec.label) : t("fxUnavailable", effect.type);
}

async function toggleCatalog() {
  showCatalog.value = !showCatalog.value;
  if (!showCatalog.value) return;
  await nextTick();
  searchBox.value?.focus();
}

function addEffect(item: EffectDefinition) {
  if (chain.value.length >= MAX_EFFECTS) return;
  const effect = newEffect(item.id);
  mutate(() => getChain().chain.push(effect));
  selectedId.value = effect.id;
  showCatalog.value = false;
}

function removeEffect(effect: EffectInstance) {
  const index = chain.value.indexOf(effect);
  mutate(() => getChain().chain.splice(index, 1));
  if (selectedId.value === effect.id) selectedId.value = chain.value[index]?.id ?? chain.value[index - 1]?.id ?? "";
}

function duplicateEffect(effect: EffectInstance) {
  if (chain.value.length >= MAX_EFFECTS) return;
  const copy = { ...plain(effect), id: newId() };
  mutate(() => getChain().chain.splice(chain.value.indexOf(effect) + 1, 0, copy));
  selectedId.value = copy.id;
}

function moveEffect(id: string, to: number) {
  const from = chain.value.findIndex((effect) => effect.id === id);
  if (from === -1 || to < 0 || to >= chain.value.length || from === to) return;
  mutate(() => {
    const [effect] = getChain().chain.splice(from, 1);
    getChain().chain.splice(to, 0, effect);
  });
  selectedId.value = id;
}

function startDrag(event: DragEvent, id: string) {
  if (!event.dataTransfer) return;
  event.dataTransfer.setData("text/plain", id);
  event.dataTransfer.effectAllowed = "move";
  dragging.value = id;
}

function hoverDrag(event: DragEvent, id: string) {
  if (!dragging.value || dragging.value === id) return;
  event.preventDefault();
  const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
  dropTarget.value = id;
  dropAfter.value = event.clientY > rect.top + rect.height / 2;
}

function stopDrag() {
  dragging.value = "";
  dropTarget.value = "";
}

function dropEffect(event: DragEvent, index: number) {
  if (!dragging.value) return;
  event.preventDefault();
  const from = chain.value.findIndex((effect) => effect.id === dragging.value);
  const target = index + Number(dropAfter.value) - Number(from < index + Number(dropAfter.value));
  moveEffect(dragging.value, target);
  stopDrag();
}

function toggleBypass() {
  mutate(() => {
    const effects = getChain();
    effects.bypass = !effects.bypass;
  });
}

function applyPreset(replace: boolean) {
  const preset = replaceablePreset();
  if (!preset || preset.version !== 1 ||
      preset.chain.length + (replace ? 0 : chain.value.length) > MAX_EFFECTS) return;
  const copy = plain(preset.chain).map((effect) => ({ ...effect, id: newId() }));
  mutate(() => {
    const effects = getChain();
    if (replace) {
      effects.chain = copy;
      effects.bypass = preset.bypass;
    } else {
      effects.chain.push(...copy);
    }
  });
  if (copy.length) selectedId.value = copy[0].id;
}

function replaceablePreset() {
  return presetSource.value ?? chainPresets.find((preset) => preset.id === presetChoice.value)?.build();
}

function openPresetForm(mode: "save" | "rename") {
  presetName.value = mode === "rename" ? userPreset.value?.name ?? "" : "";
  presetForm.value = mode;
}

function savePreset() {
  const name = presetName.value.trim();
  if (!name) return;
  if (presetForm.value === "rename" && userPreset.value) {
    const preset = userPreset.value;
    mutate(() => { preset.name = name; });
  } else if (presetForm.value === "save" && stored.value) {
    const preset = { id: newId(), name, effects: plain(stored.value) };
    mutate(() => (doc.project.effectPresets ??= []).push(preset));
    presetChoice.value = `user:${preset.id}`;
  }
  presetForm.value = null;
}

function deletePreset() {
  const preset = userPreset.value;
  if (!preset) return;
  mutate(() => { doc.project.effectPresets = userPresets.value.filter((item) => item.id !== preset.id); });
  presetChoice.value = "";
}

function copyChain() {
  if (!stored.value) return;
  copiedChain.value = plain(stored.value);
}

function copySettings() {
  if (!selected.value) return;
  copiedEffect.value = plain(selected.value);
}

function pasteSettings() {
  const effect = selected.value;
  if (!effect || !copiedEffect.value || !canPasteSettings.value) return;
  const parameters = plain(copiedEffect.value.parameters);
  mutate(() => { effect.parameters = parameters; });
}

function setEffectPreset(index?: number) {
  const effect = selected.value;
  if (!effect) return;
  const preset = index === undefined ? undefined : availablePresets.value[index];
  const defaults = newEffect(effect.type, preset?.parameters).parameters;
  mutate(() => { effect.parameters = { ...effect.parameters, ...defaults }; });
}

function parameterValue(param: EffectParameter) {
  return clampParameter(param, selected.value?.parameters[param.id]);
}

let gesture: { id: string; saved: boolean } | undefined;

function startGesture(id: string) {
  if (gesture?.id !== id) gesture = { id, saved: false };
}

function endGesture() {
  gesture = undefined;
}

function updateParameters(effect: EffectInstance, values: Record<string, number>, gestureId?: string) {
  const changed = Object.entries(values).filter(([key, value]) => effect.parameters[key] !== value);
  if (!changed.length) return;
  if (!gesture || gesture.id !== gestureId) {
    beginChange();
  } else if (!gesture.saved) {
    beginChange();
    gesture.saved = true;
  }
  for (const [key, value] of changed) effect.parameters[key] = value;
}

function setValue(param: EffectParameter, value: number, gesturing = false) {
  if (!selected.value || !Number.isFinite(value)) return;
  updateParameters(selected.value, { [param.id]: clampParameter(param, value) }, gesturing ? param.id : undefined);
}

function numberInput(event: Event, param: EffectParameter) {
  const input = event.target as HTMLInputElement;
  setValue(param, input.valueAsNumber);
  input.value = String(parameterValue(param));
}

const keyboardSteps = ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "PageUp", "PageDown", "Home", "End"];

function sliderValue(param: EffectParameter) {
  const value = parameterValue(param);
  return param.log ? Math.round(1000 * Math.log(value / param.min) / Math.log(param.max / param.min)) : value;
}

function sliderInput(event: Event, param: EffectParameter) {
  const number = (event.target as HTMLInputElement).valueAsNumber;
  const value = param.log ? param.min * (param.max / param.min) ** (number / 1000) : number;
  const digits = param.step < 0.1 ? 2 : param.step < 1 ? 1 : 0;
  setValue(param, Number(value.toFixed(digits)), true);
}

const maxHz = computed(() => Math.min(20000, doc.project.sampleRate * 0.45));
const graphWidth = 360;
const graphHeight = 124;
const y = (db: number) => graphHeight * (1 - (Math.min(24, Math.max(-24, db)) + 24) / 48);
const x = (hz: number) => graphWidth * Math.log(Math.max(20, Math.min(maxHz.value, hz)) / 20) / Math.log(maxHz.value / 20);
const markers = [20, 100, 1000, 5000, 10000, 20000];
const eqBands: [string, MessageKey][] = [
  ["hp", "fxHighPass"], ["low", "fxLowShelf"], ["bell1", "fxBell1"], ["bell2", "fxBell2"],
  ["bell3", "fxBell3"], ["high", "fxHighShelf"], ["lp", "fxLowPass"],
];
const response = ref<number[]>([]);
const responseLine = computed(() => response.value.map((db, i, curve) =>
  `${i * graphWidth / Math.max(1, curve.length - 1)},${y(db)}`).join(" "));
const points = computed(() => {
  const effect = selected.value;
  if (effect?.type !== "eq") return [];
  return eqBands.map(([id, label]) => ({
    id, label, enabled: effect.parameters[`${id}_on`] === 1,
    x: x(Number(effect.parameters[`${id}_hz`])),
    y: y(Number(effect.parameters[`${id}_db`] ?? 0)),
  }));
});

watchEffect((onCleanup) => {
  const effect = selected.value;
  if (!props.open || selectedDefinition.value?.id !== "eq" || !effect) {
    response.value = [];
    return;
  }
  const snapshot = plain(effect);
  const rate = doc.project.sampleRate;
  let valid = true;
  const timer = window.setTimeout(async () => {
    try {
      const result = await invoke<number[]>("fx_eq_response", { effect: snapshot, sampleRate: rate });
      if (valid) response.value = result ?? [];
    } catch {
      if (valid) response.value = [];
    }
  }, 30);
  onCleanup(() => { valid = false; clearTimeout(timer); });
});

const eqDrag = ref<{ id: string; pointer: number }>();

function startBandDrag(event: PointerEvent, point: (typeof points.value)[number]) {
  if (event.button !== 0) return;
  band.value = point.label;
  eqDrag.value = { id: point.id, pointer: event.pointerId };
  startGesture(point.id);
  (event.currentTarget as SVGCircleElement).setPointerCapture(event.pointerId);
}

function moveBand(event: PointerEvent) {
  const drag = eqDrag.value;
  const effect = selected.value;
  if (!drag || drag.pointer !== event.pointerId || effect?.type !== "eq") return;
  const rect = (event.currentTarget as SVGCircleElement).ownerSVGElement?.getBoundingClientRect();
  if (!rect || !rect.width || !rect.height) return;
  const fraction = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width));
  const hz = Math.round(20 * (maxHz.value / 20) ** fraction);
  const values: Record<string, number> = { [`${drag.id}_hz`]: hz };
  if (drag.id !== "hp" && drag.id !== "lp") {
    const db = 24 - 48 * (event.clientY - rect.top) / rect.height;
    values[`${drag.id}_db`] = Math.min(18, Math.max(-18, Math.round(db * 10) / 10));
  }
  updateParameters(effect, values, drag.id);
}

function stopBandDrag() {
  eqDrag.value = undefined;
  endGesture();
}

function meterDb(peak: number) {
  return peak > 0 ? `${(20 * Math.log10(peak)).toFixed(1)} dBFS` : "−∞ dBFS";
}

function meterScale(peak: number) {
  return Math.max(0, Math.min(1, (60 + 20 * Math.log10(peak)) / 60));
}
</script>

<template>
  <aside class="fx-panel" :aria-label="t(track ? 'fxTrack' : 'fxMaster')">
    <header class="fx-header">
      <div><span>{{ t(track ? 'fxTrack' : 'fxMaster') }}</span><h2>{{ track?.name ?? t('fxMasterBus') }}</h2></div>
      <button class="icon" :title="t('close')" :aria-label="t('close')" @click="emit('close')">×</button>
    </header>
    <div class="meters">
      <div v-for="[label, level] in [[t('fxMeterInput'), meter?.input ?? 0], [t('fxMeterOutput'), meter?.output ?? 0]] as const" :key="label" class="meter">
        <span>{{ label }}</span>
        <meter :aria-label="label" :class="{ clipping: level > 1 }" min="0" max="1" :value="meterScale(level)" />
        <output :class="{ clipping: level > 1 }" :title="level > 1 ? t('fxClipping') : undefined">{{ meterDb(level) }}<span v-if="level > 1" class="clip-indicator" :aria-label="t('fxClipping')"> !</span></output>
      </div>
    </div>
    <div class="row toolbar">
      <button :title="t('fxPreviewHint')" :disabled="busy" @click="emit('audition')">{{ t(busy ? 'msgRendering' : playing ? 'fxPreview' : 'fxPlay') }}</button>
      <button :disabled="!editable || !chain.length" :aria-pressed="stored?.bypass === true" @click="toggleBypass">
        {{ t('fxBypass') }}
      </button>
    </div>
    <p v-if="!editable" role="status">{{ t('fxFutureChain') }}</p>
    <template v-else>
      <div class="row toolbar">
        <button class="accent" :disabled="chain.length >= MAX_EFFECTS" :aria-expanded="showCatalog" @click="toggleCatalog">+ {{ t('fxAdd') }}</button>
        <button class="icon" :aria-label="t('undo')" :title="t('undo')" :disabled="!canUndo()" @click="undo">↶</button>
        <button class="icon" :aria-label="t('redo')" :title="t('redo')" :disabled="!canRedo()" @click="redo">↷</button>
      </div>

      <div v-if="showCatalog" class="catalog">
        <div class="row">
          <input ref="searchBox" v-model="search" type="search" :placeholder="t('fxSearch')" :aria-label="t('fxSearch')" />
          <select v-model="category" :aria-label="t('fxType')">
            <option value="">{{ t('fxType') }}</option>
            <option v-for="item in categories" :key="item" :value="item">{{ t(item) }}</option>
          </select>
        </div>
        <button v-for="item in results" :key="item.id" class="catalog-item" @click="addEffect(item)">
          <span>{{ t(item.label) }}</span><small>{{ t(item.description) }}</small>
        </button>
        <p v-if="!results.length">{{ t('fxNoResults') }}</p>
      </div>

      <p v-if="!chain.length" class="empty">{{ t('fxEmpty') }}</p>
      <p v-if="chain.length >= MAX_EFFECTS">{{ t('fxLimit', MAX_EFFECTS) }}</p>
      <ol v-if="chain.length" class="chain">
        <li v-for="(effect, index) in chain" :key="effect.id"
          :class="{ current: effect === selected, before: dropTarget === effect.id && !dropAfter, after: dropTarget === effect.id && dropAfter }"
          @dragover="hoverDrag($event, effect.id)" @drop="dropEffect($event, index)">
          <span class="grip" draggable="true" :title="t('dragToReorder')" @dragstart="startDrag($event, effect.id)" @dragend="stopDrag">⋮⋮</span>
          <button class="effect-name" :aria-current="effect === selected" @click="selectedId = effect.id">{{ effectName(effect) }}</button>
          <input type="checkbox" :title="t('eqOn')" :aria-label="`${t('eqOn')} · ${effectName(effect)}`" :checked="effect.enabled" :disabled="!isKnown(effect)"
            @change="mutate(() => { effect.enabled = !effect.enabled; })" />
          <button class="icon" :title="t('fxMoveUp')" :aria-label="t('fxMoveUp')" :disabled="index === 0" @click="moveEffect(effect.id, index - 1)">↑</button>
          <button class="icon" :title="t('fxMoveDown')" :aria-label="t('fxMoveDown')" :disabled="index === chain.length - 1" @click="moveEffect(effect.id, index + 1)">↓</button>
        </li>
      </ol>

      <div v-if="selected" :key="selected.id" class="editor">
        <div class="row">
          <h3>{{ effectName(selected) }}</h3>
          <button class="icon" :disabled="chain.length >= MAX_EFFECTS" :title="t('fxDuplicate')" :aria-label="t('fxDuplicate')" @click="duplicateEffect(selected)">⧉</button>
          <button class="icon" :title="t('fxRemove')" :aria-label="t('fxRemove')" @click="removeEffect(selected)">×</button>
        </div>
        <template v-if="selectedDefinition">
          <output v-if="playing && selected.enabled && !stored?.bypass && meter &&
              (['compressor', 'limiter'].includes(selected.type) || (selected.type === 'gate' && meter.effect.gateOpen !== null))" class="activity">
            {{ selected.type === 'gate'
              ? t(meter.effect.gateOpen ? 'fxGateOpen' : 'fxGateClosed')
              : `${t('fxMeterReduction')} · −${meter.effect.reductionDb.toFixed(1)} dB` }}
          </output>
          <fieldset :disabled="!selected.enabled">
            <div v-if="selectedDefinition.id === 'eq'" class="eq">
              <svg :viewBox="`0 0 ${graphWidth} ${graphHeight}`" preserveAspectRatio="none" role="img" :aria-label="t('fxEqGraph')">
                <path v-for="level in [-18, -12, -6, 0, 6, 12, 18]" :key="level" :class="{ zero: level === 0 }" :d="`M0 ${y(level)} H${graphWidth}`" />
                <path v-for="hz in markers.filter(hz => hz < maxHz)" :key="hz" :d="`M${x(hz)} 0 V${graphHeight}`" />
                <polyline :points="responseLine" />
                <circle v-for="point in points" :key="point.id" :cx="point.x" :cy="point.y" :r="point.label === band ? 5.5 : 4"
                  :class="{ off: !point.enabled, active: point.label === band }" @pointerdown="startBandDrag($event, point)"
                  @pointermove="moveBand" @pointerup="stopBandDrag" @lostpointercapture="stopBandDrag" @pointercancel="stopBandDrag">
                  <title>{{ t(point.label) }}</title>
                </circle>
              </svg>
              <div class="axis"><span>20 Hz</span><span>100 Hz</span><span>1 kHz</span><span>{{ (maxHz / 1000).toFixed(maxHz === 20000 ? 0 : 1) }} kHz</span></div>
              <div class="bands row">
                <button v-for="[id, label] in eqBands" :key="id" :aria-pressed="band === label" @click="band = label">{{ t(label) }}</button>
              </div>
            </div>
            <div v-for="param in parameters" :key="param.id" class="parameter"
              :class="{ synced: selected.type === 'delay' && param.id === 'time_ms' && selected.parameters.sync !== 0 }">
              <label :for="`fx-${param.id}`">{{ t(param.label) }}</label>
              <select v-if="param.choices" :id="`fx-${param.id}`" :value="parameterValue(param)"
                @change="setValue(param, Number(($event.target as HTMLSelectElement).value))"
                @dblclick="setValue(param, param.initial)">
                <option v-for="(choice, index) in param.choices" :key="choice" :value="index">{{ t(choice) }}</option>
              </select>
              <template v-else>
                <input type="range" :min="param.log ? 0 : param.min" :max="param.log ? 1000 : param.max"
                  :step="param.log ? 1 : param.step" :value="sliderValue(param)" :aria-label="t(param.label)"
                  :title="t(param.label)" :aria-valuetext="`${parameterValue(param)} ${param.unit}`"
                  :disabled="selected.type === 'delay' && param.id === 'time_ms' && selected.parameters.sync !== 0"
                  @pointerdown="startGesture(param.id)" @pointerup="endGesture" @pointercancel="endGesture" @blur="endGesture"
                  @keydown="keyboardSteps.includes($event.key) && startGesture(param.id)" @keyup="endGesture"
                  @input="sliderInput($event, param)" @dblclick="setValue(param, param.initial)" />
                <div class="numeric">
                  <input :id="`fx-${param.id}`" type="number" :min="param.min" :max="param.max" :step="param.step"
                    :value="parameterValue(param)" :disabled="selected.type === 'delay' && param.id === 'time_ms' && selected.parameters.sync !== 0"
                    @change="numberInput($event, param)" @keydown.enter="($event.target as HTMLElement).blur()" @dblclick="setValue(param, param.initial)" />
                  <span>{{ param.unit }}</span>
                </div>
              </template>
            </div>
            <div class="row tools">
              <select v-if="availablePresets.length" :aria-label="t('fxParameterPreset')" value=""
                @change="setEffectPreset(Number(($event.target as HTMLSelectElement).value)); ($event.target as HTMLSelectElement).value = ''">
                <option value="" disabled>{{ t('fxParameterPreset') }}</option>
                <option v-for="(preset, index) in availablePresets" :key="preset.name" :value="index">{{ t(preset.name) }}</option>
              </select>
              <button @click="setEffectPreset()">{{ t('reset') }}</button>
              <button @click="copySettings">{{ t('fxCopySettings') }}</button>
              <button :disabled="!canPasteSettings" @click="pasteSettings">{{ t('fxPasteSettings') }}</button>
            </div>
          </fieldset>
        </template>
      </div>

      <details class="presets">
        <summary>{{ t('fxChainPreset') }}</summary>
        <select v-model="presetChoice" :aria-label="t('fxChainPreset')">
          <option value="">{{ t('fxChainPreset') }}</option>
          <option v-for="preset in chainPresets" :key="preset.id" :value="preset.id">{{ t(preset.name) }}</option>
          <option v-for="preset in userPresets" :key="preset.id" :value="`user:${preset.id}`">{{ preset.name }}</option>
          <option v-if="copiedChain" value="clipboard">{{ t('fxPasteChain') }}</option>
        </select>
        <div v-if="presetChoice" class="row tools">
          <button :disabled="Boolean(presetSource && (presetSource.version !== 1 || presetSource.chain.length > MAX_EFFECTS))" @click="applyPreset(true)">{{ t('fxReplace') }}</button>
          <button :disabled="Boolean(presetSource && (presetSource.version !== 1 || presetSource.chain.length + chain.length > MAX_EFFECTS))" @click="applyPreset(false)">{{ t('fxAppend') }}</button>
        </div>
        <div class="row tools">
          <button :disabled="!chain.length" @click="openPresetForm('save')">{{ t('fxSavePreset') }}</button>
          <button :disabled="!chain.length" @click="copyChain">{{ t('fxCopyChain') }}</button>
          <button :disabled="!copiedChain" @click="presetChoice = 'clipboard'">{{ t('fxPasteChain') }}</button>
          <template v-if="userPreset">
            <button @click="openPresetForm('rename')">{{ t('fxRenamePreset') }}</button>
            <button @click="deletePreset">{{ t('fxDeletePreset') }}</button>
          </template>
        </div>
        <form v-if="presetForm" class="row tools" @submit.prevent="savePreset">
          <input v-model="presetName" required maxlength="100" :placeholder="t('fxPresetName')" :aria-label="t('fxPresetName')" />
          <button class="accent" type="submit">{{ t('save') }}</button>
          <button type="button" @click="presetForm = null">{{ t('cancel') }}</button>
        </form>
      </details>
    </template>
  </aside>
</template>

<style scoped>
.fx-panel {
  box-sizing: border-box;
  flex: 0 0 clamp(350px, 32vw, 450px);
  overflow: auto;
  padding: 14px;
  margin-inline-start: 8px;
  color: var(--text);
  background: var(--m3-glass);
  backdrop-filter: blur(var(--m3-blur)) saturate(135%);
  -webkit-backdrop-filter: blur(var(--m3-blur)) saturate(135%);
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--m3-radius-panel);
  box-shadow: var(--m3-shadow-panel);
  scrollbar-width: thin;
  font-size: 13px;
}
.fx-header, .row, .meter { display: flex; align-items: center; gap: 8px; }
.fx-header { justify-content: space-between; margin-bottom: 12px; }
.fx-header span, .axis, .empty, small { opacity: .75; }
.fx-header > div { min-width: 0; }
h2 { margin: 3px 0 0; font-size: 19px; overflow-wrap: anywhere; }
h3 { margin: 0; font-size: 14px; flex: 1; }
button, select, input { font: inherit; accent-color: var(--accent); }
button, select, input:not([type=checkbox], [type=range]) {
  padding: 6px 10px;
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--m3-radius-pill);
  background: var(--m3-surface-control);
  color: var(--text);
}
button:not(:disabled), summary { cursor: pointer; }
button:not(:disabled):hover, button[aria-pressed=true], button[aria-expanded=true] { border-color: var(--accent); }
button:focus-visible, select:focus-visible, input:focus-visible, summary:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
button:disabled, .synced { opacity: .48; }
.icon { min-width: 26px; min-height: 26px; padding: 2px 5px; font-size: 14px; }
.accent { color: var(--accent); }
.meters { margin-bottom: 10px; padding: 9px 12px; background: var(--m3-surface-recessed); border: 1px solid var(--m3-outline-variant); border-radius: 14px; }
.meter + .meter { margin-top: 4px; }
.meter span:first-child { width: 60px; }
.meter meter { flex: 1; width: 0; height: 9px; }
.meter meter::-webkit-meter-bar { border: 0; background: var(--bar); }
.meter meter::-webkit-meter-optimum-value { background: var(--accent); transition: width 65ms ease-out; }
.meter output { min-width: 76px; text-align: right; font-variant-numeric: tabular-nums; }
.meter output.clipping { font-weight: bold; color: var(--accent); }
.meter meter.clipping::-webkit-meter-optimum-value { background: var(--text); }
.clip-indicator { color: var(--accent); }
.toolbar, .tools { margin: 8px 0; flex-wrap: wrap; }
.catalog, .editor, .presets { background: var(--m3-surface-recessed); border: 1px solid var(--m3-outline-variant); border-radius: 14px; padding: 10px 12px; }
.catalog { margin-bottom: 8px; }
.catalog input { width: 0; flex: 1; }
.catalog select { max-width: 46%; }
.catalog-item {
  width: 100%;
  text-align: left;
  display: grid;
  gap: 3px;
  margin-top: 5px;
}
.catalog-item span { font-weight: 600; }
.chain { list-style: none; padding: 0; margin: 8px 0; max-height: 192px; overflow: auto; }
.chain li { display: flex; align-items: center; gap: 4px; padding: 3px 4px; border: 1px solid transparent; border-radius: 4px; }
.chain li.current { background: var(--bar); }
.chain li.before { border-top-color: var(--accent); }
.chain li.after { border-bottom-color: var(--accent); }
.grip { cursor: grab; padding: 4px; opacity: .7; }
.effect-name { flex: 1; text-align: left; overflow-wrap: anywhere; min-width: 0; background: transparent; border-color: transparent; }
.empty { padding: 10px 8px; }
.editor fieldset { border: none; padding: 4px 0 0; margin: 0; min-width: 0; }
.editor fieldset:disabled .eq { opacity: .55; pointer-events: none; }
.activity { display: block; margin-top: 8px; color: var(--accent); font-variant-numeric: tabular-nums; }
.parameter { display: grid; grid-template-columns: minmax(78px, 1fr) minmax(40px, 1fr) 91px; align-items: center; gap: 6px; min-height: 31px; }
.parameter select { grid-column: 2 / -1; }
.parameter > input { width: 100%; margin: 0; }
.numeric { display: flex; align-items: center; gap: 4px; }
.numeric input { min-width: 0; width: 100%; text-align: end; padding: 4px 3px; font-variant-numeric: tabular-nums; }
.numeric span { font-size: 11px; min-width: 22px; }
.eq { margin: 6px 0; }
.eq svg { display: block; width: 100%; height: 124px; background: var(--panel); border: 1px solid var(--bar); border-radius: 4px; }
.eq path { stroke: var(--bar); }
.eq path.zero { stroke: var(--text); opacity: .38; }
.eq polyline { fill: none; stroke: var(--accent); stroke-width: 1.5; }
.eq circle { fill: var(--accent); stroke: var(--background); stroke-width: 1; touch-action: none; cursor: grab; }
.eq circle.off { fill: var(--panel); stroke: var(--text); opacity: .65; }
.eq circle.active { stroke: var(--text); opacity: 1; }
.axis { display: flex; justify-content: space-between; font-size: 10px; margin-top: 2px; }
.bands { flex-wrap: wrap; gap: 3px; margin: 7px 0; }
.bands button { padding: 4px; font-size: 11px; }
.presets { margin-top: 8px; }
.presets > select { width: 100%; margin-top: 8px; }
@media (prefers-reduced-motion: reduce) {
  .meter meter::-webkit-meter-optimum-value { transition: none; }
}
@media (max-width: 740px) {
  .fx-panel { flex-basis: min(330px, 72vw); padding: 8px; }
}
</style>
