use crate::{audio, extensions::Instrument};

/// Resolved once per track. Both key audition and offline mixing use this dry voice.
pub enum NoteVoice<'a> {
    Builtin(&'a str),
    Preset(&'a Instrument),
}

impl<'a> NoteVoice<'a> {
    pub fn resolve(id: &'a str, preset: Option<&'a Instrument>) -> Result<Self, String> {
        match (id, preset) {
            (_, Some(preset)) => Ok(Self::Preset(preset)),
            ("" | "vocal" | "piano" | "electric" | "bass" | "organ" | "synth" | "guitar" | "drums" | "strings", None) => {
                Ok(Self::Builtin(id))
            }
            _ => Err(format!("Unknown instrument: {id}")),
        }
    }

    pub fn render(
        &self,
        midi: u8,
        lyric: &str,
        seconds: f64,
        rate: u32,
        velocity: f32,
    ) -> Result<audio::Audio, String> {
        if midi > 127
            || !(0.01..=60.0).contains(&seconds)
            || !(8000..=192000).contains(&rate)
            || !(0.0..=1.0).contains(&velocity)
            || lyric.chars().count() > 100
        {
            return Err("Invalid note pitch, duration, sample rate, velocity or lyric".into());
        }
        let mut samples = vec![0.0; (seconds * f64::from(rate)).ceil() as usize];
        self.fill(midi, lyric, seconds, rate, velocity, 0, &mut samples);
        Ok(audio::Audio {
            sample_rate: rate,
            channels: 1,
            samples,
        })
    }

    pub fn fill(
        &self,
        midi: u8,
        lyric: &str,
        seconds: f64,
        rate: u32,
        velocity: f32,
        first: usize,
        samples: &mut [f32],
    ) {
        match self {
            Self::Builtin(kind) => {
                audio::fill_instrument(kind, midi, lyric, seconds, rate, first, samples)
            }
            Self::Preset(preset) => preset.fill(midi, seconds, rate, first, samples),
        }
        if velocity != 1.0 {
            for sample in samples {
                *sample *= velocity;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn velocity_scales_pcm_and_legacy_level_is_exact() {
        let voice = NoteVoice::resolve("piano", None).unwrap();
        for rate in [22050, 44100, 48000, 96000] {
            let full = voice.render(69, "", 0.1, rate, 1.0).unwrap();
            assert_eq!(full, audio::instrument_note("piano", 69, "", 0.1, rate));
            assert_eq!(full.samples.len(), rate as usize / 10);
            assert!(full.samples.iter().any(|v| v.abs() > 0.05));
            for velocity in [0.0, 0.25] {
                let quiet = voice.render(69, "", 0.1, rate, velocity).unwrap();
                assert!(
                    quiet
                        .samples
                        .iter()
                        .zip(&full.samples)
                        .all(|(a, b)| *a == b * velocity)
                );
            }
        }
        assert!(voice.render(69, "", 0.1, 48000, f32::NAN).is_err());
        assert!(NoteVoice::resolve("uninstalled", None).is_err());
    }
}
