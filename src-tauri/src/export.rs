//! Multi-format audio export (WAV 16/24/32f, pure-Rust FLAC, FFmpeg-backed MP3/OGG, and Stems).

use crate::audio;
use crate::commands::{RenderRequest, RenderTrack};
use crate::effects::Chain;
use crate::note_voice::NoteVoice;
use crate::project_io::write_atomic_bytes;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[derive(Default, Clone)]
pub struct ExportState {
    pub cancel_flag: Arc<AtomicBool>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExportProgress {
    pub percent: f64,
    pub stage: String,
}

#[tauri::command]
pub fn cancel_export(state: State<'_, ExportState>) {
    state.cancel_flag.store(true, Ordering::SeqCst);
}

pub fn ffmpeg_path() -> Option<String> {
    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.output().ok().filter(|o| o.status.success()).map(|_| "ffmpeg".into())
}

#[tauri::command]
pub fn check_ffmpeg_available() -> bool {
    ffmpeg_path().is_some()
}

// --- Pure-Rust Lossless FLAC Encoder (verbatim frames, CRC-8 & CRC-16) ---

fn crc8(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &byte in data {
        crc ^= byte;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 { (crc << 1) ^ 0x07 } else { crc << 1 };
        }
    }
    crc
}

fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x8005 } else { crc << 1 };
        }
    }
    crc
}

fn write_utf8_number(out: &mut Vec<u8>, value: u64) {
    if value < 0x80 {
        out.push(value as u8);
    } else if value < 0x800 {
        out.push(0xC0 | ((value >> 6) as u8));
        out.push(0x80 | ((value & 0x3F) as u8));
    } else if value < 0x10000 {
        out.push(0xE0 | ((value >> 12) as u8));
        out.push(0x80 | (((value >> 6) & 0x3F) as u8));
        out.push(0x80 | ((value & 0x3F) as u8));
    } else if value < 0x200000 {
        out.push(0xF0 | ((value >> 18) as u8));
        out.push(0x80 | (((value >> 12) & 0x3F) as u8));
        out.push(0x80 | (((value >> 6) & 0x3F) as u8));
        out.push(0x80 | ((value & 0x3F) as u8));
    } else {
        out.push(0xF8 | ((value >> 24) as u8));
        out.push(0x80 | (((value >> 18) & 0x3F) as u8));
        out.push(0x80 | (((value >> 12) & 0x3F) as u8));
        out.push(0x80 | (((value >> 6) & 0x3F) as u8));
        out.push(0x80 | ((value & 0x3F) as u8));
    }
}

/// Encodes interleaved f32 PCM (mono or stereo) into a valid lossless 16-bit or 24-bit FLAC stream.
pub fn encode_flac(audio: &audio::Audio, bits: u16) -> Result<Vec<u8>, String> {
    let channels = usize::from(audio.channels);
    if channels != 1 && channels != 2 {
        return Err("FLAC export supports mono or stereo only".into());
    }
    let bps: u16 = if bits >= 24 { 24 } else { 16 };
    let total_frames = audio.samples.len() / channels;
    let block_size: usize = 4096;
    let rate = audio.sample_rate;

    let mut out = Vec::with_capacity(audio.samples.len() * usize::from(bps / 8) + 64);
    out.extend_from_slice(b"fLaC");

    // Metadata block header: LAST=1 (0x80), TYPE=0 (STREAMINFO), length=34
    out.extend_from_slice(&[0x80, 0x00, 0x00, 34]);
    let min_bs = (block_size as u16).min(total_frames.max(16) as u16);
    let max_bs = block_size as u16;
    out.extend_from_slice(&min_bs.to_be_bytes());
    out.extend_from_slice(&max_bs.to_be_bytes());
    out.extend_from_slice(&[0, 0, 0]); // min frame size unknown
    out.extend_from_slice(&[0, 0, 0]); // max frame size unknown

    // 20-bit sample rate | 3-bit (channels-1) | 5-bit (bps-1) | 36-bit total_samples
    let ch_m1 = (channels as u64 - 1) & 0x07;
    let bps_m1 = (u64::from(bps) - 1) & 0x1F;
    let total = total_frames as u64;
    let packed: u64 = (u64::from(rate) << 44) | (ch_m1 << 41) | (bps_m1 << 36) | (total & ((1u64 << 36) - 1));
    out.extend_from_slice(&packed.to_be_bytes());
    out.extend_from_slice(&[0u8; 16]); // MD5 unset (valid per FLAC spec)

    let mut frame_index = 0usize;
    let mut offset = 0usize;
    while offset < total_frames {
        let count = (total_frames - offset).min(block_size);
        let frame_start = out.len();

        // Sync code (14 bits: 0x3FFE), reserved 0, blocking strategy 0 (fixed)
        out.extend_from_slice(&[0xFF, 0xF8]);
        // Block size code: 0x07 = 16-bit (count - 1) at end of header
        // Sample rate code: 0x00 = get from STREAMINFO
        out.push(0x70);
        // Channel assignment (0 = mono, 1 = L+R) | sample size code (4 = 16-bit, 6 = 24-bit) | reserved 0
        let ch_assign = if channels == 1 { 0u8 } else { 1u8 };
        let bps_code = if bps == 16 { 4u8 } else { 6u8 };
        out.push((ch_assign << 4) | (bps_code << 1));

        write_utf8_number(&mut out, frame_index as u64);
        out.extend_from_slice(&((count - 1) as u16).to_be_bytes());
        let header_crc = crc8(&out[frame_start..]);
        out.push(header_crc);

        for ch in 0..channels {
            // Subframe header: zero=0, type=SUBFRAME_VERBATIM (000001), wasted=0 -> 0x02
            out.push(0x02);
            for f in 0..count {
                let sample = audio.samples[(offset + f) * channels + ch].clamp(-1.0, 1.0);
                if bps == 16 {
                    let v = (sample * 32767.0).round() as i16;
                    out.extend_from_slice(&v.to_be_bytes());
                } else {
                    let v = (sample * 8_388_607.0).round() as i32;
                    let be = v.to_be_bytes();
                    out.extend_from_slice(&be[1..4]);
                }
            }
        }
        let footer_crc = crc16(&out[frame_start..]);
        out.extend_from_slice(&footer_crc.to_be_bytes());

        offset += count;
        frame_index += 1;
    }

    Ok(out)
}

fn render_tracks_to_audio(
    app: &AppHandle,
    tracks: Vec<RenderTrack>,
    sample_rate: u32,
    channels: u16,
    from_sec: f64,
    to_sec: Option<f64>,
    tempo: f32,
    master_volume: f32,
    master_effects: &Chain,
    apply_effects: bool,
    include_tails: bool,
) -> Result<audio::Audio, String> {
    let mut mix_tracks = Vec::with_capacity(tracks.len());
    for track in tracks {
        let plugin = crate::extensions::resolve(app, &track.instrument)?;
        let voice = NoteVoice::resolve(&track.instrument, plugin.as_ref())?;
        let mut clips = Vec::with_capacity(track.clips.len());
        for clip in &track.clips {
            let mut wav = audio::read_wav(Path::new(&clip.path))?;
            wav.soften_edges();
            clips.push(audio::MixClip {
                audio: wav,
                start: clip.start,
            });
        }
        for note in &track.notes {
            if track.instrument != "vocal" || !note.lyric.trim().is_empty() {
                clips.push(audio::MixClip {
                    audio: voice.render(note.midi, &note.lyric, note.duration, sample_rate, note.velocity)?,
                    start: note.start,
                });
            }
        }
        let effects = if apply_effects {
            track.effects.unwrap_or_default()
        } else {
            Chain::default()
        };
        mix_tracks.push(audio::MixTrack {
            id: track.id,
            volume: track.volume,
            pan: track.pan,
            clips,
            effects,
        });
    }
    let empty_chain = Chain::default();
    let master_fx = if apply_effects { master_effects } else { &empty_chain };
    let (mut mixed, _) = audio::mix(
        &mix_tracks,
        &audio::MixOptions {
            rate: sample_rate,
            channels,
            from: from_sec,
            tempo,
            include_tails,
            master_volume,
            master_effects: master_fx,
            monitor: None,
            include_mixer_meters: false,
        },
    )?;
    if let Some(end_sec) = to_sec {
        if end_sec > from_sec {
            let max_frames = ((end_sec - from_sec) * f64::from(sample_rate)).round() as usize;
            let max_samples = max_frames.saturating_mul(usize::from(mixed.channels));
            if mixed.samples.len() > max_samples {
                mixed.samples.truncate(max_samples);
            }
        }
    }
    Ok(mixed)
}

fn save_encoded_audio(
    audio_data: &audio::Audio,
    output: &Path,
    format: &str,
    bit_depth: u16,
    bitrate_kbps: u32,
) -> Result<(), String> {
    match format {
        "wav" => audio::write_wav(output, audio_data, bit_depth),
        "flac" => {
            let bytes = encode_flac(audio_data, bit_depth)?;
            write_atomic_bytes(output, &bytes)
        }
        "mp3" | "ogg" => {
            let ffmpeg = ffmpeg_path().ok_or_else(|| {
                format!("{format} export requires FFmpeg installed on system PATH")
            })?;
            let temp_wav = tempfile::Builder::new()
                .suffix(".wav")
                .tempfile()
                .map_err(|e| format!("Cannot create temporary WAV: {e}"))?;
            audio::write_wav(temp_wav.path(), audio_data, 24)?;
            let mut cmd = Command::new(ffmpeg);
            cmd.arg("-y").arg("-i").arg(temp_wav.path());
            if format == "mp3" {
                cmd.args(["-codec:a", "libmp3lame", "-b:a", &format!("{bitrate_kbps}k")]);
            } else {
                cmd.args(["-codec:a", "libvorbis", "-b:a", &format!("{bitrate_kbps}k")]);
            }
            cmd.arg(output);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            let out = cmd.output().map_err(|e| format!("FFmpeg execution failed: {e}"))?;
            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr);
                return Err(format!("FFmpeg failed: {}", stderr.chars().take(400).collect::<String>()));
            }
            Ok(())
        }
        other => Err(format!("Unsupported export format: {other}")),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdvancedExportRequest {
    pub format: String,
    pub output: String,
    pub to_sec: Option<f64>,
    #[serde(default = "default_true")]
    pub apply_effects: bool,
    #[serde(default = "default_bitrate")]
    pub bitrate_kbps: u32,
    pub render: RenderRequest,
}

fn default_true() -> bool { true }
fn default_bitrate() -> u32 { 192 }

#[tauri::command]
pub async fn export_mix_advanced(
    app: AppHandle,
    state: State<'_, ExportState>,
    request: AdvancedExportRequest,
) -> Result<String, String> {
    let cancel = state.cancel_flag.clone();
    cancel.store(false, Ordering::SeqCst);
    let format = request.format.to_lowercase();
    let out_path = PathBuf::from(&request.output);

    tauri::async_runtime::spawn_blocking(move || {
        let _ = app.emit("export-progress", ExportProgress { percent: 10.0, stage: "Rendering audio…".into() });
        if cancel.load(Ordering::SeqCst) {
            return Err("Export cancelled".into());
        }
        let mixed = render_tracks_to_audio(
            &app,
            request.render.tracks,
            request.render.sample_rate,
            request.render.channels,
            request.render.from_sec,
            request.to_sec,
            request.render.tempo,
            request.render.master_volume,
            &request.render.master_effects,
            request.apply_effects,
            request.render.include_tails,
        )?;
        if cancel.load(Ordering::SeqCst) {
            return Err("Export cancelled".into());
        }
        let _ = app.emit("export-progress", ExportProgress { percent: 75.0, stage: format!("Encoding {}…", format.to_uppercase()) });
        save_encoded_audio(&mixed, &out_path, &format, request.render.bit_depth, request.bitrate_kbps)?;
        let _ = app.emit("export-progress", ExportProgress { percent: 100.0, stage: "Complete".into() });
        Ok(out_path.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StemsExportRequest {
    pub format: String,
    pub output_dir: String,
    pub to_sec: Option<f64>,
    #[serde(default = "default_true")]
    pub apply_effects: bool,
    #[serde(default = "default_bitrate")]
    pub bitrate_kbps: u32,
    pub track_names: Vec<String>,
    pub render: RenderRequest,
}

#[tauri::command]
pub async fn export_stems(
    app: AppHandle,
    state: State<'_, ExportState>,
    request: StemsExportRequest,
) -> Result<Vec<String>, String> {
    let cancel = state.cancel_flag.clone();
    cancel.store(false, Ordering::SeqCst);
    let format = request.format.to_lowercase();
    let dir = PathBuf::from(&request.output_dir);

    tauri::async_runtime::spawn_blocking(move || {
        std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create stems folder: {e}"))?;
        let total = request.render.tracks.len().max(1);
        let mut outputs = Vec::new();
        for (idx, track) in request.render.tracks.into_iter().enumerate() {
            if cancel.load(Ordering::SeqCst) {
                return Err("Export cancelled".into());
            }
            let raw_name = request.track_names.get(idx).map(String::as_str).unwrap_or(&track.id);
            let safe_name: String = raw_name
                .chars()
                .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
                .collect();
            let pct = (idx as f64 / total as f64) * 100.0;
            let _ = app.emit(
                "export-progress",
                ExportProgress {
                    percent: pct,
                    stage: format!("Stem {}/{}: {}", idx + 1, total, raw_name),
                },
            );
            let audio_data = render_tracks_to_audio(
                &app,
                vec![track],
                request.render.sample_rate,
                request.render.channels,
                request.render.from_sec,
                request.to_sec,
                request.render.tempo,
                1.0,
                &Chain::default(),
                request.apply_effects,
                request.render.include_tails,
            )?;
            let out_file = dir.join(format!("{:02}-{}.{}", idx + 1, if safe_name.is_empty() { "track" } else { &safe_name }, format));
            save_encoded_audio(&audio_data, &out_file, &format, request.render.bit_depth, request.bitrate_kbps)?;
            outputs.push(out_file.to_string_lossy().into_owned());
        }
        let _ = app.emit("export-progress", ExportProgress { percent: 100.0, stage: "Complete".into() });
        Ok(outputs)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_flac_header_and_frames() {
        let samples: Vec<f32> = (0..5000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        let audio = audio::Audio { sample_rate: 48000, channels: 1, samples };
        let flac = encode_flac(&audio, 16).unwrap();
        assert_eq!(&flac[0..4], b"fLaC");
        assert_eq!(flac[4], 0x80); // LAST metadata block, type STREAMINFO
        assert_eq!(flac[7], 34);   // STREAMINFO length
        assert!(flac.len() > 10000);
        // Check stereo 24-bit as well
        let stereo = audio::Audio { sample_rate: 44100, channels: 2, samples: vec![0.25, -0.25, 0.5, -0.5] };
        let flac24 = encode_flac(&stereo, 24).unwrap();
        assert_eq!(&flac24[0..4], b"fLaC");
    }
}
