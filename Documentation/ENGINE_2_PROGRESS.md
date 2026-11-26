# Engine 2 progress — 2026-11-26

This release delivers note velocity end to end and repairs two vocal paths identified during the baseline audit. The full Engine 2 specification remains open.

## Baseline and migration plan

The GitHub baseline was main at 76c4c342dc2c0c7ab8e7e09fed01c1ed08489a55. The working copy's HEAD was e742f3e with local edits, generated archives and build directories. Publication was prepared from the GitHub baseline in a separate checkout. Local-only layout changes, models, virtual environments and build caches were excluded.

Before implementation the frontend production build passed, Rust ran 72 passing tests and three ignored tests, and the speech worker ran six passing tests. Singing tests failed to import backend.py. It was missing in the Git tree and the working source. The installed portable distribution contained the adapter source. Its recovery exposed a second failure, a missing pinned English pronunciation dictionary. Restoring the verified dictionary made real synthesis possible. The previous portable executable measured 7,931,392 bytes.

Keep the existing mixer and effect chain as reference implementations. First share a dry note contract and preserve old project levels. Next partition rendering into frame ranges and compare the new sink sample-for-sample against reference WAVs. Add native transport/device output after block independence, seek and release behavior are covered. Keep project compatibility and the vocal pipelines testable throughout.

## Delivered

| Area | Implemented and checked |
| --- | --- |
| Project | v1 → v2 in memory. Preserve the source file until Save, old rate and legacy full-level notes. New projects use 48 kHz. Rust save/open validates new rate and velocity fields. Unique temporary saves are flushed before replacement. See src/project.ts and src-tauri/src/project_io.rs. |
| Note rendering | Piano-roll selection and edits send normalized velocity and project rate to the same Rust dry voice used by timeline playback and export. Unknown instruments return errors. The labeled keyboard-editable MIDI 0–127 field supports undo/redo in four locales. See src-tauri/src/note_voice.rs, src/notePreview.ts and src/components/PianoRoll.vue. |
| Speech | Paired Piper model/config checks, per-voice diagnostics, CPU module inference, one cached model, verified output before publication and older CLI support. The speech worker uses a separate request writer, bounded response records and deadlines that progress events cannot extend. Subsequent requests can start a fresh worker. |
| Singing | Package the recovered adapter and a specific resource list. Check every listed model asset for presence. Verify hashes before inference. Re-running setup restores damaged pinned assets and preserves unrelated files. A bad pronunciation identifies its note. |
| Documentation | AUDIO_ENGINE.md, AUDIO_RENDERING.md, DSP_ENGINE.md, PROJECT_FORMAT.md, SPEECH_SYNTHESIS.md, SINGING_SYNTHESIS.md and PYTHON_PLUGIN_API.md describe the implemented paths. The first script API still produces one note clip. |

## Verification

Windows x64 on an Intel Core i5-11400H. Runtime measurements are individual observations on this machine.

| Command / check | Observed result |
| --- | --- |
| npm run build | TypeScript, Vue type checking and Vite succeeded. Existing bundle-size warning for the main JS chunk. Installed Vite 8.3.6 matches package-lock.json. |
| npm run test:ui | 18 browser tests with mocked IPC. Covers v1 open without disk mutation, preview parameters, edit, Undo/Redo, export and reopening v2, plus existing speech, singing and FX workflows. Edge required execution outside the shell sandbox. Temporary configs changed the Vite port to avoid a collision on 1430. |
| cargo test --manifest-path src-tauri/Cargo.toml | 75 passed, 3 ignored in the default suite. Includes normalized gain at 22,050/44,100/48,000/96,000 Hz, silent velocity, invalid values, old levels, project writes and worker timeouts. The ignored hardware-independent singing integration was also run separately. |
| py -3.12 -m unittest discover -s engines/python-runtime/tests | 8 passed. |
| py -3.12 -m unittest discover -s engines/singing/tests | 8 passed, including fresh install, missing and corrupted fixture repair, retained unrelated file and verified offline reuse. On this host the directory rename test required running outside the restricted shell. |
| cargo test --manifest-path src-tauri/Cargo.toml real_singing_model_renders_through_rust_supervisor -- --ignored --nocapture | Real CPU models rendered 184,832 mono frames at 44,100 Hz, 4.191 seconds of audio, 26.984 seconds processing, cache miss. Transposing only the first MIDI note from 60 to 72 shifted its vowel spectral fundamental from 261.76 to 523.53 Hz (0.62–0.90 s Hann window, 65,536-point FFT). |
| Piper CPU integration | Installed piper-tts 1.3.0 in an isolated Python 3.12 environment and loaded the installed en_US-ljspeech-high ONNX/config. The first phrase produced 2.101 s of 22,050 Hz audio in 3.906 s. A different phrase using the same model produced 0.952 s in 0.344 s. The original CLI encountered an eSpeak data-path error on this Unicode installation path. The tested module path succeeded. No global Python or application settings were changed. |
| cargo fmt --manifest-path src-tauri/Cargo.toml --check | Fails on existing repository-wide formatting differences, starting in audio.rs. |
| cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings | The existing cache lacked generated web_atoms sources. A clean target outside the restricted shell reached application lints, including the EVBANK test import, existing nested conditionals and WAV chunk iteration. Repository-wide lint cleanup is outstanding. |
| npm run tauri build -- --bundles nsis | Release profile uses opt-level 3, LTO, one codegen unit, stripped symbols and panic=abort. The installer was inspected for Python speech/singing code, PS1, manifests and setup script. The extracted application was used for the native smoke test. |
| node tools/smoke_audio_engine.mjs path/to/energyvoiceeditor.exe | Launches a release process with an isolated WebView2 profile, checks actual IPC and verifies both channels of every exported sample against dry PCM after centered pan, within one PCM16 unit. A missing instrument must return an error. Timings include IPC. This does not measure key-to-speaker latency. |

The isolated singing model tree measured 597,444,698 bytes, its Python environment 125,442,704 bytes and the separate test Piper environment 149,193,243 bytes. The local LJ Speech model and config measured 114,199,011 and 4,970 bytes. These optional assets are outside the base release. Inspect before/after screenshots of the same v1 fixture in [the original editor](engine-2/velocity-before.png) and [the v2 editor](engine-2/velocity-after.png).

## Windows release

The NSIS payload executable is 7,961,088 bytes (7.59 MiB), SHA-256 129a415bec40148ee1d82fd1bb082418ec8c47b4fe07d92e8c054348ef718ca5. The installer is 2,846,475 bytes (2.71 MiB). All 11 sidecar resources in the extracted package matched the publication source files byte for byte. The installed portable EXE and sidecars matched the NSIS payload. Tauri sets its three-byte bundle marker during packaging.

One fresh-profile WebView2 run of this packaged executable reached the editor in 1,184 ms, returned 24,000 mono samples for a 0.5-second A4 at velocity 0.5 in 23.1 ms, and exported the same note to stereo PCM16 in 23.1 ms. Both channels matched expected quantization for every frame. Browser launch, IPC and file rendering were exercised on the existing development machine. Full installer registration and first use on a clean Windows system remain unverified.

## Open phase gates

| Phase | Status and next verification |
| --- | --- |
| 0 — audit | Baseline, compatibility fixture, source recovery and release smoke recorded. Independent fresh Windows installation, cold/warm load series, CPU/RSS profiling and other operating systems remain unverified. |
| 1 — engine | Partial. Next build a bounded block renderer and frame scheduler, compare seek/preroll/export and note releases, then connect CPAL device discovery and transport (play/pause/stop/seek/loop). Current timeline still renders a whole WAV. Key audition uses the dry voice. Native XRUN, hotplug and physical latency tests remain open. |
| 2 — instruments | Existing additive instruments and harmonic presets work. Registry/state, SF2, sample packs, drums/choke, synthesis families, instrument browser and full catalog remain open. |
| 3 — vocals | Real English speech and singing verified. Next implement managed runtime settings/Doctor, verify a Russian catalog voice and custom models, test provider discovery and CUDA, improve cancellation and recovery of external CLI process trees. |
| 4 — mixer/offline | Existing six insert effects, master bus, tails and rendered meters remain. Buses, sends, sidechain, automation, advanced DSP, streaming stems, float WAV and codecs remain open. |
| 5 — Python SDK | Legacy script preview/apply/Undo remains usable. Versioned project transactions, richer edit proposals, offline sample processing and examples remain open. |
| 6 — plugin SDK | Existing instrument JSON is a preset. Executable WASM DSP, scoped host capabilities, versioned state, manager and UI contributions require implementation and isolation tests. |
| 7 — release and performance | Native VST3/CLAP hosting, recording/MIDI, 5-minute device run with 64 active voices on 16 tracks and the 10,000-note bounded-memory export still require implementation and measurement. Licensing inventory, clean-machine installation, physical listening, all themes/DPI and complete E2E acceptance remain open. |
