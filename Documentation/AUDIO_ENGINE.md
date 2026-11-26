# Audio engine

## Note audition and rendering

The piano roll sends pitch, lyric, normalized velocity and project sample rate to Rust. New sessions start at 48 kHz. Version 1 files keep their stored sample rate and original note level. The keyboard auditions half a second of the selected instrument. Selecting a note auditions its velocity. The numeric field below the grid accepts MIDI values from 0 to 127 and supports Undo.

Both audition and offline rendering resolve built-ins and installed harmonic presets through `src-tauri/src/note_voice.rs`. Velocity multiplies dry f32 samples before track effects. Unknown instrument identifiers produce an error. The audition returns one mono buffer to Web Audio, which applies pan and gain. Track/master inserts and tails are audible in timeline playback and export.

## Timeline and export

`render_mix` receives notes in seconds and WAV clip positions. Source notes use beats at a constant project tempo. Rust decodes mono/stereo WAV (integer PCM 16/24/32 or float32), linearly resamples, sums clips onto stereo tracks, processes the track inserts, applies constant-power pan and volume, and sums to the master. The master insert chain precedes the master fader. Seeking preserves effect preroll. Selected track/effect meter readings come from rendered buffers.

Timeline playback opens a rendered WAV. Export uses the same track and master graph. The desktop UI writes stereo PCM16 at the project rate. The Rust command also accepts mono and PCM24. Effects process in 256-frame blocks within in-memory buses. The current renderer allocates per-note PCM and full mix buffers, limits note count to 2,000 and cumulative note duration to 600 seconds. It does not provide a native device callback, live parameter automation or streaming export.

## Next engine boundary

Retain the tested dry voice and effect behavior while moving note generation and mixing into a frame-range renderer. First verify block-size independence against the offline mixer, then connect a file writer and native device callback to that renderer. The device thread needs preallocated buffers, bounded event delivery and diagnostics for underruns. Hardware and long-project acceptance tests are tracked in ENGINE_2_PROGRESS.md.
