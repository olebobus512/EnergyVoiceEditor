<script setup lang="ts">
import { ref } from "vue";

const props = defineProps<{ direction: "x" | "y" }>();
const emit = defineEmits<{ move: [delta: number]; end: [] }>();

const dragging = ref(false);
let last = 0;

function down(event: PointerEvent) {
  dragging.value = true;
  last = props.direction === "x" ? event.clientX : event.clientY;
  (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
}

function move(event: PointerEvent) {
  if (!dragging.value) return;
  const current = props.direction === "x" ? event.clientX : event.clientY;
  const delta = current - last;
  last = current;
  if (delta !== 0) emit("move", delta);
}

function up() {
  if (!dragging.value) return;
  dragging.value = false;
  emit("end");
}
</script>

<template>
  <div
    class="splitter"
    :class="[direction === 'x' ? 'vertical' : 'horizontal', { active: dragging }]"
    role="separator"
    @pointerdown.prevent="down"
    @pointermove="move"
    @pointerup="up"
    @pointercancel="up"
  ></div>
</template>

<style scoped>
.splitter {
  flex: none;
  position: relative;
  background: transparent;
  touch-action: none;
  transition: background-color 0.14s ease;
}

.splitter::after {
  content: "";
  position: absolute;
  border-radius: var(--m3-radius-pill);
  background: transparent;
  transition: background-color 0.14s ease;
}

.splitter.vertical {
  width: 6px;
  cursor: col-resize;
}

.splitter.vertical::after {
  top: 25%;
  bottom: 25%;
  left: 2px;
  width: 2px;
}

.splitter.horizontal {
  height: 6px;
  cursor: row-resize;
}

.splitter.horizontal::after {
  left: 35%;
  right: 35%;
  top: 2px;
  height: 2px;
}

.splitter:hover::after,
.splitter.active::after {
  background: color-mix(in srgb, var(--accent) 65%, transparent);
}
</style>
