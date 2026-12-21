//! Domain contract for singing. No Tauri, files, processes or model inference here.
use serde::{Deserialize, Serialize};

pub const PPQ: i64 = 960;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SingingNote {
    pub start_tick: i64,
    pub duration_tick: i64,
    pub midi: u8,
    pub lyric: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SingingParameters {
    #[serde(default)]
    pub pitch_shift: f32,
    #[serde(default)]
    pub vibrato_depth: f32,
    #[serde(default = "default_vibrato_rate")]
    pub vibrato_rate: f32,
    #[serde(default)]
    pub breathiness: f32,
    #[serde(default)]
    pub energy: f32,
    #[serde(default)]
    pub gender: f32,
    #[serde(default = "default_phoneme_timing")]
    pub phoneme_timing: f32,
}

fn default_vibrato_rate() -> f32 { 5.5 }
fn default_phoneme_timing() -> f32 { 1.0 }

impl Default for SingingParameters {
    fn default() -> Self {
        Self {
            pitch_shift: 0.0,
            vibrato_depth: 0.0,
            vibrato_rate: default_vibrato_rate(),
            breathiness: 0.0,
            energy: 0.0,
            gender: 0.0,
            phoneme_timing: default_phoneme_timing(),
        }
    }
}

impl SingingParameters {
    pub fn validate(&self) -> Result<(), String> {
        if !self.pitch_shift.is_finite() || !(-12.0..=12.0).contains(&self.pitch_shift) {
            return Err("PARAMS: pitchShift must be -12..12 semitones".into());
        }
        if !self.vibrato_depth.is_finite() || !(0.0..=1.0).contains(&self.vibrato_depth) {
            return Err("PARAMS: vibratoDepth must be 0..1".into());
        }
        if !self.vibrato_rate.is_finite() || !(3.0..=8.5).contains(&self.vibrato_rate) {
            return Err("PARAMS: vibratoRate must be 3..8.5 Hz".into());
        }
        if !self.breathiness.is_finite() || !(-1.0..=1.0).contains(&self.breathiness) {
            return Err("PARAMS: breathiness must be -1..1".into());
        }
        if !self.energy.is_finite() || !(-1.0..=1.0).contains(&self.energy) {
            return Err("PARAMS: energy must be -1..1".into());
        }
        if !self.gender.is_finite() || !(-1.0..=1.0).contains(&self.gender) {
            return Err("PARAMS: gender must be -1..1".into());
        }
        if !self.phoneme_timing.is_finite() || !(0.5..=2.0).contains(&self.phoneme_timing) {
            return Err("PARAMS: phonemeTiming must be 0.5..2.0".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SingingScore {
    pub api_version: u32,
    pub language: String,
    pub tempo: f64,
    pub quality: String,
    pub seed: u32,
    pub notes: Vec<SingingNote>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameters: Option<SingingParameters>,
}

impl SingingScore {
    pub fn validate(&self) -> Result<(), String> {
        if self.api_version != 1 { return Err("SCORE_VERSION: expected apiVersion 1".into()); }
        if self.language != "en" { return Err("LANGUAGE: English only in this adapter".into()); }
        if !self.tempo.is_finite() || !(30.0..=300.0).contains(&self.tempo) {
            return Err("TEMPO: expected 30..300 BPM".into());
        }
        if !matches!(self.quality.as_str(), "draft" | "final") || self.seed > i32::MAX as u32 {
            return Err("OPTIONS: invalid quality or seed".into());
        }
        if self.notes.is_empty() || self.notes.len() > 128 { return Err("NOTES: expected 1..128 notes".into()); }
        if let Some(params) = &self.parameters {
            params.validate()?;
        }
        let mut end = 0;
        for (i, note) in self.notes.iter().enumerate() {
            if note.start_tick < end || note.duration_tick < 60 || !(36..=96).contains(&note.midi) {
                return Err(format!("NOTE {}: overlap, unsorted notes, short duration or pitch outside C2..C7", i + 1));
            }
            end = note.start_tick.checked_add(note.duration_tick).ok_or("TIMING: overflow")?;
            if end as f64 * 60.0 / (self.tempo * PPQ as f64) > 30.0 {
                return Err("DURATION: maximum phrase length is 30 seconds".into());
            }
            let trimmed = note.lyric.trim();
            if trimmed.is_empty() || note.lyric.chars().count() > 128 {
                return Err(format!("LYRIC {}: expected an English word or [phonemes]", i + 1));
            }
            if i == 0 && trimmed == "-" {
                return Err("LYRIC 1: continuation '-' requires a preceding sung note".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> SingingScore {
        serde_json::from_str(include_str!("../../examples/singing/english-light.json")).unwrap()
    }
    #[test]
    fn shared_english_fixture_is_valid() { example().validate().unwrap(); }
    #[test]
    fn rejects_overlap_overflow_and_nonfinite_tempo() {
        let mut s = example(); s.notes[1].start_tick = 0; assert!(s.validate().is_err());
        let mut s = example(); s.notes[0].duration_tick = i64::MAX; assert!(s.validate().is_err());
        let mut s = example(); s.tempo = f64::NAN; assert!(s.validate().is_err());
    }
    #[test]
    fn rejects_unsupported_inputs_instead_of_ignoring() {
        let mut s = example(); s.language = "ja".into(); assert!(s.validate().is_err());
        let mut s = example(); s.api_version = 2; assert!(s.validate().is_err());
        let mut s = example(); s.notes[0].lyric.clear(); assert!(s.validate().is_err());
        let mut s = example(); s.notes[0].midi = 20; assert!(s.validate().is_err());
    }
    #[test]
    fn validates_parameters_and_melisma() {
        let mut s = example();
        s.parameters = Some(SingingParameters {
            pitch_shift: 2.0,
            vibrato_depth: 0.6,
            vibrato_rate: 5.5,
            breathiness: -0.3,
            energy: 0.4,
            gender: -0.2,
            phoneme_timing: 1.2,
        });
        s.validate().unwrap();

        let mut bad = example();
        bad.parameters = Some(SingingParameters { pitch_shift: 24.0, ..Default::default() });
        assert!(bad.validate().is_err());
        bad.parameters = Some(SingingParameters { vibrato_depth: f32::NAN, ..Default::default() });
        assert!(bad.validate().is_err());
        bad.parameters = Some(SingingParameters { phoneme_timing: 3.0, ..Default::default() });
        assert!(bad.validate().is_err());

        let mut melisma_ok = example();
        melisma_ok.notes[1].lyric = "-".into();
        melisma_ok.validate().unwrap();

        let mut melisma_first = example();
        melisma_first.notes[0].lyric = "-".into();
        assert!(melisma_first.validate().is_err());
    }
}
