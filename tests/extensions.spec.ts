import { test, expect } from "@playwright/test";
import { readFileSync } from "node:fs";
test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    let next = 1;
    const colors = { background: "#101010", panel: "#181818", bar: "#252525", barText: "#EEEEEE", button: "#292929", buttonText: "#EEEEEE", text: "#EEEEEE", accent: "#F2CD65" };
    const plugins: unknown[] = [];
    (window as any).__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
      transformCallback: () => next++, unregisterCallback: () => {},
      invoke: async (command: string, args?: unknown) => {
        if (command === "get_settings") return { language: "en", theme: { preset: "concept", colors }, workspace: { trackPanel:true, pianoRoll:true, terminal:true, pxPerSec:60, trackPanelWidth:300, bottomHeight:420, terminalWidth:511 }, recentProjects:[] };
        if (command === "save_settings") return (args as any).settings;
        if (command === "plugin:dialog|save") return "C:/roundtrip.eveproj";
        if (command === "save_project_file") { (window as any).__savedProject = (args as any).content; return; }
        if (command === "open_project_file") return (window as any).__savedProject;
        if (command === "get_app_info") return { version:"test", engineRunning:false };
        if (command === "load_autosave" || command === "clear_autosave") return null;
        if (command === "list_audio_devices" || command === "plugin_list") return [];
        if (command === "list_audio_environment") return { backend: "WASAPI", outputDevices: [{ name: "Speakers (Realtek)", isDefault: true, sampleRates: [44100, 48000], channels: [2] }], inputDevices: [{ name: "Microphone (USB)", isDefault: true, sampleRates: [48000], channels: [1] }] };
        if (command === "test_audio_output") return "OK (48000 Hz)";
        if (command === "get_voice_engines_status") return [
          { id: "sapi", name: "Windows SAPI", kind: "local", category: "speech", status: "ready", detail: "Available (starts on demand)", voicesCount: null, path: null },
          { id: "piper", name: "Piper ONNX", kind: "local", category: "speech", status: "missing_dependency", detail: "PIPER_RUNTIME_MISSING: install piper-tts in the speech worker's Python environment", voicesCount: 0, path: "C:/voices" },
          { id: "diffsinger", name: "DiffSinger ONNX (Qixuan 2.7)", kind: "local", category: "singing", status: "ready", detail: "Verified model & venv ready", voicesCount: 1, path: "C:/singing" },
          { id: "elevenlabs", name: "ElevenLabs Cloud TTS (BYOK)", kind: "cloud", category: "speech", status: "not_configured", detail: "Optional API key not configured", voicesCount: null, path: null },
        ];
        if (command === "singing_onnx_providers") return ["CPUExecutionProvider"];
        if (command === "get_storage_stats") return { rendersCacheBytes: 1024, singingCacheBytes: 2048, speechGeneratedBytes: 4096, elevenlabsCacheBytes: 0, autosaveBytes: 512, totalCacheBytes: 7680, configDir: "C:/cfg", dataDir: "C:/data", voicesDir: "C:/voices", voicebanksDir: "C:/vb", cpuCores: 8, memoryRssMb: 64.2 };
        if (command === "clear_app_caches") return { removedFiles: 3, freedBytes: 3072 };
        if (command === "elevenlabs_has_api_key") return false;
        if (command === "check_for_updates") return { currentVersion: "0.1.0", latestVersion: "0.1.0", updateAvailable: false, releaseUrl: "https://github.com/olebobus512/EnergyVoiceEditor/releases", message: "You are up to date (v0.1.0)." };
        if (command === "check_ffmpeg_available") return false;
        if (command === "list_voices") return [{id:"sapi:test",name:"Test speech voice",engine:"sapi",languages:["en-US"],supportsPitch:true}];
        if (command === "synthesize") return {path:"C:/generated/test.wav",durationSec:1.5,sampleRate:22050};
        if (command === "fx_eq_response") return Array.from({ length: 161 }, () => 0);
        if (command === "preview_note") { (window as any).__previewNote = args; return [0, 0]; }
        if (command === "render_mix") {
          const state = window as any;
          (state.__renders ??= []).push((args as any).request);
          return { path: "C:/generated/renders/render-1-1.wav", durationSec: 4 };
        }
        if (command === "read_mix_preview") {
          const wav = new Uint8Array(44 + 64000);
          const view = new DataView(wav.buffer);
          const text = (offset: number, label: string) => wav.set(new TextEncoder().encode(label), offset);
          text(0, "RIFF");
          view.setUint32(4, wav.length - 8, true);
          text(8, "WAVEfmt ");
          view.setUint32(16, 16, true);
          view.setUint16(20, 1, true);
          view.setUint16(22, 1, true);
          view.setUint32(24, 8000, true);
          view.setUint32(28, 16000, true);
          view.setUint16(32, 2, true);
          view.setUint16(34, 16, true);
          text(36, "data");
          view.setUint32(40, wav.length - 44, true);
          return wav.buffer;
        }
        if (command === "singing_status" || command === "singing_install" || command === "singing_update") {
          if (command === "singing_install" || command === "singing_update") (window as any).__missingSinger = false;
          return {root:"C:/singing",ready:!(window as any).__missingSinger,backend:"Qixuan 2.7 / DiffSinger ONNX",provider:"CPU",sampleRate:44100};
        }
        if (command === "singing_uninstall") {
          (window as any).__missingSinger = true;
          return {root:"C:/singing",ready:false,backend:"Qixuan 2.7 / DiffSinger ONNX",provider:"CPU",sampleRate:44100};
        }
        if (command === "singing_list_models") return [{id:"diffsinger:qixuan-2.7",name:"Qixuan 2.7",engine:"DiffSinger ONNX",providerId:"local-singing",languages:["en"],sizeBytes:473468237,installed:!(window as any).__missingSinger,status:(window as any).__missingSinger ? "missing" : "ready",license:"Qixuan Terms · OpenVPI CC BY-NC-SA 4.0",licenseUrl:"https://github.com/yqzhishen/qixuan-diffsinger",vocoderLicenseUrl:"https://openvpi.github.io/vocoders/",sampleRate:44100,root:"C:/singing",supportedParameters:[{id:"pitch",min:-12,max:12,defaultValue:0,step:0.5,unit:"st"},{id:"vibrato",min:0,max:1,defaultValue:0,step:0.01,unit:"%"},{id:"breathiness",min:-1,max:1,defaultValue:0,step:0.02,unit:"%"},{id:"energy",min:-1,max:1,defaultValue:0,step:0.02,unit:"%"},{id:"gender",min:-1,max:1,defaultValue:0,step:0.02,unit:"%"},{id:"phonemeTiming",min:0.5,max:2,defaultValue:1,step:0.02,unit:"×"}],unsupportedReason:null}];
        if (command === "singing_diagnose") return {python312Found:true,python312Version:"Python 3.12.8",venvExists:true,packages:{onnxruntime:"1.20.1",numpy:"2.1.0",PyYAML:"6.0.2"},assetsTotal:17,assetsPresent:17,missingAssets:[],cacheFiles:2,cacheBytes:524288,root:"C:/singing",issues:[]};
        if (command === "singing_clear_cache") return {removedFiles:2,freedBytes:524288};
        if (command === "singing_check_lyrics") return ((args as {words:string[]})?.words ?? []).map(w => w.trim() === "-" ? {word:w,known:true,phonemes:["—"],kind:"melisma"} : {word:w,known:w.toLowerCase() !== "govno",phonemes:w.toLowerCase() === "govno" ? [] : ["en/aa"],kind:w.toLowerCase() === "govno" ? "unknown" : "word"});
        if (command === "audio_waveform") return {durationSec:4.19,peaks:Array.from({length:120}, (_, i) => [-(0.2 + Math.abs(Math.sin(i * 0.27)) * 0.65), 0.2 + Math.abs(Math.sin(i * 0.27)) * 0.65])};
        if (command === "list_voice_providers") return [
          {id:"local-speech",name:"Local Speech (SAPI / Piper)",kind:"local",capabilities:["textToSpeech"],available:true,requiresApiKey:false,configured:true,statusMessage:"Ready (starts on demand)"},
          {id:"local-singing",name:"Local Singing (DiffSinger ONNX)",kind:"local",capabilities:["singingSynthesis"],available:!(window as any).__missingSinger,requiresApiKey:false,configured:!(window as any).__missingSinger,statusMessage:"Model verified"},
          {id:"elevenlabs",name:"ElevenLabs (Cloud TTS · BYOK)",kind:"cloud",capabilities:["textToSpeech"],available:true,requiresApiKey:true,configured:false,statusMessage:"API key not configured (optional)"}
        ];
        if (command === "singing_render") {
          (window as any).__singingRequest = args;
          if ((args as {score:{notes:{lyric:string}[]}}).score.notes.some(note => note.lyric === "Govno"))
            throw "UNKNOWN_WORD: 'Govno'. Use explicit phonemes, e.g. [hh eh l ow].";
          if ((window as any).__delaySinging) return new Promise((_, reject) => { (window as any).__cancelSinging = reject; });
          return {path:"C:/generated/singing/test.wav",durationSec:4.19,sampleRate:44100,elapsedSec:24,cacheHit:false,attribution:"AI-generated singing: Qixuan / DiffSinger",phonemes:[{phoneme:"en/iy",startSec:0,durationSec:1}]};
        }
        if (command === "singing_cancel") { (window as any).__cancelSinging?.("CANCELLED"); return null; }
        if (command === "list_instruments") return structuredClone(plugins);
        if (command === "install_instrument") { plugins.push({ id:"test-bell", name:"Test Bell", version:1 }); return plugins[0]; }
        if (command === "plugin:dialog|open") return "C:/example.py";
        if (command === "run_python_preset") return { name:"Test arpeggio", tempo:120, notes:[{ midi:60,start:0,duration:1,lyric:"la" }] };
        if (command === "voice_catalog") return [{id:"test",name:"Test Voice",language:"en-US",bytes:114199011,modelCard:"https://example.com",datasetLicense:"Test license",installed:false}];
        if (command === "plugin:window|inner_size") return {width:1600,height:900};
        if (command === "plugin:event|listen") return next++;
        return null;
      }
    };
    (window as any).__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
  });
  await page.goto("/");
});
async function settingsItem(page: any, label: string) {
  await page.getByRole("button", {name:"Settings", exact:true}).click();
  await page.getByText(label, {exact:true}).click();
}

test("legacy note velocity survives edit, undo, export and reopening", async ({ page }) => {
  const original = readFileSync("tests/fixtures/legacy-velocity.eveproj", "utf8");
  await page.evaluate(text => { (window as any).__savedProject = text; }, original);
  await page.keyboard.press("Control+o");
  const note = page.locator(".note-rect");
  await note.click();
  const field = page.getByRole("spinbutton", { name: "Note velocity" });
  await expect(field).toHaveValue("127");
  expect(await page.evaluate(() => (window as any).__savedProject)).toBe(original);
  await field.fill("48");
  await field.press("Enter");
  await expect.poll(() => page.evaluate(() => (window as any).__previewNote)).toMatchObject({
    instrument: "piano", midi: 69, sampleRate: 44100, velocity: 48 / 127,
  });
  await page.keyboard.press("Control+z");
  await expect(field).toHaveValue("127");
  await page.keyboard.press("Control+y");
  await expect(field).toHaveValue("48");
  await page.getByRole("button", { name: "Export", exact: true }).click();
  await expect.poll(() => page.evaluate(() => (window as any).__renders?.at(-1)?.tracks[0].notes[0].velocity)).toBe(48 / 127);
  await page.keyboard.press("Control+s");
  const saved = await page.evaluate(() => JSON.parse((window as any).__savedProject));
  expect(saved).toMatchObject({ version: 3, sampleRate: 44100 });
  expect(saved.tracks[0].clips[0].notes[0]).toMatchObject({ id: "a4", lyric: "la", velocity: 48 / 127 });
  await page.keyboard.press("Control+o");
  await note.click();
  await expect(field).toHaveValue("48");
  await page.screenshot({path: "test-results/velocity-after.png"});
});
test("instrument installation appears in piano-roll selector", async ({page}) => {
  await settingsItem(page,"Extensions");
  await page.getByRole("button",{name:"Install instrument…"}).click();
  await expect(page.getByText("Instrument installed.")).toBeVisible();
  await page.getByRole("dialog").getByRole("button",{name:"Close",exact:true}).click();
  await expect(page.locator('.roll-toolbar select').first()).toContainText("Test Bell");
  await page.locator('.roll-toolbar select').first().selectOption("plugin:test-bell");
  await expect(page.locator('.roll-toolbar select').first()).toHaveValue("plugin:test-bell");
});
test("Python preset requires trust, previews, applies and can be undone", async ({page}) => {
  await settingsItem(page,"Extensions");
  const run = page.getByRole("button",{name:"Run script",exact:true});
  await expect(run).toBeDisabled();
  await page.getByRole("button",{name:"Choose .py…"}).click();
  await expect(run).toBeDisabled();
  await page.getByRole("checkbox").check(); await run.click();
  await expect(page.getByText("1 notes ready to add as a new clip.")).toBeVisible();
  await page.getByRole("button",{name:"Apply · undoable"}).click();
  await page.getByRole("dialog").getByRole("button",{name:"Close",exact:true}).click();
  await expect(page.locator('.note-rect')).toHaveCount(1);
  await page.keyboard.press("Control+z");
  await expect(page.locator('.note-rect')).toHaveCount(0);
});
test("voice catalogue explains runtime and local import", async ({page}) => {
  await settingsItem(page,"Voice catalogue");
  await expect(page.getByRole("heading",{name:"Voice catalogue"})).toBeVisible();
  await expect(page.getByText("Test speech voice")).toBeVisible();
  await page.getByRole("button",{name:"Catalogue",exact:true}).click();
  await page.locator("summary").filter({hasText:"Piper"}).click();
  await expect(page.getByText("python -m pip install piper-tts")).toBeVisible();
  await page.getByRole("button",{name:"Import",exact:true}).click();
  await expect(page.getByRole("button",{name:"Import .onnx…"})).toBeEnabled();
  await page.screenshot({path:"test-results/voice-catalog.png"});
});

test("simple settings keep color controls optional", async ({page}) => {
  await settingsItem(page, "Preferences");
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "Appearance", exact: true }).click();
  await expect(dialog.locator('input[type=color]').first()).toBeHidden();
  await dialog.getByText("Customize colors").click();
  await expect(dialog.locator('input[type=color]').first()).toBeVisible();
  await dialog.getByRole("button", { name: "Editor", exact: true }).click();
  await expect(dialog.getByRole("checkbox",{name:"Terminal"})).toBeVisible();
  await dialog.getByRole("checkbox",{name:"Terminal"}).uncheck();
  await dialog.getByRole("button",{name:"Save",exact:true}).click();
  await expect(dialog).toBeHidden();
  await settingsItem(page, "Preferences");
  await dialog.getByRole("button", { name: "Editor", exact: true }).click();
  await expect(dialog.getByRole("checkbox",{name:"Terminal"})).not.toBeChecked();
});

test("first use offers to install the singing voice before rendering", async ({page}) => {
  await page.evaluate(() => { (window as any).__missingSinger = true; });
  await page.getByRole("button",{name:"Singing studio",exact:true}).click();
  const render = page.getByRole("button",{name:"Render singing",exact:true});
  await expect(render).toBeDisabled();
  await page.getByRole("button",{name:"Install Qixuan",exact:true}).click();
  await expect(render).toBeEnabled();
});

test("a fifth singing note identifies missing words and dictionary errors", async ({page}) => {
  await page.getByRole("button",{name:"Singing studio",exact:true}).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button",{name:"Add note",exact:true}).click();
  const lyric = dialog.getByRole("textbox",{name:"Word 5",exact:true});
  await dialog.getByRole("button",{name:"Render singing"}).click();
  await expect(lyric).toHaveAttribute("aria-invalid","true");
  await lyric.fill("Govno");
  await dialog.getByRole("button",{name:"Render singing"}).click();
  await expect(dialog.getByText(/dictionary has no entry for “Govno”/)).toBeVisible();
  await expect(lyric).toHaveAttribute("aria-invalid","true");
  await lyric.fill("you");
  await dialog.getByRole("button",{name:"Render singing"}).click();
  await expect(dialog.getByRole("button",{name:"Add to timeline"})).toBeVisible();
});

test("the track dock persists effect order, settings, and chain bypass", async ({page}) => {
  await page.locator(".head .name").first().click();
  const openEffects = async () => {
    await page.getByRole("button",{name:"Object",exact:true}).click();
    await page.getByText("Effects",{exact:true}).click();
  };
  const panel = page.getByRole("complementary", { name: "Track effects" });
  await openEffects();
  await panel.getByRole("button", { name: "Add effect" }).click();
  await panel.getByRole("searchbox").fill("equalizer");
  await panel.getByRole("button", { name: /Parametric EQ/ }).click();
  await panel.getByRole("combobox", { name: "Effect preset" }).selectOption({ label: "Clarity" });
  await panel.getByRole("button", { name: "Add effect" }).click();
  await panel.getByRole("searchbox").fill("delay");
  await panel.getByRole("button", { name: /Delay Add timed/ }).click();
  await panel.locator(".chain li").nth(1).getByRole("button", { name: "Move effect up" }).click();
  await panel.getByRole("checkbox", { name: /Enable effect · Delay/ }).uncheck();
  await panel.getByRole("button", { name: "Bypass chain" }).click();
  await panel.getByRole("button",{name:"Close"}).click();
  await settingsItem(page,"Voice catalogue");
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("article").filter({hasText:"Test speech voice"}).getByRole("button").click();
  await dialog.getByRole("button",{name:"Close",exact:true}).click();
  await page.keyboard.press("Control+s");
  await expect.poll(() => page.evaluate(() => JSON.parse((window as any).__savedProject || "{}").tracks?.[0].voiceId)).toBe("sapi:test");
  await page.keyboard.press("Control+o");
  await page.locator(".head .name").first().click();
  await openEffects();
  await expect(panel.locator(".effect-name")).toHaveText(["Delay", "Parametric EQ"]);
  await expect(panel.getByRole("button", { name: "Bypass chain" })).toHaveAttribute("aria-pressed", "true");
  await expect(panel.getByRole("checkbox", { name: /Enable effect · Delay/ })).not.toBeChecked();
  await panel.getByRole("button", { name: "Parametric EQ", exact: true }).click();
  await expect(panel.getByRole("spinbutton",{name:"Frequency", exact: true})).toHaveValue("3200");
  await expect(panel.getByRole("spinbutton",{name:"Gain", exact: true})).toHaveValue("3");
  await panel.getByRole("button", { name: "Duplicate effect" }).click();
  await expect(panel.locator(".effect-name")).toHaveCount(3);
  await page.keyboard.press("Control+z");
  await expect(panel.locator(".effect-name")).toHaveCount(2);
});

test("legacy EQ is migrated and a user chain preset can be appended to master", async ({page}) => {
  await page.evaluate(() => {
    (window as any).__savedProject = JSON.stringify({
      version: 1, name: "Legacy session", sampleRate: 44100, tracks: [
        { id: "speech", type: "voice", name: "Narration", volume: 0.8, pan: 0, clips: [],
          eq: { version: 1, enabled: false, frequency: 220, gainDb: -3 } },
      ],
    });
  });
  await page.keyboard.press("Control+o");
  await page.getByRole("button", { name: "Track effects · Narration" }).click();
  const track = page.getByRole("complementary", { name: "Track effects" });
  await expect(track.getByRole("spinbutton", { name: "Frequency", exact: true })).toHaveValue("220");
  await expect(track.getByRole("checkbox")).not.toBeChecked();
  await track.getByText("Chain preset", { exact: true }).first().click();
  await track.getByRole("button", { name: "Save preset" }).click();
  await track.getByRole("textbox", { name: "Preset name" }).fill("Narration EQ");
  await track.getByRole("button", { name: "Save", exact: true }).click();

  await page.getByRole("button", { name: "Master effects", exact: true }).click();
  const master = page.getByRole("complementary", { name: "Master effects" });
  const presets = master.getByRole("combobox", { name: "Chain preset" });
  await expect(presets).toBeVisible();
  await presets.selectOption({ label: "Master Safety" });
  await master.getByRole("button", { name: "Replace chain" }).click();
  await presets.selectOption({ label: "Narration EQ" });
  await master.getByRole("button", { name: "Append effects" }).click();
  await expect(master.locator(".effect-name")).toHaveText(["Limiter", "Parametric EQ"]);
  await page.keyboard.press("Control+s");
  const project = await page.evaluate(() => JSON.parse((window as any).__savedProject));
  expect(project.tracks[0].eq).toBeUndefined();
  expect(project.tracks[0].effects.chain[0].id).not.toBe(project.masterEffects.chain[1].id);
});

test("preview refresh and export use the same FX graph and explicit tail setting", async ({page}) => {
  await page.evaluate(() => {
    (window as any).__savedProject = JSON.stringify({
      version: 1, name: "Test mix", sampleRate: 44100, tempo: 90, tracks: [
        { id: "voice", type: "voice", name: "Voice", volume: 1, pan: 0, clips: [{ id: "clip", name: "Audio", path: "C:/test.wav", start: 0, duration: 4 }] },
        { id: "silent", type: "audio", name: "Muted", muted: true, volume: 1, pan: 0, clips: [] },
      ],
      masterEffects: { version: 1, bypass: false, chain: [{ id: "limit", type: "limiter", enabled: true, version: 1, parameters: {} }] },
    });
  });
  await page.keyboard.press("Control+o");
  await page.getByRole("button", { name: "Track effects · Voice" }).click();
  const panel = page.getByRole("complementary", { name: "Track effects" });
  await panel.getByRole("button", { name: "Add effect" }).click();
  await panel.getByRole("button", { name: /Delay Add timed/ }).click();
  await panel.getByRole("button", { name: "Play from cursor" }).click();
  await expect(panel.getByRole("button", { name: "Refresh preview" })).toBeEnabled();
  await panel.getByRole("button", { name: "Bypass chain" }).click();
  const requests = () => page.evaluate(() => (window as any).__renders ?? []);
  await expect.poll(async () => (await requests()).at(-1)?.tracks[0].effects.bypass).toBe(true);
  await page.getByRole("button", { name: "Export", exact: true }).click();
  await page.getByRole("button", { name: "Exact project length", exact: true }).click();
  await expect.poll(async () => (await requests()).at(-1)?.includeTails).toBe(false);
  const renders = await requests();
  const [preview, exported] = renders.slice(-2);
  expect(preview.includeTails).toBe(true);
  expect(exported.tracks.map((track: any) => track.id)).toEqual(["voice"]);
  expect(exported.tracks).toEqual(preview.tracks);
  expect(exported.masterEffects).toEqual(preview.masterEffects);
  expect(exported.tempo).toBe(90);
});

test("speech generation creates an undoable WAV clip", async ({page}) => {
  await page.getByRole("button", {name:"Speech synthesis",exact:true}).click();
  await page.getByRole("textbox",{name:"Type dialogue text here..."}).fill("Hello from Energy");
  await page.getByRole("button",{name:"Generate",exact:true}).click();
  await expect(page.getByText("1.50 s")).toBeVisible();
  await page.getByRole("button",{name:"Add to timeline"}).click();
  await expect(page.getByText("Speech clip added. Undo is available.")).toBeVisible();
  await page.getByRole("dialog").getByRole("button",{name:"Close",exact:true}).click();
  await expect(page.locator('.clip').filter({hasText:"Hello from Energy"})).toHaveCount(1);
  await page.keyboard.press("Control+z");
  await expect(page.locator('.clip').filter({hasText:"Hello from Energy"})).toHaveCount(0);
});

test("transport fits the minimum supported window", async ({page}) => {
  await page.setViewportSize({width:1280,height:720});
  const exportButton = page.getByRole("button",{name:"Export",exact:true});
  const bounds = await exportButton.boundingBox();
  expect(bounds).not.toBeNull();
  expect(bounds!.x + bounds!.width).toBeLessThanOrEqual(1280);
  await expect(page.getByRole("button",{name:"Speech synthesis",exact:true})).toBeVisible();
  await settingsItem(page, "Preferences");
  await page.getByRole("dialog").getByRole("button", {name: "Русский", exact: true}).click();
  await page.getByRole("dialog").getByRole("button", {name: "Save", exact: true}).click();
  const fx = page.getByRole("button", { name: "Эффекты мастера", exact: true });
  for (const width of [1280, 1600, 1920]) {
    await page.setViewportSize({width, height: 720});
    const slider = await page.locator(".master-volume-box").boundingBox();
    const button = await fx.boundingBox();
    expect(button!.x).toBeGreaterThanOrEqual(slider!.x + slider!.width + 8);
    const exportBounds = await page.getByRole("button", {name: "Экспорт", exact: true}).boundingBox();
    expect(exportBounds!.x + exportBounds!.width).toBeLessThanOrEqual(width);
  }
  await fx.click();
  await expect(fx).toHaveAttribute("aria-expanded", "true");
  await expect(page.getByRole("complementary", { name: "Эффекты мастера" })).toBeVisible();
});

test("clips added at the same playhead stay adjacent and cannot be dragged into one another", async ({page}) => {
  for (const lyric of ["First take", "Second take"]) {
    await page.getByRole("button", {name:"Speech synthesis",exact:true}).click();
    await page.getByRole("textbox", {name:"Type dialogue text here..."}).fill(lyric);
    await page.getByRole("button", {name:"Generate",exact:true}).click();
    await page.getByRole("button", {name:"Add to timeline",exact:true}).click();
    await page.getByRole("dialog").getByRole("button", {name:"Close",exact:true}).click();
  }
  const first = page.locator(".clip").filter({hasText:"First take"});
  const second = page.locator(".clip").filter({hasText:"Second take"});
  const a = (await first.boundingBox())!;
  const b = (await second.boundingBox())!;
  expect(b.x).toBeCloseTo(a.x + a.width, 0);
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
  await page.mouse.down();
  await page.mouse.move(b.x + b.width / 2 - 20, b.y + b.height / 2, {steps:5});
  await page.mouse.up();
  expect((await second.boundingBox())!.x).toBeCloseTo(a.x + a.width, 0);
  const lanes = page.locator(".lane");
  const count = await lanes.count();
  const bottom = (await lanes.last().boundingBox())!;
  const clip = (await second.boundingBox())!;
  await page.mouse.move(clip.x + 8, clip.y + 8);
  await page.mouse.down();
  await page.mouse.move(clip.x + 8, bottom.y + bottom.height + 12, {steps:5});
  await page.mouse.up();
  await expect(lanes).toHaveCount(count + 1);
  await expect(lanes.last()).toContainText("Second take");
  await page.keyboard.press("Control+z");
  await expect(lanes).toHaveCount(count);
  await expect(second).toBeVisible();
});

test("clip follows the pointer continuously and commits to the beat at two zoom levels", async ({page}) => {
  await page.getByRole("button",{name:"Speech synthesis",exact:true}).click();
  await page.getByRole("textbox",{name:"Type dialogue text here..."}).fill("Drag me");
  await page.getByRole("button",{name:"Generate",exact:true}).click();
  await page.getByRole("button",{name:"Add to timeline"}).click();
  await page.getByRole("dialog").getByRole("button",{name:"Close"}).click();
  const clip = page.locator(".clip").filter({hasText:"Drag me"});
  for (const scale of [1, 1.25]) {
    if (scale !== 1) {
      await page.getByRole("button",{name:"View",exact:true}).click();
      await page.getByText("Zoom In",{exact:true}).click();
    }
    const initial = (await clip.boundingBox())!;
    await page.mouse.move(initial.x + 12,initial.y + 12);
    await page.mouse.down();
    await page.mouse.move(initial.x + 34,initial.y + 12);
    await expect.poll(async () => Math.round((await clip.boundingBox())!.x - initial.x)).toBe(22);
    await page.mouse.up();
    expect((await clip.boundingBox())!.x - initial.x).toBeCloseTo(30 * scale,0);
    await page.keyboard.press("Control+z");
    expect((await clip.boundingBox())!.x).toBeCloseTo(initial.x,0);
  }
});

test("singing renders a typed score and adds an undoable vocal take", async ({page}) => {
  await page.getByRole("button", {name:"Singing studio",exact:true}).click();
  await page.getByRole("button", {name:"Render singing",exact:true}).click();
  await expect(page.getByText("4.19 s of audio · rendered in 24.0 s")).toBeVisible();
  const request = await page.evaluate(() => (window as any).__singingRequest);
  expect(request.score.language).toBe("en");
  expect(request.score.notes[1].startTick).toBe(1920);
  await page.screenshot({path:"test-results/singing-studio.png"});
  await page.getByRole("button", {name:"Add to timeline",exact:true}).click();
  await page.getByRole("dialog").getByRole("button", {name:"Close",exact:true}).click();
  await expect(page.locator('.clip').filter({hasText:"we can see light"})).toHaveCount(1);
  await page.keyboard.press("Control+z");
  await expect(page.locator('.clip').filter({hasText:"we can see light"})).toHaveCount(0);
});

test("singing cancellation restores editing without adding a clip", async ({page}) => {
  await page.evaluate(() => { (window as any).__delaySinging = true; });
  await page.getByRole("button", {name:"Singing studio",exact:true}).click();
  await page.getByRole("button", {name:"Render singing",exact:true}).click();
  await expect(page.getByRole("textbox", {name:"Word 1",exact:true})).toBeDisabled();
  await page.getByRole("button", {name:"Cancel",exact:true}).click();
  await expect(page.getByText("Singing render cancelled.")).toBeVisible();
  await expect(page.getByRole("textbox", {name:"Word 1",exact:true})).toBeEnabled();
  await expect(page.getByRole("button", {name:"Add to timeline",exact:true})).toHaveCount(0);
});

test("editing lyrics invalidates the previous singing take", async ({page}) => {
  await page.getByRole("button", {name:"Singing studio",exact:true}).click();
  await page.getByRole("button", {name:"Render singing",exact:true}).click();
  await expect(page.getByRole("button", {name:"Add to timeline",exact:true})).toBeVisible();
  await page.getByRole("textbox", {name:"Word 1",exact:true}).fill("you");
  await expect(page.getByRole("button", {name:"Add to timeline",exact:true})).toHaveCount(0);
});

test("singing imports the selected note clip and Undo restores its mute state", async ({page}) => {
  await settingsItem(page,"Extensions");
  await page.getByRole("button",{name:"Choose .py…"}).click();
  await page.getByRole("checkbox").check();
  await page.getByRole("button",{name:"Run script",exact:true}).click();
  await page.getByRole("button",{name:"Apply · undoable"}).click();
  await page.getByRole("dialog").getByRole("button",{name:"Close",exact:true}).click();
  await page.locator(".note-rect").dblclick();
  await expect(page.locator(".lyric-input")).toBeFocused();
  await page.locator(".lyric-input").fill("you");
  await page.locator(".lyric-input").press("Enter");
  await page.getByRole("button",{name:"Sing these notes",exact:true}).click();
  await expect(page.getByRole("textbox",{name:"Word 1",exact:true})).toHaveValue("you");
  await page.getByRole("button",{name:"Render singing",exact:true}).click();
  await page.getByRole("button",{name:"Add to timeline",exact:true}).click();
  await page.getByRole("dialog").getByRole("button",{name:"Close",exact:true}).click();
  await expect(page.locator('.head.muted')).toHaveCount(1);
  await page.keyboard.press("Control+z");
  await expect(page.locator('.head.muted')).toHaveCount(0);
  await expect(page.locator('.note-rect')).toHaveCount(1);
});

test("providers menu button opens Providers hub and removes ElevenLabs from Settings", async ({page}) => {
  await page.getByRole("button", {name:"Settings", exact:true}).click();
  await expect(page.getByText("ElevenLabs Cloud TTS")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await page.getByRole("button", {name:"Providers", exact:true}).click();
  const dialog = page.getByRole("dialog", {name:"Voice providers"});
  await expect(dialog).toBeVisible();
  await expect(dialog.getByText("Local Singing (DiffSinger ONNX)")).toBeVisible();
  await expect(dialog.getByText("ElevenLabs (Cloud TTS · BYOK)")).toBeVisible();
  await page.screenshot({path:"test-results/providers-dialog.png"});
  await dialog.getByRole("button", {name:"Configure", exact:true}).click();
  await expect(page.getByRole("dialog", {name:"ElevenLabs Cloud TTS"})).toBeVisible();
});

test("mixer shows channel strips, FX inserts, solo/mute controls and Mono check", async ({page}) => {
  await page.getByRole("button", {name:"View", exact:true}).click();
  await page.getByText("Mixer", {exact:true}).click();
  const mixer = page.getByRole("complementary", {name:"Mixer"});
  await expect(mixer).toBeVisible();
  await mixer.getByRole("button", {name:"+ Inst", exact:true}).click();
  await expect(mixer.locator(".strip")).toHaveCount(3);
  await mixer.locator(".strip").first().getByRole("button", {name:"S", exact:true}).click();
  await expect(mixer.getByRole("button", {name:/Clear Solo/})).toBeEnabled();
  await mixer.getByRole("button", {name:"MONO", exact:true}).click();
  await expect(mixer.getByRole("button", {name:"MONO", exact:true})).toHaveAttribute("aria-pressed", "true");
  await page.screenshot({path:"test-results/mixer-panel.png"});
});

test("singing studio full-line lyrics, vocal parameters, and model manager work end-to-end", async ({page}) => {
  await page.getByRole("button", {name:"Singing studio", exact:true}).click();
  const dialog = page.getByRole("dialog", {name:"Singing studio"});
  const line = dialog.getByRole("textbox", {name:"Vocal lyrics", exact:true});
  await line.fill("hello my dear friend");
  await expect(dialog.getByRole("textbox", {name:"Word 1", exact:true})).toHaveValue("hello");
  await expect(dialog.getByRole("textbox", {name:"Word 4", exact:true})).toHaveValue("friend");
  await expect(dialog.getByText("Lyrics synced with notes")).toBeVisible();
  // Adjust real supported parameter (Vibrato) and ensure it flows into singing_render
  await dialog.getByRole("slider", {name:"Vibrato", exact:true}).fill("0.5");
  await dialog.getByRole("button", {name:"Render singing", exact:true}).click();
  await expect(dialog.getByText("4.19 s of audio · rendered in 24.0 s")).toBeVisible();
  const req = await page.evaluate(() => (window as any).__singingRequest);
  expect(req.score.parameters.vibratoDepth).toBeCloseTo(0.5, 2);
  // Switch to Models tab and verify diagnostics appear
  await dialog.getByRole("button", {name:"Models", exact:true}).click();
  await expect(dialog.getByText("Python 3.12.8")).toBeVisible();
  await expect(dialog.getByText("17 / 17")).toBeVisible();
  await page.screenshot({path:"test-results/singing-models.png"});
});

test("settings center supports AMOLED preview, cursor spotlight toggle, and Cancel rollback", async ({page}) => {
  await settingsItem(page, "Preferences");
  const dialog = page.getByRole("dialog", { name: "Settings" });
  await dialog.getByRole("button", { name: "Appearance", exact: true }).click();
  await dialog.getByRole("button", { name: "AMOLED" }).click();
  await expect.poll(() => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--background").trim())).toBe("#000000");
  await dialog.getByRole("checkbox", { name: /Cursor glass glow/ }).check();
  await expect.poll(() => page.evaluate(() => document.documentElement.dataset.spotlight)).toBe("on");
  await page.screenshot({ path: "test-results/settings-appearance.png" });
  // Cancel rolls back live preview
  await dialog.getByRole("button", { name: "Cancel", exact: true }).click();
  await expect.poll(() => page.evaluate(() => document.documentElement.dataset.spotlight)).toBe("off");
  await expect.poll(() => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--background").trim())).toBe("#101010");
});

test("settings center separates SAPI and Piper errors and tests audio output", async ({page}) => {
  await settingsItem(page, "Preferences");
  const dialog = page.getByRole("dialog", { name: "Settings" });
  await dialog.getByRole("button", { name: "Audio & MIDI", exact: true }).click();
  await expect(dialog.getByText("WASAPI")).toBeVisible();
  await dialog.getByRole("button", { name: "Test output", exact: true }).click();
  await expect(dialog.getByText("OK (48000 Hz)")).toBeVisible();
  await dialog.getByRole("button", { name: "Voice Engines", exact: true }).click();
  await expect(dialog.getByText("Windows SAPI")).toBeVisible();
  await expect(dialog.getByText(/PIPER_RUNTIME_MISSING/)).toBeVisible();
  await page.screenshot({ path: "test-results/settings-engines.png" });
});

test("settings center detects keyboard shortcut conflicts and switches Hebrew RTL", async ({page}) => {
  await settingsItem(page, "Preferences");
  const dialog = page.getByRole("dialog", { name: "Settings" });
  await dialog.getByRole("button", { name: "Keyboard Shortcuts", exact: true }).click();
  await dialog.locator(".shortcut-row").filter({ hasText: "Save" }).first().locator(".keycap-btn").click();
  await page.keyboard.press("Control+o");
  await expect(dialog.getByText(/Conflicts with:/).first()).toBeVisible();
  await dialog.getByRole("button", { name: "Reset all shortcuts", exact: true }).click();
  await expect(dialog.getByText(/Conflicts with:/)).toHaveCount(0);
  // Switch to Hebrew and verify RTL dir
  await dialog.getByRole("button", { name: "General", exact: true }).click();
  await dialog.getByRole("button", { name: "עברית", exact: true }).click();
  await expect.poll(() => page.evaluate(() => document.documentElement.dir)).toBe("rtl");
  await page.screenshot({ path: "test-results/settings-he-rtl.png" });
});
