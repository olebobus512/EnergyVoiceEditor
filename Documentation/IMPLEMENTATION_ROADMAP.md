# Implementation roadmap

Update: the current piano roll stores editable notes and lyrics. The Rust WAV renderer mixes those notes with audio clips using a basic formant-based vowel guide voice. This does not implement phonemes, voicebank singing, neural singing, or expression curves; the guide voice only follows the final vowel in each lyric. Key previews use a separate browser synthesizer.

Follows the phases of the master prompt. Honest state as of this document.

| Phase | Goal | State |
|---|---|---|
| 1 Codebase audit | CODEBASE_AUDIT.md | **done** |
| 2 Architecture + docs | this folder | **done** (documents for unbuilt parts say so) |
| 3 Core infrastructure | bridge, IPC, audio engine, project serialization, EVBANK parser and loader | **EVBANK parser/loader/store/packer done and tested.** Realtime audio engine and new project format: not started |
| 4 Basic synthesis | phonemizer API, first language, Piano Roll + lyrics, concatenative synthesis, WAV export | not started |
| 5 Voicebank ecosystem | packaging, validation, manager, install, preview, compatibility | **mostly done early**: packing, validation, manager UI, install, uninstall, export, preview, compatibility status. "Update available" and in-app download are not done |
| 6 Expression | pitch curves, vibrato, dynamics, automation, timing | not started |
| 7 Neural synthesis | Python backend with a real, licensed model | not started. No model is bundled. Do not claim neural synthesis until one runs |
| 8 Speech synthesis | separate TTS pipeline | partly: Windows and Piper speech engines work through the worker. Not yet exposed through backend/EVBANK |
| 9 Plugins | Python plugin API, isolation | not started |
| 10 Optimisation | measured | not started |

## Next steps, in order
1. **Split `App.vue`** (wiring, menus, workspace state) so the Piano Roll has room.
2. **Audio core, offline first:** resampler (`rubato`), PSOLA/WSOLA pitch and time scaling with tests on generated signals. This gives concatenative synthesis a foundation and can be tested without a UI.
3. **Notes in the project model (format v2) + Piano Roll** (create/move/resize/select, snap, tempo).
4. **Phonemizer API + one language** (English rules or a Japanese kana table are the smallest honest start), lyrics on notes, phoneme list.
5. **`eve-classic` backend**: notes + phonemes + sample bank → audio, using `ExampleTone.evbank` for tests; add `eve-classic` to `IMPLEMENTED_BACKENDS` only then.
6. Realtime playback (`cpal`) so preview does not render the whole mix.
7. Expression curves, vibrato.
8. Neural backend, once a model with a suitable licence is chosen.
9. Plugins.

Each step ships with tests and with documentation changes in the same change.

## Built-in instruments (17 November 2026)
The piano-roll selector persists a per-track instrument: vowel guide, piano, electric guitar, bass, organ or synthesizer. Rust uses additive synthesis for the instrument timbres in both timeline playback and WAV export. These are synthesized approximations, not sampled instruments. Individual piano-key audition still uses the browser guide voice. Instrument plugins, Python preset APIs, a downloadable voice catalogue and a PTY terminal remain unimplemented.

## Interactive terminal
Added an xterm.js terminal panel and portable-pty Rust session (Windows ConPTY). Switch OUTPUT to TERMINAL and use Restart Shell to start a session. Keyboard data, ANSI output and resize events use Tauri IPC. The shell runs with the user permissions; no commands run automatically. Interactive agent compatibility has not yet been tested in the desktop window. Plugin APIs and voice downloads remain pending.

## Extensions delivery (17 November 2026)
Implemented v1 data instrument plugins, explicit trusted Python preset execution, a pinned Piper voice download catalogue, local ONNX/config import and common Rust key audition. See EXTENSIONS.md for the API, limits and test instructions. These implementations supersede the earlier entries saying plugins/catalogue were pending. VST/native plugins and EVBANK singing are still not implemented.

## English singing prototype (17 November 2026)

The latest audit is ARCHITECTURE_AUDIT_2026.md. User priority is English. A real Qixuan 2.7 + OpenVPI PC-NSF 2025.02 ONNX pipeline now produces a 4.19-second phrase from English words and notes. Singing studio exposes note-clip import, lyric/phoneme edits, quality, progress, hard process cancellation, cache, audition and undoable WAV insertion. Runtime and models are installed separately under `.local/singing` and excluded from Git. See SINGING.md for setup, evidence, license distinctions and limitations.

This is a first vertical slice, not completion of Work(2).md M1–M8. Generic backend negotiation, EVBANK v2 integration, full phoneme timing UI, pitch curves, native realtime graph, additional effects beyond the track equalizer, SF2 and multitrack preset v2 remain future work. The existing speech worker remains independent and still needs its own request timeout/recovery work.

## Editor usability update, 18 November 2026

Preferences groups language, theme and panel visibility. A new workspace starts with the terminal hidden. Existing saved layouts keep their preferences. See `SettingsDialog.vue`, `settings.ts` and the Rust settings defaults.

The piano roll opens its melody in Singing studio. The normal view accepts named notes and English words. The studio highlights empty words and dictionary misses. Advanced exposes MIDI, quality, tempo and seed. The voice catalogue separates installed voices, downloads and local import. The Qixuan installer uses the packaged setup script and a fixed application-data directory. See `PianoRoll.vue`, `SingingStudio.vue`, `VoiceCatalog.vue` and `src-tauri/src/singing.rs`.

Arrangement previews the drag every animation frame. Release commits the position once, with an optional beat grid and collision checking. The Object menu opens a selected track’s equalizer. Project v1 adds an optional EQ field; old projects open with no EQ. The Rust renderer filters the track mix before applying its level and pan for both playback and export. See `Arrangement.vue`, `TrackEffects.vue`, `project.ts`, `commands.rs` and `audio.rs`.

Verification on Windows used 15 Edge UI tests, 63 passing Rust tests (2 ignored), and 7 Python tests. Running the release executable in WebView2 with the local Qixuan model produced a 4.19-second, 44.1 kHz WAV. The native check covered unknown-word highlighting, cancellation, cache, dragging and undo. With EQ enabled, preview and export produced identical WAV bytes, and differed from the dry render. The installer was rechecked against existing model files; downloading the models from scratch was not repeated for this update. Singing still processes one monophonic phrase of up to 30 seconds per job. Automated phrase splitting, multi-note syllables and additional track effects remain open.

## Track and master effects

Open the dock with **Object → Effects**, the track header context menu, or a track’s **FX** button. The **FX** button next to the master fader opens the master chain. Add an effect by name or category, reorder it with the drag handle or arrow buttons, and use **Bypass chain** to compare with the incoming signal at the same level and pan settings. **Chain preset** lets you save a named preset in the project and choose whether to replace a chain or append to it. WAV export can include effect tails or use the exact project length.

The available effects are seven-band parametric EQ, compressor, sample-peak limiter, noise gate, algorithmic reverb, and delay with tempo sync. Rust sums clips and synthesized notes into stereo track buses, applies each chain in order, and then applies the track fader and pan. The summed master bus has its own chain, followed by the master fader. The JSON registry supplies parameter metadata to both Rust and Vue. Existing project-version-1 files with a single EQ migrate to one parametric EQ instance with the same peaking band and enabled state. Projects without effects open with empty chains. Unavailable effect versions survive a save.

Playback and export use the same deterministic Rust DSP. Preview refreshes rerender the WAV after edits settle and crossfade at the play position. Starting or seeking from the middle prerolls active effect buses. Loop playback repeats the rendered section with fresh state at its start. Delay and reverb tails are capped at 30 seconds, with a quiet threshold of −90 dBFS. The WAV renderer holds buffers in memory and supports mixes up to 32 million frames at the chosen rate. The current effects have zero algorithmic latency. Lookahead, true-peak limiting, vocal and creative effects, pitch/formant shifting, vocoding, and convolution remain deferred.

The release DSP benchmark on an Intel Core i5-11400H processed 60 seconds of stereo PCM in blocks of 256 frames at 48 kHz. Eight tracks used EQ, compressor, and reverb on each track. The median was 0.182 ms per block, p99 was 0.275 ms, and the maximum was 0.483 ms. All 11,250 measured blocks finished within the 5.333 ms block duration. This benchmark covers the DSP and summing loop. Windows audio-device timings and underruns still require a native playback check.
