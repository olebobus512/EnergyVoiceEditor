use crate::effects::{Chain, EffectMeter, Frame, Processor};
use serde::Serialize;
use std::f32::consts::FRAC_PI_4;
use std::path::Path;

/// Interleaved PCM audio in f32 (-1.0..1.0).
#[derive(Debug, Clone, PartialEq)]
pub struct Audio {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

impl Audio {
    /// Smooth WAV boundaries without moving the clip or changing its duration.
    pub fn soften_edges(&mut self) {
        let channels = usize::from(self.channels.max(1));
        let frames = self.samples.len() / channels;
        let ramp = (self.sample_rate as usize / 200).min(frames / 4);
        if ramp < 2 {
            return;
        }
        for i in 0..ramp {
            let phase = i as f32 / (ramp - 1) as f32;
            let gain = (phase * std::f32::consts::FRAC_PI_2).sin().powi(2);
            for channel in 0..channels {
                self.samples[i * channels + channel] *= gain;
                self.samples[(frames - 1 - i) * channels + channel] *= gain;
            }
        }
    }

    pub fn duration_sec(&self) -> f64 {
        let frames = self.samples.len() / self.channels.max(1) as usize;
        frames as f64 / self.sample_rate.max(1) as f64
    }
}

pub struct MixClip {
    pub audio: Audio,
    /// Start on the timeline in seconds (may be before the render start).
    pub start: f64,
}

#[derive(Default)]
pub struct MixTrack {
    pub id: String,
    pub volume: f32,
    pub pan: f32,
    pub clips: Vec<MixClip>,
    pub effects: Chain,
}

/// Electronic guide voice based on vowel formants; not a voicebank.
fn fill_vowel(midi: u8, lyric: &str, duration: f64, sample_rate: u32, first: usize, output: &mut [f32]) {
    let vowel = lyric.to_lowercase().chars().rev().find(|c| "aeiouаеёиоуыэюя".contains(*c)).unwrap_or('a');
    let (f1, f2): (f64, f64) = match vowel {
        'i' | 'и' | 'ы' => (300.0, 2300.0),
        'e' | 'э' | 'е' => (500.0, 1900.0),
        'o' | 'о' | 'ё' => (500.0, 900.0),
        'u' | 'у' | 'ю' => (350.0, 800.0),
        _ => (800.0, 1200.0),
    };
    let freq = 440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0);
    for (index, sample) in output.iter_mut().enumerate() {
        let t = (first + index) as f64 / sample_rate as f64;
        let envelope = (t / 0.03).min(1.0).min(((duration - t) / 0.05).max(0.0));
        let mut value = 0.0;
        for harmonic in 1..=32 {
            let hz = freq * harmonic as f64;
            if hz >= sample_rate as f64 / 2.0 { break; }
            let resonance = |center: f64| 1.0 / (1.0 + ((hz - center) / 180.0).powi(2));
            let amplitude = (0.08 + resonance(f1) + 0.7 * resonance(f2)) / harmonic as f64;
            value += (std::f64::consts::TAU * hz * t).sin() * amplitude;
        }
        *sample = (value * envelope * 0.24) as f32;
    }
}

#[cfg(test)]
pub fn instrument_note(kind: &str, midi: u8, lyric: &str, duration: f64, rate: u32) -> Audio {
    let mut samples = vec![0.0; (duration * rate as f64).ceil() as usize];
    fill_instrument(kind, midi, lyric, duration, rate, 0, &mut samples);
    Audio { sample_rate: rate, channels: 1, samples }
}

pub fn fill_instrument(kind: &str, midi: u8, lyric: &str, duration: f64, rate: u32, first: usize, output: &mut [f32]) {
    if kind == "vocal" || kind.is_empty() { return fill_vowel(midi, lyric, duration, rate, first, output); }
    if kind == "drums" { return fill_drum(midi, duration, rate, first, output); }
    let frequency = 440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0);
    if kind == "guitar" {
        return fill_guitar(frequency, duration, rate, first, output);
    }
    if kind == "strings" {
        return fill_strings(frequency, duration, rate, first, output);
    }
    for (index, sample) in output.iter_mut().enumerate() {
        let t = (first + index) as f64 / rate as f64;
        let phase = std::f64::consts::TAU * frequency * t;
        let attack = if kind == "synth" { 0.08 } else { 0.005 };
        let envelope = (t / attack).min(1.0) * ((duration - t) / 0.03).clamp(0.0, 1.0);
        let mut signal = 0.0;
        for h in 1..=16 {
            if frequency * h as f64 >= rate as f64 * 0.45 { break; }
            let (weight, decay) = match kind {
                "piano" => (1.0 / (h as f64).powf(1.8), 2.5 + h as f64 * 0.5),
                "electric" => (if h % 2 == 1 { 1.0 / h as f64 } else { 0.05 }, 1.8),
                "bass" => (1.0 / (h as f64).powf(3.0), 2.0),
                "organ" => (if [1, 2, 4, 8].contains(&h) { 0.3 } else { 0.0 }, 0.0),
                _ => (1.0 / (h as f64).powf(1.5), 0.2),
            };
            signal += (phase * h as f64).sin() * weight * (-t * decay).exp();
        }
        *sample = (signal * envelope * 0.25) as f32;
    }
}

/// Acoustic plucked guitar voice using deterministic damped harmonics + pick transient.
fn fill_guitar(freq: f64, duration: f64, rate: u32, first: usize, output: &mut [f32]) {
    for (index, sample) in output.iter_mut().enumerate() {
        let t = (first + index) as f64 / rate as f64;
        let env = (t / 0.004).min(1.0) * ((duration - t) / 0.04).clamp(0.0, 1.0);
        let mut sig = 0.0;
        let max_h = 18;
        for h in 1..=max_h {
            let hz = freq * h as f64;
            if hz >= rate as f64 * 0.45 { break; }
            // Plucked string spectrum weighted near the bridge, high harmonics decay faster.
            let weight = (1.0 / (h as f64).powf(1.15)) * (std::f64::consts::PI * h as f64 * 0.19).sin().abs().max(0.15);
            let decay = 1.6 + h as f64 * 0.85;
            sig += (std::f64::consts::TAU * hz * t).sin() * weight * (-t * decay).exp();
        }
        // Subtle deterministic pick transient in the first 12 ms.
        let transient = if t < 0.012 {
            let n = ((first + index) as u32).wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (n as f64 / u32::MAX as f64) * 2.0 - 1.0;
            noise * (-t * 220.0).exp() * 0.18
        } else {
            0.0
        };
        *sample = ((sig * 0.26 + transient) * env) as f32;
    }
}

/// Ensemble string pad with gentle bow attack and subtle detuned chorus harmonics.
fn fill_strings(freq: f64, duration: f64, rate: u32, first: usize, output: &mut [f32]) {
    let attack = (duration * 0.28).clamp(0.06, 0.22);
    let release = (duration * 0.22).clamp(0.06, 0.20);
    for (index, sample) in output.iter_mut().enumerate() {
        let t = (first + index) as f64 / rate as f64;
        let env = (t / attack).min(1.0) * ((duration - t) / release).clamp(0.0, 1.0);
        let vib = 1.0 + 0.0025 * (std::f64::consts::TAU * 5.2 * t).sin() * (t / 0.25).min(1.0);
        let mut sig = 0.0;
        for detune in [0.9965, 1.0, 1.0035] {
            let base = freq * detune * vib;
            for h in 1..=10 {
                let hz = base * h as f64;
                if hz >= rate as f64 * 0.45 { break; }
                let weight = 1.0 / (h as f64).powf(1.35);
                sig += (std::f64::consts::TAU * hz * t).sin() * weight;
            }
        }
        *sample = (sig * env * 0.085) as f32;
    }
}

fn pseudo_noise(idx: usize) -> f64 {
    let n = (idx as u32).wrapping_mul(1_103_515_245).wrapping_add(12_345);
    (n as f64 / u32::MAX as f64) * 2.0 - 1.0
}

/// GM-mapped synthesized drum kit (block-invariant, deterministic).
fn fill_drum(midi: u8, duration: f64, rate: u32, first: usize, output: &mut [f32]) {
    for (index, sample) in output.iter_mut().enumerate() {
        let i = first + index;
        let t = i as f64 / rate as f64;
        let tail_env = ((duration - t) / 0.01).clamp(0.0, 1.0);
        let sig = match midi {
            // Kick drum (35, 36)
            35 | 36 => {
                let phase = std::f64::consts::TAU * (48.0 * t + (110.0 / 28.0) * (1.0 - (-t * 28.0).exp()));
                let env = (-t * 9.0).exp() * (t / 0.002).min(1.0);
                (phase.sin() * 0.85 + pseudo_noise(i) * (-t * 140.0).exp() * 0.15) * env
            }
            // Snare drum (38, 40)
            38 | 40 => {
                let body = (std::f64::consts::TAU * 185.0 * t).sin() * (-t * 22.0).exp() * 0.45;
                let wires = pseudo_noise(i) * (-t * 16.0).exp() * 0.55;
                body + wires
            }
            // Closed hi-hat (42, 44)
            42 | 44 => pseudo_noise(i) * (-t * 65.0).exp() * 0.35,
            // Open hi-hat (46)
            46 => pseudo_noise(i) * (-t * 10.0).exp() * 0.32,
            // Toms (41, 43, 45, 47, 48, 50)
            41 | 43 | 45 | 47 | 48 | 50 => {
                let base = 75.0 + (midi as f64 - 41.0) * 14.0;
                let phase = std::f64::consts::TAU * (base * t + 0.9 * (1.0 - (-t * 18.0).exp()));
                phase.sin() * (-t * 10.0).exp() * 0.65
            }
            // Crash / Ride (49, 51, 52, 57)
            49 | 51 | 52 | 57 => {
                let ring = (std::f64::consts::TAU * 520.0 * t).sin() * 0.12
                    + (std::f64::consts::TAU * 790.0 * t).sin() * 0.09;
                (pseudo_noise(i) * 0.28 + ring) * (-t * 3.8).exp()
            }
            // Fallback percussive rim/woodblock
            _ => {
                let hz = 220.0 + (midi as f64 % 12.0) * 55.0;
                (std::f64::consts::TAU * hz * t).sin() * (-t * 28.0).exp() * 0.5
            }
        };
        *sample = (sig * tail_env * 0.7) as f32;
    }
}

pub fn read_wav(path: &Path) -> Result<Audio, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    parse_wav(&bytes)
}

/// Parses PCM 16/24/32-bit and 32-bit float WAV files, mono or stereo.
pub fn parse_wav(bytes: &[u8]) -> Result<Audio, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("Not a WAV file".into());
    }
    let mut pos = 12;
    let mut format: Option<(u16, u16, u32, u16)> = None;
    let mut data: Option<&[u8]> = None;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize;
        let start = pos + 8;
        let end = start.saturating_add(size).min(bytes.len());
        match id {
            b"fmt " => {
                if end - start < 16 {
                    return Err("Corrupt WAV fmt chunk".into());
                }
                let mut tag = u16::from_le_bytes([bytes[start], bytes[start + 1]]);
                let channels = u16::from_le_bytes([bytes[start + 2], bytes[start + 3]]);
                let rate = u32::from_le_bytes([bytes[start + 4], bytes[start + 5], bytes[start + 6], bytes[start + 7]]);
                let bits = u16::from_le_bytes([bytes[start + 14], bytes[start + 15]]);
                if tag == 0xFFFE && end - start >= 26 {
                    tag = u16::from_le_bytes([bytes[start + 24], bytes[start + 25]]);
                }
                format = Some((tag, channels, rate, bits));
            }
            b"data" => data = Some(&bytes[start..end]),
            _ => {}
        }
        pos = start.saturating_add(size).saturating_add(size & 1);
    }
    let (tag, channels, rate, bits) = format.ok_or("WAV has no fmt chunk")?;
    let raw = data.ok_or("WAV has no data chunk")?;
    if channels == 0 || channels > 2 {
        return Err(format!("Unsupported channel count: {channels} (mono or stereo only)"));
    }
    if rate == 0 {
        return Err("WAV sample rate is zero".into());
    }
    let samples: Vec<f32> = match (tag, bits) {
        (1, 16) => raw
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
            .collect(),
        (1, 24) => raw
            .chunks_exact(3)
            .map(|c| (i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8) as f32 / 8_388_608.0)
            .collect(),
        (1, 32) => raw
            .chunks_exact(4)
            .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f32 / 2_147_483_648.0)
            .collect(),
        (3, 32) => raw
            .chunks_exact(4)
            .map(|c| {
                let sample = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                if sample.is_finite() { sample.clamp(-32.0, 32.0) } else { 0.0 }
            })
            .collect(),
        _ => {
            return Err(format!(
                "Unsupported WAV format (tag {tag}, {bits} bit). Use PCM 16/24/32 or 32-bit float"
            ))
        }
    };
    Ok(Audio { sample_rate: rate, channels, samples })
}

pub fn write_wav(path: &Path, audio: &Audio, bits: u16) -> Result<(), String> {
    let channels = usize::from(audio.channels);
    if channels == 0 || audio.samples.len() % channels != 0 {
        return Err("Incomplete PCM frame".into());
    }
    crate::wav_output::write(path, audio.sample_rate, audio.channels, bits, audio.samples.len() / channels,
        |output| output.samples(&audio.samples))
}

/// Equal-power pan law: pan -1 is hard left, 0 is centre, +1 is hard right.
pub(crate) fn pan_gains(volume: f32, pan: f32) -> (f32, f32) {
    let angle = (pan.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4;
    (angle.cos() * volume, angle.sin() * volume)
}

const BLOCK_FRAMES: usize = 256;
// Playback and export currently hold a full WAV in memory.
const MAX_MIX_FRAMES: usize = 32_000_000;
const QUIET: f32 = 0.000_031_623; // −90 dBFS

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    /// None selects the master bus.
    pub track_id: Option<String>,
    pub effect_id: Option<String>,
}

#[derive(Default, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct MeterFrame {
    input: f32,
    output: f32,
    effect: EffectMeter,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeterTimeline {
    pub interval_sec: f64,
    frames: Vec<MeterFrame>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_meters: Option<std::collections::HashMap<String, Vec<[f32; 2]>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub master_stereo: Option<Vec<[f32; 2]>>,
}

impl MeterTimeline {
    fn new(rate: u32, with_mixer: bool) -> Self {
        let interval = BLOCK_FRAMES * ((rate as usize / 20).div_ceil(BLOCK_FRAMES));
        Self {
            interval_sec: interval as f64 / f64::from(rate),
            frames: Vec::new(),
            track_meters: if with_mixer { Some(std::collections::HashMap::new()) } else { None },
            master_stereo: None,
        }
    }

    fn record(&mut self, index: usize) -> &mut MeterFrame {
        if self.frames.len() <= index {
            self.frames.resize(index + 1, MeterFrame::default());
        }
        &mut self.frames[index]
    }
}

fn compute_stereo_peaks(bus: &[Frame], first_frame: usize, window: usize) -> Vec<[f32; 2]> {
    if bus.len() <= first_frame || window == 0 {
        return Vec::new();
    }
    let slice = &bus[first_frame..];
    slice.chunks(window).map(|chunk| {
        chunk.iter().fold([0.0_f32; 2], |acc, frame| {
            [acc[0].max(frame[0].abs()), acc[1].max(frame[1].abs())]
        })
    }).collect()
}

pub struct MixOptions<'a> {
    pub rate: u32,
    pub channels: u16,
    pub from: f64,
    pub tempo: f32,
    pub include_tails: bool,
    pub master_volume: f32,
    pub master_effects: &'a Chain,
    pub monitor: Option<&'a Monitor>,
    pub include_mixer_meters: bool,
}

fn extend_bus(bus: &mut Vec<Frame>, length: usize) -> Result<(), String> {
    if length > MAX_MIX_FRAMES {
        return Err("Mix is too long to render at the selected sample rate".into());
    }
    if bus.len() < length {
        bus.try_reserve(length - bus.len()).map_err(|_| "Not enough memory to render mix")?;
        bus.resize(length, [0.0; 2]);
    }
    Ok(())
}

/// Sum resampled clips in timeline order. Interpolation uses the source phase even during preroll/seek.
fn sum_clips(clips: &[MixClip], rate: u32, from: usize) -> Result<Vec<Frame>, String> {
    let mut bus = Vec::new();
    for clip in clips {
        let channels = usize::from(clip.audio.channels);
        let len = clip.audio.samples.len() / channels;
        let ratio = f64::from(clip.audio.sample_rate) / f64::from(rate);
        let length = (len as f64 / ratio).floor() as usize;
        let start = (clip.start * f64::from(rate)).round() as usize;
        let end = start.saturating_add(length);
        if length == 0 || end <= from {
            continue;
        }
        extend_bus(&mut bus, end - from)?;
        let sample = |i: usize, ch: usize| clip.audio.samples[i * channels + ch.min(channels - 1)];
        for position in start.max(from)..end {
            let source = (position - start) as f64 * ratio;
            let first = (source as usize).min(len - 1);
            let next = (first + 1).min(len - 1);
            let phase = source.fract() as f32;
            for (ch, dst) in bus[position - from].iter_mut().enumerate() {
                let a = sample(first, ch);
                *dst += a + (sample(next, ch) - a) * phase;
            }
        }
    }
    Ok(bus)
}

fn render_bus(
    bus: &mut Vec<Frame>,
    processor: &mut Processor,
    opts: &MixOptions<'_>,
    dry_end: usize,
    first_meter_frame: usize,
    mut meters: Option<&mut MeterTimeline>,
    fader: Frame,
) -> Result<(), String> {
    let base_end = bus.len();
    let mut fade_start = usize::MAX;
    if opts.include_tails && base_end > 0 {
        let max_end = dry_end.saturating_add((crate::effects::MAX_TAIL_SECONDS * opts.rate as f32) as usize);
        let wanted = base_end.saturating_add(processor.tail_frames(opts.rate));
        let end = wanted.min(max_end);
        extend_bus(bus, end)?;
        if wanted >= max_end && end > base_end {
            fade_start = end.saturating_sub(opts.rate as usize / 50).max(base_end);
        }
    }
    let peak = |frames: &[Frame]| {
        frames.iter().fold(0.0_f32, |max, frame| max.max(frame[0].abs()).max(frame[1].abs()))
    };
    let monitor = opts.monitor.and_then(|target| target.effect_id.as_deref());
    let meter_window = meters.as_ref().map_or(1, |timeline| (timeline.interval_sec * f64::from(opts.rate)).round() as usize);
    let mut offset = 0;
    while offset < bus.len() {
        let relative = offset.saturating_sub(first_meter_frame);
        let until_meter_boundary = if offset < first_meter_frame {
            first_meter_frame - offset
        } else {
            meter_window - relative % meter_window
        };
        let block_len = if meters.is_some() { BLOCK_FRAMES.min(until_meter_boundary) } else { BLOCK_FRAMES };
        let end = (offset + block_len).min(bus.len());
        let final_frame = bus.len() - 1;
        let block = &mut bus[offset..end];
        let mut reading = meters.as_deref_mut().filter(|_| offset >= first_meter_frame)
            .map(|timeline| timeline.record(relative / meter_window));
        if let Some(frame) = &mut reading {
            frame.input = frame.input.max(peak(block));
        }
        processor.process(block, monitor.zip(reading.as_deref_mut().map(|frame| &mut frame.effect)));
        if fader != [1.0; 2] || end > fade_start {
            for (i, frame) in block.iter_mut().enumerate() {
                let index = offset + i;
                if index >= fade_start {
                    let fade = (final_frame - index) as f32 / (final_frame - fade_start).max(1) as f32;
                    for ch in 0..2 {
                        frame[ch] *= fader[ch] * fade;
                    }
                } else {
                    for ch in 0..2 {
                        frame[ch] *= fader[ch];
                    }
                }
            }
        }
        if let Some(frame) = &mut reading {
            frame.output = frame.output.max(peak(block));
        }
        offset = end;
    }
    if base_end < bus.len() {
        // Scan the complete predicted tail so a long pre-delay or gap between echoes cannot end the render early.
        let above_threshold = bus[base_end..].iter().rposition(|frame| peak(std::slice::from_ref(frame)) > QUIET);
        let keep = above_threshold.map_or(base_end, |last| base_end + 1 + last + opts.rate as usize / 2);
        bus.truncate(keep);
        if let Some(meters) = meters {
            meters.frames.truncate(bus.len().saturating_sub(first_meter_frame).div_ceil(meter_window));
        }
    }
    Ok(())
}

/// One deterministic graph for WAV preview and export. Stateful buses process their timeline preroll before cropping.
pub fn mix(tracks: &[MixTrack], opts: &MixOptions<'_>) -> Result<(Audio, Option<MeterTimeline>), String> {
    let from = (opts.from * f64::from(opts.rate)).round() as usize;
    let mut master_processor = opts.master_effects.prepare(opts.rate, opts.tempo);
    let mix_start = if master_processor.is_empty() { from } else { 0 };
    let mut meters = (opts.monitor.is_some() || opts.include_mixer_meters)
        .then(|| MeterTimeline::new(opts.rate, opts.include_mixer_meters));
    let meter_window = meters.as_ref().map_or(1, |t| (t.interval_sec * f64::from(opts.rate)).round() as usize);
    let mut master = Vec::new();
    let mut dry_end = 0;
    for track in tracks {
        let mut processor = track.effects.prepare(opts.rate, opts.tempo);
        let start = if processor.is_empty() { mix_start } else { 0 };
        let mut bus = sum_clips(&track.clips, opts.rate, start)?;
        let skip = mix_start - start;
        dry_end = dry_end.max(bus.len().saturating_sub(skip));
        let (left, right) = pan_gains(track.volume, track.pan);
        let monitored = opts.monitor.is_some_and(|monitor| monitor.track_id.as_deref() == Some(&track.id));
        if !processor.is_empty() || monitored {
            let track_end = bus.len();
            render_bus(&mut bus, &mut processor, opts, track_end, from - start,
                if monitored { meters.as_mut() } else { None }, [left, right])?;
        } else {
            for frame in &mut bus {
                frame[0] *= left;
                frame[1] *= right;
            }
        }
        if opts.include_mixer_meters && !track.id.is_empty() {
            let peaks = compute_stereo_peaks(&bus, from.saturating_sub(start), meter_window);
            if let Some(map) = meters.as_mut().and_then(|m| m.track_meters.as_mut()) {
                map.insert(track.id.clone(), peaks);
            }
        }
        let Some(bus) = bus.get(skip..) else { continue };
        extend_bus(&mut master, bus.len())?;
        for (dst, src) in master.iter_mut().zip(bus) {
            dst[0] += src[0];
            dst[1] += src[1];
        }
    }
    let master_monitored = opts.monitor.is_some_and(|monitor| monitor.track_id.is_none());
    if !master_processor.is_empty() || master_monitored {
        render_bus(&mut master, &mut master_processor, opts, dry_end, from - mix_start,
            if master_monitored { meters.as_mut() } else { None }, [opts.master_volume; 2])?;
    } else if opts.master_volume != 1.0 {
        for frame in &mut master {
            *frame = frame.map(|sample| sample * opts.master_volume);
        }
    }
    if opts.include_mixer_meters {
        let peaks = compute_stereo_peaks(&master, from.saturating_sub(mix_start), meter_window);
        if let Some(m) = meters.as_mut() {
            m.master_stereo = Some(peaks);
        }
    }
    let master = master.get(from - mix_start..).unwrap_or_default();
    let samples = if opts.channels == 1 {
        master.iter().map(|f| (f[0] + f[1]) * 0.5).collect()
    } else {
        master.iter().flat_map(|f| [f[0], f[1]]).collect()
    };
    Ok((Audio { sample_rate: opts.rate, channels: opts.channels, samples }, meters))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_edge_ramps_keep_the_center_and_timeline_length() {
        let mut audio = tone(48000, 2, 4800, 0.5);
        audio.soften_edges();
        assert_eq!(audio.samples.len(), 9600);
        assert_eq!(&audio.samples[..2], &[0.0, 0.0]);
        assert_eq!(&audio.samples[9598..], &[0.0, 0.0]);
        assert_eq!(audio.samples[4800], 0.5);
        assert!(audio.samples[240] > 0.0 && audio.samples[240] < 0.5);
    }

    fn tone(sample_rate: u32, channels: u16, frames: usize, value: f32) -> Audio {
        Audio { sample_rate, channels, samples: vec![value; frames * channels as usize] }
    }

    fn temp_wav(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("eve-audio-{}-{name}.wav", std::process::id()))
    }

    #[test]
    fn wav_round_trip_16_and_24_bit() {
        let audio = tone(22050, 2, 100, 0.5);
        for bits in [16u16, 24] {
            let path = temp_wav(&format!("rt{bits}"));
            write_wav(&path, &audio, bits).unwrap();
            let back = read_wav(&path).unwrap();
            assert_eq!(back.sample_rate, 22050);
            assert_eq!(back.channels, 2);
            assert_eq!(back.samples.len(), audio.samples.len());
            assert!((back.samples[0] - 0.5).abs() < 0.001);
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn rejects_non_wav_and_unsupported_bit_depth() {
        assert!(parse_wav(b"not a wav file at all").is_err());
        let path = temp_wav("bits");
        assert!(write_wav(&path, &tone(22050, 1, 4, 0.0), 8).is_err());
    }

    #[test]
    fn mix_places_clip_at_timeline_start() {
        let track = MixTrack {
            volume: 1.0,
            pan: -1.0,
            clips: vec![MixClip { audio: tone(1000, 1, 10, 0.8), start: 0.5 }],
            ..MixTrack::default()
        };
        let out = mix(&[track], &options(&Chain::default())).unwrap().0;
        // Start at 0.5 s is frame 500 of a stereo buffer; hard-left pan puts the signal in the left channel.
        assert_eq!(out.samples.len() / 2, 510);
        assert!((out.samples[1000] - 0.8).abs() < 1e-6);
        assert!(out.samples[1001].abs() < 1e-6);
    }

    #[test]
    fn mix_skips_audio_before_render_start() {
        let track = MixTrack {
            volume: 1.0,
            pan: 0.0,
            clips: vec![MixClip { audio: tone(1000, 1, 10, 0.5), start: 0.0 }],
            ..MixTrack::default()
        };
        let chain = Chain::default();
        let out = mix(&[track], &MixOptions { from: 0.005, channels: 1, ..options(&chain) }).unwrap().0;
        assert_eq!(out.samples.len(), 5);
    }

    #[test]
    fn resample_halves_length_when_rate_halves() {
        let clip = MixClip { audio: tone(44100, 2, 100, 0.5), start: 0.0 };
        assert_eq!(sum_clips(&[clip], 22050, 0).unwrap().len(), 50);
    }

    fn options(master: &Chain) -> MixOptions<'_> {
        MixOptions {
            rate: 1000, from: 0.0, channels: 2, tempo: 120.0, include_tails: true,
            master_volume: 1.0, master_effects: master, monitor: None, include_mixer_meters: false,
        }
    }

    #[test]
    fn mixer_meters_report_stereo_peaks_per_track_and_master() {
        let tracks = [
            MixTrack {
                id: "left".into(),
                volume: 1.0,
                pan: -1.0,
                clips: vec![MixClip { audio: tone(1000, 1, 200, 0.5), start: 0.0 }],
                ..MixTrack::default()
            },
            MixTrack {
                id: "empty".into(),
                volume: 1.0,
                pan: 0.0,
                clips: vec![],
                ..MixTrack::default()
            },
        ];
        let empty = Chain::default();
        let (_, meters) = mix(&tracks, &MixOptions {
            include_mixer_meters: true,
            master_volume: 0.5,
            ..options(&empty)
        }).unwrap();
        let meters = meters.expect("mixer meters should be present");
        let per_track = meters.track_meters.expect("track_meters map should be present");
        let left_peaks = per_track.get("left").expect("left track peaks");
        assert!(!left_peaks.is_empty());
        assert!((left_peaks[0][0] - 0.5).abs() < 1e-5);
        assert!(left_peaks[0][1] < 1e-5);
        assert!(per_track.get("empty").expect("empty track peaks").is_empty());
        let master = meters.master_stereo.expect("master stereo peaks");
        assert!(!master.is_empty());
        assert!((master[0][0] - 0.25).abs() < 1e-5);
        assert!(master[0][1] < 1e-5);
    }

    fn chain(entries: &[(&str, serde_json::Value)]) -> Chain {
        let instances: Vec<_> = entries.iter().enumerate().map(|(index, (kind, values))| serde_json::json!({
            "id": format!("fx-{index}"), "type": kind, "enabled": true, "version": 1, "parameters": values
        })).collect();
        serde_json::from_value(serde_json::json!({"version": 1, "bypass": false, "chain": instances})).unwrap()
    }

    #[test]
    fn track_chain_isolation_order_and_master_stage() {
        use serde_json::json;
        let dry_bus = Chain::default();
        let mut tracks = [
            MixTrack { volume: 1.0, pan: -1.0, clips: vec![MixClip { audio: tone(1000, 1, 100, 0.5), start: 0.0 }], ..MixTrack::default() },
            MixTrack { volume: 1.0, pan: 1.0, clips: vec![MixClip { audio: tone(1000, 1, 100, 0.25), start: 0.0 }], ..MixTrack::default() },
        ];
        let dry = mix(&tracks, &options(&dry_bus)).unwrap().0;
        let eq = ("eq", json!({"output_db": 12}));
        let limiter = ("limiter", json!({}));
        tracks[0].effects = chain(&[eq.clone(), limiter.clone()]);
        let limited = mix(&tracks, &options(&dry_bus)).unwrap().0;
        for (wet, dry) in limited.samples.chunks_exact(2).zip(dry.samples.chunks_exact(2)) {
            assert_eq!(wet[1], dry[1]);
            assert!((wet[0] - 0.8912509).abs() < 1e-6);
        }
        tracks[0].effects = chain(&[limiter.clone(), eq]);
        let reversed = mix(&tracks, &options(&dry_bus)).unwrap().0;
        assert!(reversed.samples[0] > 1.9);
        let master = chain(&[limiter]);
        let limited_on_master = mix(&tracks, &options(&master)).unwrap().0;
        assert!((limited_on_master.samples[0] - 0.8912509).abs() < 1e-6);
        assert!(limited_on_master.samples[1] < dry.samples[1]);
        tracks[0].effects.bypass = true;
        assert_eq!(mix(&tracks, &options(&dry_bus)).unwrap().0, dry);
        tracks[0].effects.bypass = false;
        for effect in &mut tracks[0].effects.chain { effect.enabled = false; }
        assert_eq!(mix(&tracks, &options(&dry_bus)).unwrap().0, dry);
    }

    #[test]
    fn effect_tail_survives_seek_and_matches_full_render() {
        let track = MixTrack {
            id: "test-track".into(),
            volume: 1.0,
            pan: -1.0,
            clips: vec![MixClip { audio: tone(1000, 1, 1, 0.5), start: 0.0 }],
            effects: chain(&[("delay", serde_json::json!({
                "time_ms": 900, "feedback": 0, "mix": 100, "high_hz": 20000,
            }))]),
        };
        let tracks = [track];
        let empty = Chain::default();
        let render = options(&empty);
        let full = mix(&tracks, &render).unwrap().0;
        assert!(full.samples[1798] == 0.0 && full.samples[1800] == 0.5);
        let monitor = Monitor { track_id: Some("test-track".into()), effect_id: Some("fx-0".into()) };
        let seek = mix(&tracks, &MixOptions { from: 0.6, monitor: Some(&monitor), ..render }).unwrap();
        assert_eq!(seek.0.samples, full.samples[1200..]);
        let meters = seek.1.unwrap();
        assert!(meters.frames.iter().any(|reading| reading.output == 0.5 && reading.input == 0.0));
        let exact = mix(&tracks, &MixOptions { include_tails: false, ..render }).unwrap().0;
        assert_eq!(exact.samples, vec![0.0, 0.0]);
    }

    #[test]
    fn vowel_note_has_expected_duration_and_changes_with_vowel() {
        let a = instrument_note("vocal", 69, "a", 0.1, 22050);
        let i = instrument_note("vocal", 69, "i", 0.1, 22050);
        assert_eq!(a.samples.len(), 2205);
        assert!(a.samples.iter().any(|s| s.abs() > 0.001));
        assert_ne!(a.samples, i.samples);
        assert_eq!(a.samples[0], 0.0);
    }

    #[test]
    fn instruments_are_distinct_finite_and_timed() {
        let piano = instrument_note("piano", 60, "", 0.2, 22050);
        for kind in ["electric", "bass", "organ", "synth", "guitar", "drums", "strings"] {
            let midi = if kind == "drums" { 36 } else { 60 };
            let audio = instrument_note(kind, midi, "", 0.2, 22050);
            assert_eq!(audio.samples.len(), 4410);
            assert!(audio.samples.iter().all(|s| s.is_finite() && s.abs() < 1.0), "{kind}");
            assert!(audio.samples.iter().any(|s| s.abs() > 0.01), "{kind}");
            assert_ne!(audio.samples, piano.samples, "{kind}");
        }
        let kick = instrument_note("drums", 36, "", 0.2, 22050);
        let snare = instrument_note("drums", 38, "", 0.2, 22050);
        assert_ne!(kick.samples, snare.samples);
    }
}
