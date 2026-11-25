# Architecture audit — 2026-11-17

Baseline: `e742f3e7b46578c19c9f2ff5566619429139cafb`. This audit supersedes stale implementation claims in CODEBASE_AUDIT.md and older roadmap sections. It describes the baseline before the singing prototype in this change.

User decisions: English first; local model/dependency downloads approved. Machine: Windows x64, RTX 3050 Ti Laptop (4 GiB), Python 3.12 and 3.15 installed. Use an isolated Python 3.12 runtime for singing; preserve the existing speech runtime.

## Verified paths and state

| Area | State | Evidence / limitation |
| --- | --- | --- |
| Vue editor, piano roll, arrangement, undo | Implemented / partial | `src/project.ts`, `src/App.vue`, components. Version 1: clip time in seconds, note time in beats; no tempo map or schema migration pipeline. |
| Speech | Implemented | `commands.rs` → `worker.rs` → `engines/python-runtime/main.py` → SAPI/Piper; `SpeechStudio.vue` previews and adds WAV with Undo. Dependency availability differs per machine. |
| Singing from lyrics and score | Missing at baseline | `audio.rs::vowel_note` generates guide vowels without consonants. No acoustic singing model connected. |
| Instruments | Implemented / basic | `audio.rs::instrument_note`: piano/electric guitar/bass/organ/synth. Harmonic synthesis, not sampled instruments. |
| Instrument plugins / Python presets | Implemented / v1 | `extensions.rs`: validated harmonic JSON, trusted Python scripts producing one note clip. No native plugin hosting or multitrack preset v2. |
| EVBANK | Implemented storage; synthesis missing | `evbank/`: staged install, hashes, validation, export. `IMPLEMENTED_BACKENDS` empty. Bank format alone does not supply inference. |
| Speech catalogue | Implemented | `voice_catalog.rs`, `VoiceCatalog.vue`: pinned Piper download, cancellation, local import. These are speech voices. |
| Terminal | Implemented | `pty.rs`, `Terminal.vue`: ConPTY, xterm, input/resize/ANSI. Old `shell.rs` remains legacy. |
| Playback / export | Implemented offline | `App.vue::renderTracks` → Rust `render_mix` → WAV → HTMLAudioElement; mute/solo/master respected. Entire mix buffered before playback. |
| Realtime audio / effects / SF2 / VST | Missing | No device callback graph, DSP inserts/sends, sampler or native plugin host. |
| Packaging | Implemented / manual validation | Tauri resources include Python speech worker. Installed Python still required. No bundled ML runtime. |

## Risks to address in order

1. Python worker request uses unbounded `.recv()` while holding the global speech mutex; no request deadline or synthesis cancellation. Shutdown has a timeout, but a request can retain the lock. Singing must use an independently supervised process with cancellation and timeout.
2. Model family, phoneme inventory, language mapping and vocoder must be validated together. `.onnx` is not an adapter contract. Keep speech, guide and singing capabilities separate.
3. Whole-project WAV rendering allocates a full timeline; note limits exist but imported audio placement may still require excessive memory. Long playback needs chunking/native graph later.
4. Project v1 validation/migrations are incomplete; clips reference absolute WAV paths. Moving a project does not bundle its media.
5. Piano-roll drag snapshots and duplicated legacy browser previews need later cleanup. Do not rewrite the editor while proving inference.
6. `read_audio` returns binary WAV but note preview returns JSON PCM. Fine for short previews, unsuitable for ML audio transport.

## Baseline verification

- `npm run build`: passed, existing large-bundle warning.
- `cargo test` in `src-tauri`: 54 passed, one network test ignored; existing unused import warning.
- `python -m unittest discover -s tests -q` in `engines/python-runtime`: 28 run, one skipped, no failures.
- Initial UI test attempt blocked by occupied port 1420 even outside the sandbox. Test config now uses its own 1430 server; final result recorded in the singing implementation document.
- These do not establish singing quality or native production playback latency.

## Next concrete acceptance test

Render an original 3–5 second English phrase with notes, vowels and consonants through an explicitly licensed model and vocoder; record model versions/hashes, time, sample rate, duration and limitations. Then expose background rendering, cancellation, audition and undoable insertion into the editor. Preserve speech, EVBANK v1 and preset v1. Large architecture modules in Work(2).md remain a roadmap, not a completed feature list.
