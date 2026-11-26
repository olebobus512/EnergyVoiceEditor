# Python preset API v1

Open Settings → Extensions, choose a local Python file, confirm trust, then run it. The result is a proposed note clip. Apply inserts it on the target track as one undoable change. If the project changes during preview, run the script again. A script runs under the user's OS account. The host provides a separate Python process and a 30-second deadline. Scripts have ordinary filesystem and network access.

## Input and output

The host sends one UTF-8 JSON document on stdin with `apiVersion: 1`, `project` and `selectedTrackId`. Project document versions and script protocol versions are independent. Read the complete input with `json.load(sys.stdin)`. Write a single result to stdout and send diagnostic text to stderr. The interpreter comes from ENERGY_PYTHON or the python command. Each input and output stream is bounded to 1 MiB.

A result contains `name`, `notes` and an optional `tempo` (30–300 BPM). Supply 1–2,000 notes, each with MIDI pitch 0–127, start in beats 0–4096, duration in beats 1/16–64 and an optional lyric up to 100 characters. Unknown result keys are rejected. The editor converts beat positions to the project tempo on insertion and initializes velocity to 1. The preset result leaves the current project tempo intact.

```python
import json
import sys

request = json.load(sys.stdin)
assert request["apiVersion"] == 1
json.dump({"name": "One bar", "tempo": 120, "notes": [
    {"midi": pitch, "start": beat, "duration": 0.75, "lyric": "la"}
    for beat, pitch in enumerate([60, 64, 67, 72])
]}, sys.stdout)
```

Run the included examples/extensions/arpeggio.py through the same dialog. The separate soft-bell.json example is an additive instrument preset interpreted by Rust. The current Python API produces one note clip. Multitrack transactions, offline audio processing and a versioned executable plugin ABI remain future phases.
