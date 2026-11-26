# Speech synthesis

The editor sends UTF-8 JSON requests to a local Python speech worker. SAPI uses Windows system voices. Piper uses a model/config pair. Debug tones are explicitly labelled and offered only when no speech voices are available. Speech clips contain WAV audio, separate from Singing Studio scores and guide notes.

## Piper on Windows

1. Use a Python 3.12 virtual environment with `python -m pip install piper-tts==1.3.0`. Set ENERGY_PYTHON to that environment's python.exe before starting the editor. The application also recognizes a standalone piper executable on PATH.
2. Open Settings → Voice catalogue. Install the catalogued English LJ Speech voice or import a matching .onnx and .onnx.json pair. Each model resides under the application's voices/piper folder. Refresh the voice list after import.
3. Choose the Piper voice in Speech synthesis, enter a phrase and generate a take. Audition it before inserting it on the timeline. Piper supports speed through length_scale. It has no pitch control.

The tested Python module uses a CPU ONNX session cached for one voice. Changing a model or its configuration invalidates the cache using path, size and modification time. The worker opens eSpeak data relative to its installed package directory to support the tested Windows environment on a Unicode path. Older CLI-only installations launch a separate process. A staged WAV replaces the output only after successful validation.

If Piper is absent, the worker logs PIPER_RUNTIME_MISSING. A missing pair, empty model, unreadable JSON or invalid sample rate prevents that voice from appearing. Other valid voices remain available. If a module cannot load its model, the error reaches the caller. Check the selected interpreter, model and configuration, then retry. Rust bounds the worker response to 45 seconds for discovery/init and 165 seconds for synthesis. A timed-out worker is terminated and the next request starts a new one. Descendants of external CLI engines still need OS-specific process-tree supervision.

The base distribution includes neither Piper nor voices. Measurements and the outstanding RU voice, managed installation, provider selection and Environment Doctor work are recorded in ENGINE_2_PROGRESS.md.
