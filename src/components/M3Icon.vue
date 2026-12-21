<script setup lang="ts">
export type M3IconName =
  | "play"
  | "pause"
  | "stop"
  | "loop"
  | "flag"
  | "undo"
  | "redo"
  | "metronome"
  | "timer"
  | "export"
  | "mic"
  | "music"
  | "fx"
  | "close"
  | "plus"
  | "minus"
  | "quantize"
  | "select"
  | "draw"
  | "erase"
  | "midi"
  | "sliders"
  | "terminal"
  | "log"
  | "trash"
  | "copy"
  | "hide"
  | "check"
  | "chevronDown"
  | "volume"
  | "sparkles"
  | "providers"
  | "cloud"
  | "cpu"
  | "settings"
  | "refresh"
  | "download"
  | "warning"
  | "waveform"
  | "checkCircle"
  | "table"
  | "tune"
  | "reset"
  | "speakerOff"
  | "folder"
  | "palette"
  | "audioWave"
  | "shield"
  | "info"
  | "keyboard"
  | "puzzle"
  | "search"
  | "bolt"
  | "checkBadge";

withDefaults(
  defineProps<{
    name: M3IconName;
    size?: number;
  }>(),
  { size: 18 },
);
</script>

<template>
  <svg
    class="m3-icon"
    :width="size"
    :height="size"
    viewBox="0 0 24 24"
    fill="currentColor"
    aria-hidden="true"
  >
    <path
      v-if="name === 'play'"
      d="M8 6.82v10.36c0 .79.87 1.27 1.54.84l8.14-5.18a1 1 0 0 0 0-1.69L9.54 5.98A.998.998 0 0 0 8 6.82z"
    />
    <path
      v-else-if="name === 'pause'"
      d="M8 19c1.1 0 2-.9 2-2V7c0-1.1-.9-2-2-2s-2 .9-2 2v10c0 1.1.9 2 2 2zm6-12v10c0 1.1.9 2 2 2s2-.9 2-2V7c0-1.1-.9-2-2-2s-2 .9-2 2z"
    />
    <path
      v-else-if="name === 'stop'"
      d="M8 6h8c1.1 0 2 .9 2 2v8c0 1.1-.9 2-2 2H8c-1.1 0-2-.9-2-2V8c0-1.1.9-2 2-2z"
    />
    <path
      v-else-if="name === 'loop'"
      d="M7 7h10v1.79c0 .45.54.67.85.35l2.79-2.79c.2-.2.2-.51 0-.71l-2.79-2.79a.5.5 0 0 0-.85.36V5H6c-.55 0-1 .45-1 1v4c0 .55.45 1 1 1s1-.45 1-1V7zm10 10H7v-1.79c0-.45-.54-.67-.85-.35l-2.79 2.79c-.2.2-.2.51 0 .71l2.79 2.79c.31.31.85.09.85-.36V19h11c.55 0 1-.45 1-1v-4c0-.55-.45-1-1-1s-1 .45-1 1v3z"
    />
    <path
      v-else-if="name === 'flag'"
      d="M14.4 6l-.24-1.2c-.09-.46-.5-.8-.98-.8H6c-.55 0-1 .45-1 1v15c0 .55.45 1 1 1s1-.45 1-1v-6h5.6l.24 1.2c.09.47.5.8.98.8H19c.55 0 1-.45 1-1V7c0-.55-.45-1-1-1h-4.6z"
    />
    <path
      v-else-if="name === 'undo'"
      d="M12.5 8c-2.65 0-5.05.99-6.9 2.6L3.71 8.71C3.08 8.08 2 8.52 2 9.41V15c0 .55.45 1 1 1h5.59c.89 0 1.34-1.08.71-1.71l-1.91-1.91c1.39-1.16 3.16-1.88 5.12-1.88 3.16 0 5.89 1.84 7.19 4.5.27.56.91.84 1.5.64.71-.23 1.07-1.04.75-1.72C20.23 10.42 16.65 8 12.5 8z"
    />
    <path
      v-else-if="name === 'redo'"
      d="M18.4 10.6C16.55 8.99 14.15 8 11.5 8c-4.16 0-7.74 2.42-9.45 5.93-.32.67.04 1.49.75 1.72.59.2 1.23-.08 1.5-.64C5.6 12.34 8.33 10.5 11.5 10.5c1.95 0 3.73.72 5.12 1.88l-1.91 1.91c-.63.63-.19 1.71.7 1.71H21c.55 0 1-.45 1-1V9.41c0-.89-1.08-1.34-1.71-.71l-1.89 1.9z"
    />
    <path
      v-else-if="name === 'metronome'"
      d="M14.5 3h-5L6 20c-.11.55.31 1 .87 1h10.26c.56 0 .98-.45.87-1L14.5 3zM12 14.2c-.66 0-1.2-.54-1.2-1.2 0-.54.36-1 .86-1.15l3.18-6.36a.75.75 0 1 1 1.34.67l-3.03 6.06c.03.25.05.51.05.78 0 .66-.54 1.2-1.2 1.2z"
    />
    <path
      v-else-if="name === 'timer'"
      d="M10 3h4c.55 0 1-.45 1-1s-.45-1-1-1h-4c-.55 0-1 .45-1 1s.45 1 1 1zm2 10c.55 0 1-.45 1-1V8c0-.55-.45-1-1-1s-1 .45-1 1v4c0 .55.45 1 1 1zm7.03-6.61l.75-.75c.38-.38.39-1.01 0-1.4-.39-.39-1.02-.38-1.4 0l-.75.75A8.95 8.95 0 0 0 12 3a9 9 0 1 0 9 9c0-2.12-.74-4.07-1.97-5.61zM12 19a7 7 0 1 1 0-14 7 7 0 0 1 0 14z"
    />
    <path
      v-else-if="name === 'export'"
      d="M18 15v3H6v-3c0-.55-.45-1-1-1s-1 .45-1 1v3c0 1.1.9 2 2 2h12c1.1 0 2-.9 2-2v-3c0-.55-.45-1-1-1s-1 .45-1 1zm-6-11.59L8.21 7.21a.996.996 0 1 0 1.41 1.41L11 7.24V15c0 .55.45 1 1 1s1-.45 1-1V7.24l1.38 1.38a.996.996 0 1 0 1.41-1.41L12 3.41z"
    />
    <path
      v-else-if="name === 'mic'"
      d="M12 14c1.66 0 3-1.34 3-3V5c0-1.66-1.34-3-3-3S9 3.34 9 5v6c0 1.66 1.34 3 3 3zm5.3-3c-.49 0-.9.36-.98.85C15.96 14.2 14.16 16 12 16s-3.96-1.8-4.32-4.15A.998.998 0 0 0 6.7 11c-.6 0-1.08.53-.99 1.13A6.99 6.99 0 0 0 11 17.92V20c0 .55.45 1 1 1s1-.45 1-1v-2.08a6.99 6.99 0 0 0 5.29-5.79c.09-.6-.39-1.13-.99-1.13z"
    />
    <path
      v-else-if="name === 'music'"
      d="M12 3v10.55c-.59-.34-1.27-.55-2-.55-2.21 0-4 1.79-4 4s1.79 4 4 4 4-1.79 4-4V7h3c.55 0 1-.45 1-1V4c0-.55-.45-1-1-1h-5z"
    />
    <path
      v-else-if="name === 'fx'"
      d="M4 17c-.55 0-1-.45-1-1s.45-1 1-1h2c.55 0 1 .45 1 1s-.45 1-1 1H4zm0-8c-.55 0-1-.45-1-1s.45-1 1-1h6c.55 0 1 .45 1 1s-.45 1-1 1H4zm7 9c-.55 0-1-.45-1-1v-2c0-.55.45-1 1-1s1 .45 1 1h8c.55 0 1 .45 1 1s-.45 1-1 1h-8v1c0 .55-.45 1-1 1zm5-9c-.55 0-1-.45-1-1V6c0-.55.45-1 1-1s1 .45 1 1v1h3c.55 0 1 .45 1 1s-.45 1-1 1h-3v1c0 .55-.45 1-1 1zm-8 4c-.55 0-1-.45-1-1V9.5c0-.55.45-1 1-1s1 .45 1 1V11h11c.55 0 1 .45 1 1s-.45 1-1 1H9v1c0 .55-.45 1-1 1z"
    />
    <path
      v-else-if="name === 'close'"
      d="M18.3 5.71a.996.996 0 0 0-1.41 0L12 10.59 7.11 5.7A.996.996 0 1 0 5.7 7.11L10.59 12 5.7 16.89a.996.996 0 1 0 1.41 1.41L12 13.41l4.89 4.89a.996.996 0 1 0 1.41-1.41L13.41 12l4.89-4.89c.38-.38.38-1.02 0-1.4z"
    />
    <path
      v-else-if="name === 'plus'"
      d="M18 13h-5v5c0 .55-.45 1-1 1s-1-.45-1-1v-5H6c-.55 0-1-.45-1-1s.45-1 1-1h5V6c0-.55.45-1 1-1s1 .45 1 1v5h5c.55 0 1 .45 1 1s-.45 1-1 1z"
    />
    <path
      v-else-if="name === 'minus'"
      d="M18 13H6c-.55 0-1-.45-1-1s.45-1 1-1h12c.55 0 1 .45 1 1s-.45 1-1 1z"
    />
    <path
      v-else-if="name === 'quantize'"
      d="M4 18h2V6H4v12zm5 0h2V6H9v12zm5-12v12h2V6h-2zm5 0v12h2V6h-2z"
    />
    <path
      v-else-if="name === 'select'"
      d="M7.5 4.2l11.2 8.2c.6.44.31 1.4-.44 1.4h-4.7l2.55 5.1c.25.49.05 1.09-.44 1.34-.49.25-1.09.05-1.34-.44l-2.53-5.06-3.19 2.97c-.48.45-1.28.11-1.28-.55V5c0-.66.76-1.02 1.17-.8z"
    />
    <path
      v-else-if="name === 'draw'"
      d="M3 17.46v3.04c0 .28.22.5.5.5h3.04c.13 0 .26-.05.35-.15L17.81 9.94l-3.75-3.75L3.15 17.1c-.1.1-.15.22-.15.36zM20.71 7.04a.996.996 0 0 0 0-1.41l-2.34-2.34a.996.996 0 0 0-1.41 0l-1.83 1.83 3.75 3.75 1.83-1.83z"
    />
    <path
      v-else-if="name === 'erase'"
      d="M16.24 3.56l4.95 4.94c.78.79.78 2.05 0 2.84L12 20.53a4.008 4.008 0 0 1-5.66 0L2.81 17c-.78-.79-.78-2.05 0-2.84l10.6-10.6c.79-.78 2.05-.78 2.83 0zM4.22 15.58l3.54 3.53c.78.79 2.04.79 2.83 0l3.53-3.53-4.95-4.95-4.95 4.95z"
    />
    <path
      v-else-if="name === 'midi'"
      d="M20 4H4c-1.1 0-2 .9-2 2v12c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V6c0-1.1-.9-2-2-2zm0 14h-3v-4h-1v-4h-1V6h5v12zm-7-12v4h-1v4h-1v4H9v-4H8v-4H7V6h6zm-9 0h2v4H5v4H4v4H4V6z"
    />
    <path
      v-else-if="name === 'sliders'"
      d="M3 17v2h6v-2H3zM3 5v2h10V5H3zm10 16v-2h8v-2h-8v-2h-2v6h2zM7 9v2H3v2h4v2h2V9H7zm14 4v-2H11v2h10zm-6-4h2V7h4V5h-4V3h-2v6z"
    />
    <path
      v-else-if="name === 'terminal'"
      d="M20 4H4c-1.11 0-2 .9-2 2v12c0 1.1.89 2 2 2h16c1.1 0 2-.9 2-2V6c0-1.1-.89-2-2-2zm0 14H4V8h16v10zm-9.41-5.71L7.7 9.41a.996.996 0 1 0-1.41 1.41L8.17 12.7l-1.88 1.88a.996.996 0 1 0 1.41 1.41l2.88-2.88c.4-.39.4-1.02.01-1.42zM13 15h4c.55 0 1 .45 1 1s-.45 1-1 1h-4c-.55 0-1-.45-1-1s.45-1 1-1z"
    />
    <path
      v-else-if="name === 'log'"
      d="M4 6h16c.55 0 1 .45 1 1s-.45 1-1 1H4c-.55 0-1-.45-1-1s.45-1 1-1zm0 5h16c.55 0 1 .45 1 1s-.45 1-1 1H4c-.55 0-1-.45-1-1s.45-1 1-1zm0 5h10c.55 0 1 .45 1 1s-.45 1-1 1H4c-.55 0-1-.45-1-1s.45-1 1-1z"
    />
    <path
      v-else-if="name === 'trash'"
      d="M6 19c0 1.1.9 2 2 2h8c1.1 0 2-.9 2-2V9c0-1.1-.9-2-2-2H8c-1.1 0-2 .9-2 2v10zM18 4h-2.5l-.71-.71c-.18-.18-.44-.29-.7-.29H9.91c-.26 0-.52.11-.7.29L8.5 4H6c-.55 0-1 .45-1 1s.45 1 1 1h12c.55 0 1-.45 1-1s-.45-1-1-1z"
    />
    <path
      v-else-if="name === 'copy'"
      d="M16 1H4c-1.1 0-2 .9-2 2v14h2V3h12V1zm3 4H8c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h11c1.1 0 2-.9 2-2V7c0-1.1-.9-2-2-2zm0 16H8V7h11v14z"
    />
    <path
      v-else-if="name === 'hide'"
      d="M19 13H5c-.55 0-1-.45-1-1s.45-1 1-1h14c.55 0 1 .45 1 1s-.45 1-1 1z"
    />
    <path
      v-else-if="name === 'check'"
      d="M9 16.17L4.83 12l-1.42 1.41L9 19 21 7l-1.41-1.41L9 16.17z"
    />
    <path
      v-else-if="name === 'chevronDown'"
      d="M8.12 9.29L12 13.17l3.88-3.88a.996.996 0 1 1 1.41 1.41l-4.59 4.59a.996.996 0 0 1-1.41 0L6.7 10.7a.996.996 0 0 1 0-1.41c.39-.38 1.03-.39 1.42 0z"
    />
    <path
      v-else-if="name === 'volume'"
      d="M3 10v4c0 .55.45 1 1 1h3l3.29 3.29c.63.63 1.71.18 1.71-.71V6.41c0-.89-1.08-1.34-1.71-.71L7 9H4c-.55 0-1 .45-1 1zm13.5 2c0-1.77-1.02-3.29-2.5-4.03v8.05c1.48-.73 2.5-2.25 2.5-4.02z"
    />
    <path
      v-else-if="name === 'sparkles'"
      d="M19 9l1.25-2.75L23 5l-2.75-1.25L19 1l-1.25 2.75L15 5l2.75 1.25L19 9zm-7.5.5L9 4 6.5 9.5 1 12l5.5 2.5L9 20l2.5-5.5L17 12l-5.5-2.5zM19 15l-1.25 2.75L15 19l2.75 1.25L19 23l1.25-2.75L23 19l-2.75-1.25L19 15z"
    />
    <path
      v-else-if="name === 'providers'"
      d="M19.35 10.04A7.49 7.49 0 0 0 12 4C9.11 4 6.6 5.64 5.35 8.04A5.994 5.994 0 0 0 0 14c0 3.31 2.69 6 6 6h13c2.76 0 5-2.24 5-5 0-2.64-2.05-4.78-4.65-4.96zM10 17l-3.5-3.5 1.41-1.41L10 14.17 15.18 9l1.41 1.41L10 17z"
    />
    <path
      v-else-if="name === 'cloud'"
      d="M19.35 10.04A7.49 7.49 0 0 0 12 4C9.11 4 6.6 5.64 5.35 8.04A5.994 5.994 0 0 0 0 14c0 3.31 2.69 6 6 6h13c2.76 0 5-2.24 5-5 0-2.64-2.05-4.78-4.65-4.96z"
    />
    <path
      v-else-if="name === 'cpu'"
      d="M15 9H9v6h6V9zm-2 4h-2v-2h2v2zm8-2V9h-2V7c0-1.1-.9-2-2-2h-2V3h-2v2h-2V3H9v2H7c-1.1 0-2 .9-2 2v2H3v2h2v2H3v2h2v2c0 1.1.9 2 2 2h2v2h2v-2h2v2h2v-2h2c1.1 0 2-.9 2-2v-2h2v-2h-2v-2h2zm-4 6H7V7h10v10z"
    />
    <path
      v-else-if="name === 'settings'"
      d="M19.14 12.94c.04-.3.06-.61.06-.94 0-.32-.02-.64-.07-.94l2.03-1.58a.49.49 0 0 0 .12-.61l-1.92-3.32a.49.49 0 0 0-.59-.22l-2.39.96a7.02 7.02 0 0 0-1.62-.94l-.36-2.54a.484.484 0 0 0-.48-.41h-3.84a.484.484 0 0 0-.48.41l-.36 2.54c-.59.24-1.13.57-1.62.94l-2.39-.96a.49.49 0 0 0-.59.22L2.74 8.87a.48.48 0 0 0 .12.61l2.03 1.58c-.05.3-.07.62-.07.94s.02.64.07.94l-2.03 1.58a.49.49 0 0 0-.12.61l1.92 3.32c.12.22.37.29.59.22l2.39-.96c.5.38 1.03.7 1.62.94l.36 2.54c.05.24.24.41.48.41h3.84c.24 0 .44-.17.48-.41l.36-2.54c.59-.24 1.13-.56 1.62-.94l2.39.96c.22.08.47 0 .59-.22l1.92-3.32a.49.49 0 0 0-.12-.61l-2.01-1.58zM12 15.6A3.6 3.6 0 1 1 12 8.4a3.6 3.6 0 0 1 0 7.2z"
    />
    <path
      v-else-if="name === 'refresh'"
      d="M17.65 6.35A7.958 7.958 0 0 0 12 4c-4.42 0-7.99 3.58-7.99 8s3.57 8 7.99 8c3.73 0 6.84-2.55 7.73-6h-2.08A5.99 5.99 0 0 1 12 18c-3.31 0-6-2.69-6-6s2.69-6 6-6c1.66 0 3.14.69 4.22 1.78L13 11h7V4l-2.35 2.35z"
    />
    <path
      v-else-if="name === 'download'"
      d="M19 9h-4V3H9v6H5l7 7 7-7zM5 18v2h14v-2H5z"
    />
    <path
      v-else-if="name === 'warning'"
      d="M1 21h22L12 2 1 21zm12-3h-2v-2h2v2zm0-4h-2v-4h2v4z"
    />
    <path
      v-else-if="name === 'waveform'"
      d="M7 18h2V6H7v12zm4 4h2V2h-2v20zm-8-8h2v-4H3v4zm12 4h2V6h-2v12zm4-8v4h2v-4h-2z"
    />
    <path
      v-else-if="name === 'checkCircle'"
      d="M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm-2 15l-5-5 1.41-1.41L10 14.17l7.59-7.59L19 8l-9 9z"
    />
    <path
      v-else-if="name === 'table'"
      d="M3 5v14c0 1.1.9 2 2 2h14c1.1 0 2-.9 2-2V5c0-1.1-.9-2-2-2H5c-1.1 0-2 .9-2 2zm8 14H5v-4h6v4zm0-6H5V9h6v4zm8 6h-6v-4h6v4zm0-6h-6V9h6v4zm0-6H5V5h14v2z"
    />
    <path
      v-else-if="name === 'tune'"
      d="M3 17v2h6v-2H3zM3 5v2h10V5H3zm10 16v-2h8v-2h-8v-2h-2v6h2zM7 9v2H3v2h4v2h2V9H7zm14 4v-2H11v2h10zm-6-4h2V7h4V5h-4V3h-2v6z"
    />
    <path
      v-else-if="name === 'reset'"
      d="M12 5V1L7 6l5 5V7c3.31 0 6 2.69 6 6s-2.69 6-6 6-6-2.69-6-6H4c0 4.42 3.58 8 8 8s8-3.58 8-8-3.58-8-8-8z"
    />
    <path
      v-else-if="name === 'speakerOff'"
      d="M16.5 12c0-1.77-1.02-3.29-2.5-4.03v2.21l2.45 2.45c.03-.2.05-.41.05-.63zm2.5 0c0 .94-.2 1.82-.54 2.64l1.51 1.51A8.796 8.796 0 0 0 21 12c0-4.28-2.99-7.86-7-8.77v2.06c2.89.86 5 3.54 5 6.71zM4.27 3L3 4.27 7.73 9H3v6h4l5 5v-6.73l4.25 4.25c-.67.52-1.42.93-2.25 1.18v2.06a8.99 8.99 0 0 0 3.69-1.81L19.73 21 21 19.73l-9-9L4.27 3zM12 4L9.91 6.09 12 8.18V4z"
    />
    <path
      v-else-if="name === 'folder'"
      d="M10 4H4c-1.1 0-1.99.9-1.99 2L2 18c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V8c0-1.1-.9-2-2-2h-8l-2-2z"
    />
    <path
      v-else-if="name === 'palette'"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      stroke-linejoin="round"
      d="M12 3a9 9 0 1 0 0 18h1.5a2 2 0 0 0 1.5-3.3 1.8 1.8 0 0 1 1.4-3H18a3 3 0 0 0 3-3A9 9 0 0 0 12 3zM7.5 11h.01M9.5 7.5h.01M14.5 7.5h.01M16.5 11h.01"
    />
    <path
      v-else-if="name === 'audioWave'"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      d="M4 10v4M8 7v10M12 4v16M16 8v8M20 10v4"
    />
    <path
      v-else-if="name === 'shield'"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linejoin="round"
      d="M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6l8-3z"
    />
    <path
      v-else-if="name === 'info'"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      d="M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 11v5M12 8h.01"
    />
    <path
      v-else-if="name === 'keyboard'"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linejoin="round"
      stroke-linecap="round"
      d="M3 6h18v12H3zM7 10h.01M11 10h.01M15 10h.01M17 10h.01M7 14h10"
    />
    <path
      v-else-if="name === 'puzzle'"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linejoin="round"
      d="M10 4h4v3a2 2 0 1 0 4 0V4h2v6h-2a2 2 0 1 0 0 4h2v6h-6v-2a2 2 0 1 0-4 0v2H4v-6h2a2 2 0 1 0 0-4H4V4h6z"
    />
    <path
      v-else-if="name === 'search'"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      d="M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4"
    />
    <path
      v-else-if="name === 'bolt'"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linejoin="round"
      d="M13 2L4 14h7l-1 8 10-12h-7l0-8z"
    />
    <path
      v-else-if="name === 'checkBadge'"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      stroke-linejoin="round"
      d="M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM8.5 12.5l2.5 2.5 4.5-5"
    />
  </svg>
</template>

<style scoped>
.m3-icon {
  display: block;
  flex: none;
  pointer-events: none;
}
</style>
