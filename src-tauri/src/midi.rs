//! Pure-Rust Standard MIDI File (SMF Type 0/1) reader & writer with PPQ = 960 precision.

use crate::project_io::write_atomic_bytes;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub const PPQ: u16 = 960;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MidiNote {
    pub midi: u8,
    /// Start time in beats.
    pub start: f64,
    /// Duration in beats.
    pub duration: f64,
    /// Normalized velocity 0.0..=1.0.
    pub velocity: f64,
    #[serde(default)]
    pub lyric: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MidiTrack {
    pub name: String,
    pub notes: Vec<MidiNote>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MidiFile {
    pub tempo: f64,
    pub time_signature: [u8; 2],
    pub tracks: Vec<MidiTrack>,
}

fn write_vlq(out: &mut Vec<u8>, mut value: u32) {
    let mut buf = [0u8; 5];
    let mut len = 1;
    buf[0] = (value & 0x7F) as u8;
    value >>= 7;
    while value > 0 && len < 5 {
        buf[len] = ((value & 0x7F) as u8) | 0x80;
        value >>= 7;
        len += 1;
    }
    for i in (0..len).rev() {
        out.push(buf[i]);
    }
}

fn read_vlq(bytes: &[u8], pos: &mut usize) -> Result<u32, String> {
    let mut result = 0u32;
    for _ in 0..4 {
        let byte = *bytes.get(*pos).ok_or("Unexpected end of MIDI VLQ")?;
        *pos += 1;
        result = (result << 7) | u32::from(byte & 0x7F);
        if byte & 0x80 == 0 {
            return Ok(result);
        }
    }
    Err("MIDI VLQ exceeds 4 bytes".into())
}

enum MidiEventKind {
    NoteOn { note: u8, velocity: u8 },
    NoteOff { note: u8 },
    Lyric { text: String },
}

struct MidiEvent {
    tick: u32,
    order: u8,
    kind: MidiEventKind,
}

pub fn encode_midi(file: &MidiFile) -> Result<Vec<u8>, String> {
    let tempo = file.tempo.clamp(20.0, 400.0);
    let us_per_quarter = (60_000_000.0 / tempo).round() as u32;
    let num = file.time_signature[0].max(1);
    let den = file.time_signature[1].max(1);
    let den_pow = (den as f64).log2().round().clamp(0.0, 7.0) as u8;

    let mut tracks: Vec<Vec<u8>> = Vec::with_capacity(file.tracks.len() + 1);

    // Track 0: tempo & time signature meta track
    {
        let mut t = Vec::new();
        // Tempo meta event
        write_vlq(&mut t, 0);
        t.extend_from_slice(&[0xFF, 0x51, 0x03]);
        t.extend_from_slice(&us_per_quarter.to_be_bytes()[1..4]);
        // Time signature meta event
        write_vlq(&mut t, 0);
        t.extend_from_slice(&[0xFF, 0x58, 0x04, num, den_pow, 24, 8]);
        // End of track
        write_vlq(&mut t, 0);
        t.extend_from_slice(&[0xFF, 0x2F, 0x00]);
        tracks.push(t);
    }

    for (track_idx, track) in file.tracks.iter().enumerate() {
        let mut t = Vec::new();
        let ch = (track_idx % 16) as u8;

        // Track name meta event
        let name_bytes = track.name.as_bytes();
        let name_len = name_bytes.len().min(255);
        write_vlq(&mut t, 0);
        t.extend_from_slice(&[0xFF, 0x03]);
        write_vlq(&mut t, name_len as u32);
        t.extend_from_slice(&name_bytes[..name_len]);

        let mut events: Vec<MidiEvent> = Vec::with_capacity(track.notes.len() * 3);
        for note in &track.notes {
            let start_tick = (note.start.max(0.0) * f64::from(PPQ)).round() as u32;
            let dur_ticks = (note.duration.max(0.01) * f64::from(PPQ)).round().max(1.0) as u32;
            let end_tick = start_tick.saturating_add(dur_ticks);
            let midi = note.midi.min(127);
            let vel = (note.velocity.clamp(0.0, 1.0) * 127.0).round().max(1.0) as u8;
            if !note.lyric.trim().is_empty() {
                events.push(MidiEvent {
                    tick: start_tick,
                    order: 1,
                    kind: MidiEventKind::Lyric {
                        text: note.lyric.clone(),
                    },
                });
            }
            events.push(MidiEvent {
                tick: start_tick,
                order: 2,
                kind: MidiEventKind::NoteOn { note: midi, velocity: vel },
            });
            events.push(MidiEvent {
                tick: end_tick,
                order: 0,
                kind: MidiEventKind::NoteOff { note: midi },
            });
        }
        events.sort_by_key(|e| (e.tick, e.order));

        let mut last_tick = 0u32;
        for ev in events {
            let delta = ev.tick.saturating_sub(last_tick);
            last_tick = ev.tick;
            write_vlq(&mut t, delta);
            match ev.kind {
                MidiEventKind::NoteOn { note, velocity } => {
                    t.extend_from_slice(&[0x90 | ch, note, velocity]);
                }
                MidiEventKind::NoteOff { note } => {
                    t.extend_from_slice(&[0x80 | ch, note, 0]);
                }
                MidiEventKind::Lyric { text } => {
                    let b = text.as_bytes();
                    let l = b.len().min(255);
                    t.extend_from_slice(&[0xFF, 0x05]);
                    write_vlq(&mut t, l as u32);
                    t.extend_from_slice(&b[..l]);
                }
            }
        }
        write_vlq(&mut t, 0);
        t.extend_from_slice(&[0xFF, 0x2F, 0x00]);
        tracks.push(t);
    }

    let mut out = Vec::new();
    out.extend_from_slice(b"MThd");
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes()); // Type 1
    out.extend_from_slice(&(tracks.len() as u16).to_be_bytes());
    out.extend_from_slice(&PPQ.to_be_bytes());
    for track_data in tracks {
        out.extend_from_slice(b"MTrk");
        out.extend_from_slice(&(track_data.len() as u32).to_be_bytes());
        out.extend_from_slice(&track_data);
    }
    Ok(out)
}

pub fn decode_midi(bytes: &[u8]) -> Result<MidiFile, String> {
    if bytes.len() < 14 || &bytes[0..4] != b"MThd" {
        return Err("Not a valid MIDI file".into());
    }
    let header_len = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    if header_len < 6 || 8 + header_len > bytes.len() {
        return Err("Corrupt MIDI header".into());
    }
    let _format = u16::from_be_bytes([bytes[8], bytes[9]]);
    let track_count = u16::from_be_bytes([bytes[10], bytes[11]]) as usize;
    let division = u16::from_be_bytes([bytes[12], bytes[13]]);
    if division == 0 || division & 0x8000 != 0 {
        return Err("SMPTE time division MIDI files are not supported".into());
    }
    let ppq = f64::from(division);

    let mut pos = 8 + header_len;
    let mut tempo = 120.0;
    let mut time_signature = [4u8, 4u8];
    let mut tracks = Vec::new();

    for t_idx in 0..track_count {
        if pos + 8 > bytes.len() || &bytes[pos..pos + 4] != b"MTrk" {
            break;
        }
        let chunk_len = u32::from_be_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        pos += 8;
        let end = pos.saturating_add(chunk_len).min(bytes.len());
        let data = &bytes[pos..end];
        pos = end;

        let mut cur = 0usize;
        let mut tick = 0u64;
        let mut running_status = 0u8;
        let mut name = format!("Track {}", t_idx + 1);
        let mut notes = Vec::new();
        let mut active: HashMap<(u8, u8), (u64, u8, String)> = HashMap::new();
        let mut pending_lyric = String::new();

        while cur < data.len() {
            let delta = read_vlq(data, &mut cur)?;
            tick += u64::from(delta);
            let mut status = *data.get(cur).ok_or("Truncated MIDI event")?;
            if status < 0x80 {
                status = running_status;
            } else {
                cur += 1;
                if status < 0xF0 {
                    running_status = status;
                }
            }
            if status == 0xFF {
                let meta_type = *data.get(cur).ok_or("Truncated MIDI meta event")?;
                cur += 1;
                let len = read_vlq(data, &mut cur)? as usize;
                let m_end = cur.saturating_add(len).min(data.len());
                let payload = &data[cur..m_end];
                cur = m_end;
                match meta_type {
                    0x03 => {
                        if let Ok(s) = std::str::from_utf8(payload) {
                            name = s.trim().to_string();
                        }
                    }
                    0x05 => {
                        if let Ok(s) = std::str::from_utf8(payload) {
                            pending_lyric = s.to_string();
                        }
                    }
                    0x51 if payload.len() == 3 => {
                        let us = u32::from_be_bytes([0, payload[0], payload[1], payload[2]]);
                        if us > 0 {
                            tempo = (60_000_000.0 / f64::from(us)).clamp(20.0, 400.0);
                        }
                    }
                    0x58 if payload.len() >= 2 => {
                        time_signature = [payload[0].max(1), 1u8.wrapping_shl(u32::from(payload[1].min(6)))];
                    }
                    0x2F => break,
                    _ => {}
                }
            } else if status == 0xF0 || status == 0xF7 {
                let len = read_vlq(data, &mut cur)? as usize;
                cur = cur.saturating_add(len).min(data.len());
            } else {
                let kind = status & 0xF0;
                let ch = status & 0x0F;
                let data_len = match kind {
                    0xC0 | 0xD0 => 1,
                    _ => 2,
                };
                if cur + data_len > data.len() {
                    break;
                }
                let d1 = data[cur];
                let d2 = if data_len == 2 { data[cur + 1] } else { 0 };
                cur += data_len;
                match kind {
                    0x90 if d2 > 0 => {
                        let lyric = std::mem::take(&mut pending_lyric);
                        active.insert((ch, d1), (tick, d2, lyric));
                    }
                    0x80 | 0x90 => {
                        if let Some((start_tick, vel, lyric)) = active.remove(&(ch, d1)) {
                            let dur_ticks = tick.saturating_sub(start_tick).max(1);
                            notes.push(MidiNote {
                                midi: d1.min(127),
                                start: start_tick as f64 / ppq,
                                duration: dur_ticks as f64 / ppq,
                                velocity: f64::from(vel) / 127.0,
                                lyric,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }

        if !notes.is_empty() {
            notes.sort_by(|a, b| a.start.total_cmp(&b.start).then_with(|| a.midi.cmp(&b.midi)));
            tracks.push(MidiTrack { name, notes });
        }
    }

    Ok(MidiFile {
        tempo,
        time_signature,
        tracks,
    })
}

#[tauri::command]
pub async fn import_midi_file(path: String) -> Result<MidiFile, String> {
    if !path.to_lowercase().ends_with(".mid") && !path.to_lowercase().ends_with(".midi") {
        return Err("Select a .mid or .midi file".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = std::fs::read(Path::new(&path)).map_err(|e| format!("Cannot read MIDI: {e}"))?;
        decode_midi(&bytes)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn export_midi_file(path: String, midi: MidiFile) -> Result<(), String> {
    if !path.to_lowercase().ends_with(".mid") && !path.to_lowercase().ends_with(".midi") {
        return Err("MIDI exports must end with .mid".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = encode_midi(&midi)?;
        write_atomic_bytes(Path::new(&path), &bytes)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_round_trips_ppq960_tempo_signature_and_lyrics() {
        let input = MidiFile {
            tempo: 132.0,
            time_signature: [3, 4],
            tracks: vec![MidiTrack {
                name: "Lead Vocal".into(),
                notes: vec![
                    MidiNote { midi: 60, start: 0.0, duration: 1.0, velocity: 0.8, lyric: "la".into() },
                    MidiNote { midi: 64, start: 1.5, duration: 0.5, velocity: 0.5, lyric: "mi".into() },
                ],
            }],
        };
        let encoded = encode_midi(&input).unwrap();
        let decoded = decode_midi(&encoded).unwrap();
        assert!((decoded.tempo - 132.0).abs() < 0.05);
        assert_eq!(decoded.time_signature, [3, 4]);
        assert_eq!(decoded.tracks.len(), 1);
        assert_eq!(decoded.tracks[0].name, "Lead Vocal");
        assert_eq!(decoded.tracks[0].notes.len(), 2);
        assert_eq!(decoded.tracks[0].notes[0].midi, 60);
        assert!((decoded.tracks[0].notes[0].start - 0.0).abs() < 1e-6);
        assert!((decoded.tracks[0].notes[0].duration - 1.0).abs() < 1e-6);
        assert_eq!(decoded.tracks[0].notes[0].lyric, "la");
        assert_eq!(decoded.tracks[0].notes[1].midi, 64);
        assert!((decoded.tracks[0].notes[1].start - 1.5).abs() < 1e-6);
        assert!((decoded.tracks[0].notes[1].duration - 0.5).abs() < 1e-6);
        assert_eq!(decoded.tracks[0].notes[1].lyric, "mi");
        assert!((decoded.tracks[0].notes[1].velocity - 0.5).abs() < 0.02);
    }
}
