// Central keyboard shortcut table. Supports user overrides persisted in settings.shortcuts.

export const SHORTCUTS = {
  newProject: "Ctrl+N",
  openProject: "Ctrl+O",
  save: "Ctrl+S",
  saveAs: "Ctrl+Shift+S",
  undo: "Ctrl+Z",
  redo: "Ctrl+Y",
  cut: "Ctrl+X",
  copy: "Ctrl+C",
  paste: "Ctrl+V",
  duplicate: "Ctrl+D",
  delete: "Delete",
  selectAll: "Ctrl+A",
  playPause: "Space",
  escape: "Escape",
} as const;

export type ActionId = keyof typeof SHORTCUTS;

/** Shortcuts that also work while a text field has focus. Editing shortcuts stay native inside text fields. */
const WORKS_IN_TEXT_FIELDS: ActionId[] = ["newProject", "openProject", "save", "saveAs", "escape"];

let activeOverrides: Record<string, string> = {};

export function setShortcutOverrides(overrides?: Record<string, string>) {
  activeOverrides = overrides ? { ...overrides } : {};
}

export function getShortcut(id: ActionId, overrides?: Record<string, string>): string {
  const map = overrides ?? activeOverrides;
  const custom = map[id]?.trim();
  return custom ? custom : SHORTCUTS[id];
}

export function getAllShortcuts(overrides?: Record<string, string>): Record<ActionId, string> {
  const result = {} as Record<ActionId, string>;
  for (const id of Object.keys(SHORTCUTS) as ActionId[]) {
    result[id] = getShortcut(id, overrides);
  }
  return result;
}

export function findShortcutConflicts(overrides?: Record<string, string>): Record<string, ActionId[]> {
  const byCombo = new Map<string, ActionId[]>();
  for (const id of Object.keys(SHORTCUTS) as ActionId[]) {
    const combo = getShortcut(id, overrides).toLowerCase();
    const list = byCombo.get(combo) ?? [];
    list.push(id);
    byCombo.set(combo, list);
  }
  const conflicts: Record<string, ActionId[]> = {};
  for (const [combo, ids] of byCombo.entries()) {
    if (ids.length > 1) conflicts[combo] = ids;
  }
  return conflicts;
}

export function eventToCombo(event: KeyboardEvent): string | null {
  const key = event.key;
  if (["Control", "Shift", "Alt", "Meta"].includes(key)) return null;
  const parts: string[] = [];
  if (event.ctrlKey || event.metaKey) parts.push("Ctrl");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  if (key === " ") parts.push("Space");
  else if (key.length === 1) parts.push(key.toUpperCase());
  else parts.push(key);
  return parts.join("+");
}

export function isTextInput(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  if (target instanceof HTMLTextAreaElement) return true;
  if (target instanceof HTMLInputElement) {
    return !["range", "color", "checkbox", "radio", "button"].includes(target.type);
  }
  return false;
}

function matches(event: KeyboardEvent, combo: string): boolean {
  const parts = combo.split("+");
  const key = parts[parts.length - 1];
  const wantsCtrl = parts.includes("Ctrl");
  const wantsShift = parts.includes("Shift");
  const wantsAlt = parts.includes("Alt");
  if ((event.ctrlKey || event.metaKey) !== wantsCtrl || event.shiftKey !== wantsShift || event.altKey !== wantsAlt) {
    return false;
  }
  if (key === "Space") return event.key === " ";
  return event.key.toLowerCase() === key.toLowerCase();
}

/** Calls `run` for the first shortcut that matches the event. Returns true if one matched. */
export function dispatchShortcut(
  event: KeyboardEvent,
  run: (id: ActionId) => void,
  overrides?: Record<string, string>,
): boolean {
  const inText = isTextInput(event.target);
  for (const id of Object.keys(SHORTCUTS) as ActionId[]) {
    if (!matches(event, getShortcut(id, overrides))) continue;
    if (inText && !WORKS_IN_TEXT_FIELDS.includes(id)) return false;
    event.preventDefault();
    run(id);
    return true;
  }
  return false;
}
