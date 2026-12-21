import registry from "./effects.registry.json";
import type { MessageKey } from "./i18n";

export interface EffectParameter {
  id: string;
  label: MessageKey;
  min: number;
  max: number;
  initial: number;
  step: number;
  unit: string;
  log?: boolean;
  choices?: MessageKey[];
  group?: MessageKey;
}

export interface EffectDefinition {
  id: string;
  version: number;
  label: MessageKey;
  description: MessageKey;
  category: MessageKey;
  params: EffectParameter[];
}

export interface EffectInstance {
  id: string;
  type: string;
  version: number;
  enabled: boolean;
  parameters: Record<string, unknown>;
}

export interface EffectChain {
  version: number;
  bypass: boolean;
  chain: EffectInstance[];
}

export interface EffectPreset {
  id: string;
  name: string;
  effects: EffectChain;
}

export const effectsRegistry = registry as EffectDefinition[];
export const MAX_EFFECTS = 32;

export function definition(effect: Pick<EffectInstance, "type" | "version">) {
  return effectsRegistry.find((item) => item.id === effect.type && item.version === effect.version);
}

export function newEffect(type: string, parameters: Record<string, number> = {}): EffectInstance {
  const spec = effectsRegistry.find((item) => item.id === type);
  if (!spec) throw new Error(`Unknown effect type ${type}`);
  return {
    id: crypto.randomUUID(),
    type,
    version: spec.version,
    enabled: true,
    parameters: Object.fromEntries(spec.params.map((p) => [p.id, clampParameter(p, parameters[p.id])])),
  };
}

export function emptyChain(): EffectChain {
  return { version: 1, bypass: false, chain: [] };
}

export function clampParameter(param: EffectParameter, value: unknown): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return param.initial;
  const bounded = Math.max(param.min, Math.min(param.max, value));
  return param.choices ? Math.round(bounded) : bounded;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** Versioned unknown effects and fields round-trip as ordinary JSON data. */
export function parseEffects(value: unknown): EffectChain | undefined {
  if (!isRecord(value) || typeof value.version !== "number" || !Number.isSafeInteger(value.version) ||
      value.version < 1 || value.version > 0xffffffff) return undefined;
  if (value.version !== 1) return value as unknown as EffectChain;
  if (!Array.isArray(value.chain)) return undefined;
  const ids = new Set<string>();
  const chain = value.chain.flatMap((effect: unknown): EffectInstance[] => {
    if (!isRecord(effect) || typeof effect.type !== "string" ||
        typeof effect.version !== "number" || !Number.isSafeInteger(effect.version) ||
        effect.version < 1 || effect.version > 0xffffffff) return [];
    let id = typeof effect.id === "string" && effect.id && effect.id.length <= 50 ? effect.id : crypto.randomUUID();
    if (ids.has(id)) id = crypto.randomUUID();
    ids.add(id);
    const parameters = isRecord(effect.parameters) ? { ...effect.parameters } : {};
    const instance = { ...effect, id, type: effect.type, version: effect.version, enabled: effect.enabled !== false, parameters };
    for (const param of definition(instance)?.params ?? []) {
      parameters[param.id] = clampParameter(param, parameters[param.id]);
    }
    return [instance];
  });
  return { ...value, version: 1, bypass: value.bypass === true, chain };
}

export function parseEffectPresets(value: unknown): EffectPreset[] | undefined {
  if (!Array.isArray(value)) return undefined;
  return value.flatMap((preset: unknown): EffectPreset[] => {
    if (!isRecord(preset) || typeof preset.id !== "string" || typeof preset.name !== "string") return [];
    const effects = parseEffects(preset.effects);
    return effects ? [{ ...preset, id: preset.id, name: preset.name, effects }] : [];
  });
}

export function renderableChain(effects?: EffectChain): EffectChain | undefined {
  if (!effects || effects.version !== 1) return undefined;
  const chain = effects.chain.filter((effect) => definition(effect));
  return chain.length ? { version: 1, bypass: effects.bypass, chain } : undefined;
}

export function hasActiveEffects(effects?: EffectChain) {
  return effects?.version === 1 && !effects.bypass && effects.chain.some((effect) => effect.enabled && definition(effect));
}

export const chainPresets = [
  {
    id: "distant-corridor", name: "fxDistant",
    build: () => ({
      ...emptyChain(), chain: [
        newEffect("eq", { lp_on: 1, lp_hz: 4200, lp_q: 0.71 }),
        newEffect("delay", { time_ms: 108, feedback: 25, mix: 18, high_hz: 4000 }),
        newEffect("reverb", { mode: 1, decay: 2.6, predelay_ms: 12, mix: 24 }),
      ],
    }),
  },
  { id: "master-safety", name: "fxMasterSafety", build: () => ({ ...emptyChain(), chain: [newEffect("limiter")] }) },
] satisfies {id: string; name: MessageKey; build: () => EffectChain}[];

export const effectPresets: Record<string, { name: MessageKey; parameters: Record<string, number> }[]> = {
  eq: [
    { name: "warm", parameters: { bell2_hz: 220, bell2_db: 3 } },
    { name: "eqClear", parameters: { bell2_hz: 3200, bell2_db: 3 } },
    { name: "fxVocalCleanup", parameters: { hp_on: 1, hp_hz: 80, hp_q: 0.71, bell1_hz: 280, bell1_db: -2 } },
  ],
  compressor: [{ name: "fxVocalLevel", parameters: { threshold_db: -20, ratio: 2.5, attack_ms: 12, release_ms: 130 } }],
  limiter: [{ name: "fxMasterSafety", parameters: { ceiling_db: -1 } }],
  gate: [{ name: "fxGentleGate", parameters: { threshold_db: -42, range_db: 18, hold_ms: 80 } }],
  reverb: [
    { name: "fxRoom", parameters: { decay: 0.75, predelay_ms: 8, size: 36, mix: 12 } },
    { name: "fxHall", parameters: { mode: 1, decay: 2.6, size: 64, mix: 19 } },
    { name: "fxPlate", parameters: { mode: 2, decay: 1.6, predelay_ms: 12, mix: 14 } },
  ],
  delay: [
    { name: "fxSlapback", parameters: { time_ms: 95, feedback: 12, mix: 19 } },
    { name: "fxPingPong", parameters: { mode: 1, sync: 4, feedback: 30, mix: 23 } },
  ],
};

export interface MeterFrame {
  input: number;
  output: number;
  effect: { reductionDb: number; gateOpen: boolean | null };
}

export interface MeterTimeline {
  intervalSec: number;
  frames: MeterFrame[];
  trackMeters?: Record<string, [number, number][]>;
  masterStereo?: [number, number][];
}
