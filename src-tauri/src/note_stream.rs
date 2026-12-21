use crate::audio::pan_gains;
use crate::commands::{RenderNote, RenderRequest, RenderTrack};
use crate::effects::{Chain, Frame, Processor};
use crate::extensions::Instrument;
use crate::note_voice::NoteVoice;
use crate::wav_output;
use std::path::Path;

const BLOCK: usize = 512;

pub fn supports(request: &RenderRequest) -> bool {
    let needs_tail = |chain: &Chain| {
        request.include_tails
            && chain.version == 1
            && !chain.bypass
            && chain
                .chain
                .iter()
                .any(|fx| fx.enabled && matches!(fx.kind.as_str(), "reverb" | "delay"))
    };
    request.monitor.is_none()
        && !request.include_mixer_meters
        && !needs_tail(&request.master_effects)
        && request
            .tracks
            .iter()
            .all(|track| track.clips.is_empty() && !track.effects.as_ref().is_some_and(needs_tail))
}

struct Event<'a> {
    start: usize,
    end: usize,
    order: usize,
    note: &'a RenderNote,
}

struct Track<'a> {
    voice: NoteVoice<'a>,
    events: Vec<Event<'a>>,
    next: usize,
    active: Vec<usize>,
    end: usize,
    gains: (f32, f32),
    effects: Processor,
}

impl<'a> Track<'a> {
    fn prepare(
        track: &'a RenderTrack,
        preset: Option<&'a Instrument>,
        rate: u32,
        tempo: f32,
    ) -> Result<Self, String> {
        let voice = NoteVoice::resolve(&track.instrument, preset)?;
        let mut events = Vec::with_capacity(track.notes.len());
        for (order, note) in track.notes.iter().enumerate() {
            if track.instrument == "vocal" && note.lyric.trim().is_empty() {
                continue;
            }
            let start = (note.start * f64::from(rate)).round() as usize;
            let end = start + (note.duration * f64::from(rate)).ceil() as usize;
            events.push(Event {
                start,
                end,
                order,
                note,
            });
        }
        events.sort_by_key(|ev| ev.start);
        let end = events.iter().map(|ev| ev.end).max().unwrap_or(0);
        Ok(Self {
            voice,
            events,
            end,
            next: 0,
            active: Vec::new(),
            gains: pan_gains(track.volume, track.pan),
            effects: track
                .effects
                .as_ref()
                .unwrap_or(&Chain::default())
                .prepare(rate, tempo),
        })
    }

    fn mix(&mut self, first: usize, rate: u32, master: &mut [Frame]) {
        let count = master.len().min(self.end.saturating_sub(first));
        if count == 0 {
            return;
        }
        let end = first + count;
        self.active.retain(|&i| self.events[i].end > first);
        let previous = self.active.len();
        while self.next < self.events.len() && self.events[self.next].start < end {
            if self.events[self.next].end > first {
                self.active.push(self.next);
            }
            self.next += 1;
        }
        if self.active.len() > previous {
            // Keep the same floating-point summation order as the project.
            self.active.sort_unstable_by_key(|&i| self.events[i].order);
        }
        let mut bus = [[0.0; 2]; BLOCK];
        let mut scratch = [0.0; BLOCK];
        for &index in &self.active {
            let event = &self.events[index];
            let start = event.start.max(first);
            let length = event.end.min(end) - start;
            let samples = &mut scratch[..length];
            let note = event.note;
            self.voice.fill(
                note.midi,
                &note.lyric,
                note.duration,
                rate,
                note.velocity,
                start - event.start,
                samples,
            );
            for (dst, sample) in bus[start - first..].iter_mut().zip(samples) {
                dst[0] += *sample;
                dst[1] += *sample;
            }
        }
        self.effects.process(&mut bus[..count], None);
        for (dst, frame) in master[..count].iter_mut().zip(&bus[..count]) {
            dst[0] += frame[0] * self.gains.0;
            dst[1] += frame[1] * self.gains.1;
        }
    }
}

pub fn render(
    request: &RenderRequest,
    presets: &[Option<Instrument>],
    output: &Path,
) -> Result<f64, String> {
    let rate = request.sample_rate;
    let mut tracks = request
        .tracks
        .iter()
        .zip(presets)
        .map(|(track, preset)| Track::prepare(track, preset.as_ref(), rate, request.tempo))
        .collect::<Result<Vec<_>, _>>()?;
    let end = tracks.iter().map(|t| t.end).max().unwrap_or(0);
    let from = ((request.from_sec * f64::from(rate)).round() as usize).min(end);
    let frames = end - from;
    if request.output.is_none() && frames > 32_000_000 {
        return Err("Timeline preview exceeds the in-memory player limit".into());
    }
    let mut effects = request.master_effects.prepare(rate, request.tempo);
    let preroll = !effects.is_empty() || tracks.iter().any(|t| !t.effects.is_empty());
    wav_output::write(
        output,
        rate,
        request.channels,
        request.bit_depth,
        frames,
        |sink| {
            let start = if preroll && frames > 0 { 0 } else { from };
            for first in (start..end).step_by(BLOCK) {
                let mut master = [[0.0; 2]; BLOCK];
                let block = &mut master[..BLOCK.min(end - first)];
                for track in &mut tracks {
                    track.mix(first, rate, block);
                }
                effects.process(block, None);
                let skip = from.saturating_sub(first).min(block.len());
                let mut pcm = [0.0; 2 * BLOCK];
                let channels = usize::from(request.channels);
                let mut count = 0;
                for frame in &block[skip..] {
                    let [left, right] = frame.map(|v| v * request.master_volume);
                    if channels == 2 {
                        pcm[count] = left;
                        pcm[count + 1] = right;
                    } else {
                        pcm[count] = (left + right) * 0.5;
                    }
                    count += channels;
                }
                sink.samples(&pcm[..count])?;
            }
            Ok(())
        },
    )?;
    Ok(frames as f64 / f64::from(rate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn block_render_preserves_phase_across_boundaries_and_seek() {
        let rate = 44100;
        let from = 175;
        let temp = tempfile::tempdir().unwrap();
        let preset = Instrument {
            id: "test".into(),
            version: 1,
            name: "Two harmonics".into(),
            harmonics: vec![1.0, 0.5],
            attack: 0.005,
            release: 0.02,
            decay: 1.0,
        };
        for instrument in [
            "vocal",
            "piano",
            "electric",
            "organ",
            "bass",
            "synth",
            "plugin:test",
        ] {
            let request: RenderRequest = serde_json::from_value(json!({
                "sampleRate": rate, "channels": 2, "bitDepth": 16, "fromSec": from as f64 / rate as f64,
                "tracks": [{"volume":1, "pan":-1, "clips":[], "instrument":instrument,
                    "notes":[{"start":0, "midi":69, "lyric":"la", "duration":0.153, "velocity":0.6}]}]
            })).unwrap();
            let selected = instrument.starts_with("plugin:").then(|| preset.clone());
            let expected = NoteVoice::resolve(instrument, selected.as_ref())
                .unwrap()
                .render(69, "la", 0.153, rate, 0.6)
                .unwrap();
            let path = temp.path().join("take.wav");
            render(&request, &[selected], &path).unwrap();
            let rendered = crate::audio::read_wav(&path).unwrap();
            assert_eq!(rendered.samples.len(), (expected.samples.len() - from) * 2);
            for (frame, sample) in rendered
                .samples
                .chunks_exact(2)
                .zip(&expected.samples[from..])
            {
                assert_eq!(frame, [(*sample * 32767.0).round() / 32768.0, 0.0]);
            }
        }
    }
}
