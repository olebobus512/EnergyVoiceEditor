<script lang="ts">
import { invoke } from "@tauri-apps/api/core";

interface WaveformData { durationSec: number; peaks: [number, number][] }
const cache = new Map<string, Promise<WaveformData>>();

function loadWaveform(path: string): Promise<WaveformData> {
  let result = cache.get(path);
  if (!result) {
    result = invoke<WaveformData>("audio_waveform", { path });
    cache.set(path, result);
    result.catch(() => cache.delete(path));
    if (cache.size > 128) cache.delete(cache.keys().next().value!);
  }
  return result;
}
</script>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, shallowRef, watch } from "vue";

const props = defineProps<{ path: string; duration: number }>();
const waveform = shallowRef<WaveformData | null>(null);
const container = ref<HTMLElement | null>(null);
const pixels = ref(0);
let observer: ResizeObserver | undefined;
onMounted(() => {
  observer = new ResizeObserver(([entry]) => { pixels.value = entry.contentRect.width; });
  if (container.value) observer.observe(container.value);
});
onUnmounted(() => observer?.disconnect());
watch(() => props.path, async (path, _old, onCleanup) => {
  let active = true;
  onCleanup(() => { active = false; });
  waveform.value = null;
  try {
    const result = await loadWaveform(path);
    if (active) waveform.value = result;
  } catch {
    // Missing or unreadable files leave the clip usable without a waveform.
  }
}, { immediate: true });

const width = computed(() => Math.min(100, 100 * (waveform.value?.durationSec ?? 0) / Math.max(props.duration, 0.001)));
const bars = computed(() => {
  const peaks = waveform.value?.peaks ?? [];
  const count = Math.min(peaks.length, Math.max(1, Math.floor(pixels.value * width.value / 200)));
  return Array.from({ length: count }, (_, index) => {
    const start = Math.floor(index * peaks.length / count);
    const end = Math.floor((index + 1) * peaks.length / count);
    let low = 0, high = 0;
    for (let i = start; i < end; i++) {
      low = Math.min(low, peaks[i][0]);
      high = Math.max(high, peaks[i][1]);
    }
    return `M${index} ${50 - high * 46}V${50 - low * 46}`;
  });
});
</script>

<template>
  <div ref="container" class="waveform" aria-hidden="true">
    <svg v-if="bars.length" :style="{ width: `${width}%` }" :viewBox="`0 0 ${bars.length} 100`" preserveAspectRatio="none">
      <path :d="bars.join('')" vector-effect="non-scaling-stroke" />
    </svg>
  </div>
</template>

<style scoped>
.waveform { flex: 1; min-height: 0; width: 100%; padding: 2px 0; box-sizing: border-box; pointer-events: none; }
svg { display: block; height: 100%; overflow: hidden; }
path { fill: none; stroke: rgba(255, 255, 255, 0.88); stroke-width: 1; }
</style>
