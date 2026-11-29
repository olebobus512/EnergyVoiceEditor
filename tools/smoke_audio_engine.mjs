// Windows release integration test with a dedicated WebView2 profile.
// Usage: node tools/smoke_audio_engine.mjs <path-to-packaged-exe>
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { mkdtemp, open, readFile, rm } from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import path from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { chromium } from "@playwright/test";

const exe = path.resolve(process.argv[2] ?? "src-tauri/target/release/energyvoiceeditor.exe");
const socket = createServer();
await new Promise((resolve, reject) => socket.once("error", reject).listen(0, "127.0.0.1", resolve));
const port = socket.address().port;
await new Promise(resolve => socket.close(resolve));
const scratch = await mkdtemp(path.join(tmpdir(), "eve-audio-smoke-"));
const exported = path.join(scratch, "keys.wav");
const start = performance.now();
const app = spawn(exe, [], {
  cwd: path.dirname(exe), windowsHide: true, stdio: "ignore",
  env: { ...process.env, WEBVIEW2_USER_DATA_FOLDER: path.join(scratch, "webview"),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-address=127.0.0.1 --remote-debugging-port=${port}` },
});
let browser;
let page;
let launchError;
app.on("error", error => { launchError = error; });
try {
  for (let i = 0; i < 100 && app.exitCode === null && !launchError; ++i) {
    try { browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`, {timeout: 1000}); break; }
    catch { await delay(150); }
  }
  if (launchError) throw launchError;
  assert.ok(browser, "Release WebView2 did not become available");
  const context = browser.contexts()[0];
  page = context.pages()[0] ?? await context.waitForEvent("page", {timeout: 15000});
  await page.locator("#app button").first().waitFor({state: "attached", timeout: 15000});
  const startupMs = Math.round(performance.now() - start);
  const fx = page.locator(".master-effects-action button");
  const volumeBounds = await page.locator(".master-volume-box").boundingBox();
  const fxBounds = await fx.boundingBox();
  assert.ok(volumeBounds && fxBounds && fxBounds.x >= volumeBounds.x + volumeBounds.width + 8,
    "Packaged Master FX must be to the right of the volume control");
  if (process.env.EVE_SMOKE_TOOLBAR_PNG) {
    await page.locator(".transport-panel").screenshot({path: process.env.EVE_SMOKE_TOOLBAR_PNG});
  }
  await fx.click();
  assert.equal(await fx.getAttribute("aria-expanded"), "true");
  const data = await page.evaluate(async output => {
    const call = window.__TAURI_INTERNALS__.invoke;
    const params = {instrument: "piano", midi: 69, lyric: "", sampleRate: 48000, velocity: 0.5};
    const before = performance.now();
    const samples = await call("preview_note", params);
    const previewMs = performance.now() - before;
    const track = { instrument: "piano", volume: 1, pan: 0, clips: [],
      notes: [{midi: 69, lyric: "", start: 0, duration: 0.5, velocity: 0.5}] };
    const request = {sampleRate: 48000, channels: 2, bitDepth: 16, fromSec: 0, tracks: [track]};
    const renderStart = performance.now();
    await call("render_mix", {request: {...request, output}});
    const renderMs = performance.now() - renderStart;
    let missingInstrument = false;
    try { await call("preview_note", {...params, instrument: "missing-instrument"}); }
    catch { missingInstrument = true; }
    return {samples, previewMs, renderMs, missingInstrument};
  }, exported);
  assert.equal(data.samples.length, 24000);
  assert.ok(data.missingInstrument);
  const wav = await readFile(exported);
  assert.equal(wav.toString("ascii", 8, 12), "WAVE");
  assert.equal(wav.readUInt16LE(22), 2);
  assert.equal(wav.readUInt32LE(24), 48000);
  assert.equal(wav.length, 44 + data.samples.length * 4);
  let peak = 0;
  for (let i = 0; i < data.samples.length; i++) {
    const left = wav.readInt16LE(44 + i * 4);
    const right = wav.readInt16LE(46 + i * 4);
    const expected = data.samples[i] * Math.SQRT1_2 * 32767;
    assert.ok(Math.abs(left - expected) <= 1 && Math.abs(right - expected) <= 1);
    peak = Math.max(peak, Math.abs(left));
  }
  assert.ok(peak > 100);
  const reference = path.join(scratch, "reference.wav");
  const streamed = path.join(scratch, "streamed.wav");
  await page.evaluate(async ([streamed, reference]) => {
    const note = {midi: 57, lyric: "la", start: 0.019, duration: 0.23, velocity: 0.7};
    const chain = {version: 1, bypass: false, chain: [
      {id: "comp", type: "compressor", version: 1, enabled: true, parameters: {}},
    ]};
    const track = {instrument: "vocal", clips: [], pan: -0.2, volume: 0.8, effects: chain,
      notes: [note, {...note, start: 0, midi: 61}, {...note, midi: 66, lyric: "si", start: 0.007}]};
    const request = {sampleRate: 44100, channels: 1, bitDepth: 24, fromSec: 0.023,
      masterVolume: 0.87, masterEffects: chain, tracks: [track, {...track, instrument: "organ", pan: 0.73}]};
    const call = window.__TAURI_INTERNALS__.invoke;
    await call("render_mix", {request: {...request, output: streamed}});
    await call("render_mix", {request: {...request, output: reference, monitor: {}}});
  }, [streamed, reference]);
  assert.deepEqual(await readFile(streamed), await readFile(reference), "Streamed seek/FX output differs");
  if (process.argv.includes("--long-project")) {
    const output = path.join(scratch, "long.wav");
    const longStart = performance.now();
    const result = await page.evaluate(async output => {
      const tracks = Array.from({length: 16}, () => ({instrument: "bass", volume: 0.25, pan: 0, clips: [], notes: []}));
      for (let i = 0; i < 10001; i++) {
        tracks[i % tracks.length].notes.push({
          midi: 48 + i % 12, lyric: "", velocity: 0.8, start: i * 0.03, duration: 0.1,
        });
      }
      return window.__TAURI_INTERNALS__.invoke("render_mix", {request: {
        sampleRate: 48000, channels: 2, bitDepth: 16, fromSec: 0, tracks, output,
      }});
    }, output);
    const elapsedMs = Math.round(performance.now() - longStart);
    assert.equal(result.durationSec, 300.1);
    const file = await open(output);
    try {
      const expectedBytes = 44 + 14404800 * 4;
      assert.equal((await file.stat()).size, expectedBytes);
      const buffer = Buffer.alloc(2048);
      for (const offset of [44, expectedBytes - buffer.length]) {
        await file.read(buffer, 0, buffer.length, offset);
        assert.ok(buffer.some(byte => byte !== 0));
      }
    } finally { await file.close(); }
    const peakBytes = Number(execFileSync("powershell.exe", ["-NoProfile", "-Command",
      `(Get-Process -Id ${app.pid}).PeakWorkingSet64`], {windowsHide: true, encoding: "utf8"}).trim());
    console.log(JSON.stringify({notes: 10001, tracks: 16, durationSec: result.durationSec, elapsedMs, peakBytes}));
  }
  console.log(JSON.stringify({startupMs, previewMs: data.previewMs, renderMs: data.renderMs, frames: 24000, peak}));
} finally {
  if (page && !page.isClosed()) {
    await page.evaluate(() => { void window.__TAURI_INTERNALS__.invoke("exit_app"); }).catch(() => {});
    for (let i = 0; i < 30 && app.exitCode === null; ++i) await delay(100);
  }
  await browser?.close();
  if (app.pid && app.exitCode === null && app.signalCode === null) {
    const closed = new Promise(resolve => app.once("close", resolve));
    app.kill();
    await closed;
  }
  await rm(scratch, {recursive: true, force: true, maxRetries: 10, retryDelay: 250});
}
