# Project format (.eveproj)

Version 2 adds note velocity. A project contains a name, integer sample rate (8,000–192,000 Hz), tempo, time signature and tracks. New sessions use 48,000 Hz. Track colors, height, mute/solo, pan, gain, instrument or voice references, and effect chains are stored with their tracks. The project may also contain master effects and effect presets.

Clip start and duration are seconds. Note start and duration are beats relative to the clip. Notes contain id, MIDI pitch, start, duration, lyric and velocity. The stored velocity is a finite number from 0 to 1. Entering a MIDI value stores value / 127. The field displays round(velocity × 127). Zero produces silent samples while preserving note timing. Existing Python preset v1 scripts create notes at full velocity.

## Opening older files

Opening v1 converts the document in memory. Missing velocity becomes 1, preserving the existing dry PCM. A missing sample rate in v1 uses the historical 22,050 Hz default. A stored sample rate is preserved. The original file stays untouched until Save. Use Save As to retain a copy usable by a v1-only editor. Unsupported versions, invalid v2 velocities and invalid rates are rejected. Rust checks the v2 rate and velocities before writing. Saves write and flush an exclusively created sibling temporary file, then replace the target.

Extensions can retain additional JSON fields. Media paths are still absolute. Tempo maps, portable media, native instrument-instance state and recovery journals remain planned. Compatibility fixtures and round-trip tests live in tests/fixtures/legacy-velocity.eveproj, tests/extensions.spec.ts and src-tauri/src/project_io.rs.
