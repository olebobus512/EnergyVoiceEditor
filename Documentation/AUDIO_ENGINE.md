# Audio engine

## Note audition and rendering

The piano roll sends pitch, lyric, normalized velocity and project sample rate to Rust. New sessions start at 48 kHz. Version 1 files keep their stored sample rate and original note level. The keyboard auditions half a second of the selected instrument. Selecting a note auditions its velocity. The numeric field below the grid accepts MIDI values from 0 to 127 and supports Undo.

Both audition and offline rendering resolve built-ins and installed harmonic presets through `src-tauri/src/note_voice.rs`. Velocity multiplies dry f32 samples before track effects. Unknown instrument identifiers produce an error. The audition returns one mono buffer to Web Audio, which applies pan and gain. Track/master inserts and tails are audible in timeline playback and export.

## Timeline and export

`render_mix` receives notes in seconds and WAV clip positions. Source notes use beats at a constant project tempo. Rust decodes mono/stereo WAV (integer PCM 16/24/32 or float32), linearly resamples, sums clips onto stereo tracks, processes the track inserts, applies constant-power pan and volume, and sums to the master. The master insert chain precedes the master fader. Seeking preserves effect preroll. Selected track/effect meter readings come from rendered buffers.

Timeline playback still prepares a WAV for the webview. The desktop export writes stereo PCM16 at the project rate. The Rust command also supports mono and PCM24. Both paths stage the output beside the destination, flush it and publish the completed file atomically.

### Block rendering for note projects

The scheduler sorts events by start frame, tracks overlapping voices and writes the mix in 512-frame blocks. It keeps per-track event metadata and current block audio in memory. Each active voice uses its absolute offset within the note, preserving oscillator phase and envelope across blocks and seeks. Stateful effects receive preroll before the selected output range. Track sum order, fader, pan and master gain follow the reference mixer.

This path serves note-only projects when effect metering is closed. EQ, compressor, limiter and gate work on the stream. Delay and reverb also work with exact-length export. Imported WAV clips, effect metering or rendering delay/reverb tails use the existing buffered mixer. That mixer retains its 2,000-note and 600 cumulative note-second limits. The streaming path accepts up to 100,000 events and up to 512 million cumulative voice frames. Both paths retain input timing and track-count validation. Webview previews have their own memory limit.

## Verification and next engine boundary

Run `node tools/smoke_audio_engine.mjs path/to/energyvoiceeditor.exe --long-project` on Windows. The packaged test checks the toolbar, compares PCM16 key audition with export, compares a mono PCM24 seek through track and master compressors with the reference mixer, and exports 10,001 notes on 16 tracks. It reports elapsed time and peak working set of the application process. The WebView2 child processes are outside that memory measurement.

Next extend streaming to file-backed audio, meters and effect tails. Native device output, realtime transport and hardware underrun measurements remain open.
