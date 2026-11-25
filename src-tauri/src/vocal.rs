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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SingingScore {
    pub api_version: u32,
    pub language: String,
    pub tempo: f64,
    pub quality: String,
    pub seed: u32,
    pub notes: Vec<SingingNote>,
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
        let mut end = 0;
        for (i, note) in self.notes.iter().enumerate() {
            if note.start_tick < end || note.duration_tick < 60 || !(36..=96).contains(&note.midi) {
                return Err(format!("NOTE {}: overlap, unsorted notes, short duration or pitch outside C2..C7", i + 1));
            }
            end = note.start_tick.checked_add(note.duration_tick).ok_or("TIMING: overflow")?;
            if end as f64 * 60.0 / (self.tempo * PPQ as f64) > 30.0 {
                return Err("DURATION: maximum phrase length is 30 seconds".into());
            }
            if note.lyric.trim().is_empty() || note.lyric.chars().count() > 128 {
                return Err(format!("LYRIC {}: expected an English word or [phonemes]", i + 1));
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
}
