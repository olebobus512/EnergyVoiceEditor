# Singing synthesis

Singing Studio renders monophonic English phrases on CPU using the Qixuan 2.7 DiffSinger ONNX bank and the OpenVPI PC-NSF vocoder. Select the studio, install Qixuan or choose an existing runtime, edit notes and lyrics, then render, audition and insert the generated WAV. Inserting a take can mute the original guide and can be undone.

The packaged Python adapter verifies the pinned model files before using the dictionary, duration, variance, acoustic and vocoder networks. It derives F0 from the note pitch, returns phoneme timing and caches audio using the score, assets and runtime identity. Rust supervises the process, cancellation, output directory and five-minute deadline. The readiness check verifies that the interpreter and all listed assets exist. Hash verification takes place during installation and rendering.

The score contract uses 960 ticks per quarter note, at most 128 monophonic notes and a maximum 30-second phrase. A word outside the bank dictionary requires an explicit pronunciation such as `[hh eh l ow]`. Errors identify the affected note. See engines/singing/score.py, engines/singing/model-assets.json and the shared example examples/singing/english-light.json.

## Installation and verification

Run `py -3.12 tools/setup_singing.py` on Windows for the development installation. The application installer uses the separate app-data model directory. The setup script downloads pinned releases, verifies SHA-256, installs Python dependencies in a separate venv and verifies individual model files. Re-running setup checks and repairs incomplete model files. The base executable includes neither the models nor the Python environment.

Use `cargo test --manifest-path src-tauri/Cargo.toml real_singing_model_renders_through_rust_supervisor -- --ignored --nocapture` with the development runtime installed. This invokes the real backend and verifies finite, audible, mono 44.1 kHz WAV output. An unchanged score may use the content cache. Record cacheHit when reporting inference time.

Model terms and source URLs are printed by tools/setup_singing.py. Generated takes include attribution to Qixuan / DiffSinger and OpenVPI / DiffSinger Community. This adapter supports the pinned bank and vocoder. General EVBANK singing, alternate models and GPU inference remain separate milestones.
