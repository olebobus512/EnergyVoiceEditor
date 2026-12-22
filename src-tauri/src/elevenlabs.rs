//! Optional ElevenLabs BYOK Text-to-Speech integration using the official v1 REST API.
//! Note: ElevenLabs TTS is speech synthesis, NOT pitch-controlled singing synthesis.

use crate::credentials;
use crate::wav_output;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager, State};

const API_BASE: &str = "https://api.elevenlabs.io/v1";
const MAX_TEXT_CHARS: usize = 2500;
const PCM_RATE: u32 = 22050;

#[derive(Default, Clone)]
pub struct ElevenLabsState {
    pub cancel_flag: Arc<AtomicBool>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionInfo {
    pub ok: bool,
    pub tier: String,
    pub character_count: u64,
    pub character_limit: u64,
    pub next_reset_unix: Option<u64>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ElevenLabsVoice {
    pub voice_id: String,
    pub name: String,
    pub category: String,
    pub preview_url: Option<String>,
    pub labels: serde_json::Value,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ElevenLabsModel {
    pub model_id: String,
    pub name: String,
    pub description: String,
    pub can_do_text_to_speech: bool,
    pub can_use_style: bool,
    pub can_use_speaker_boost: bool,
    pub languages: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElevenLabsSynthesisRequest {
    pub voice_id: String,
    pub model_id: String,
    pub text: String,
    pub stability: f64,
    pub similarity_boost: f64,
    #[serde(default)]
    pub style: Option<f64>,
    #[serde(default)]
    pub use_speaker_boost: Option<bool>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ElevenLabsSynthesisResult {
    pub path: String,
    pub duration_sec: f64,
    pub sample_rate: u32,
    pub cached: bool,
    pub characters_used: usize,
}

fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

fn require_key() -> Result<String, String> {
    credentials::get_key()?.ok_or_else(|| "ElevenLabs API key is not configured".into())
}

fn map_status_error(status: reqwest::StatusCode) -> String {
    match status.as_u16() {
        401 => "Invalid ElevenLabs API key (HTTP 401)".into(),
        403 => "Access forbidden by ElevenLabs (HTTP 403). Check key permissions or plan tier.".into(),
        429 => "ElevenLabs quota exceeded or rate limited (HTTP 429)".into(),
        404 => "Requested ElevenLabs voice or resource was not found (HTTP 404)".into(),
        422 => "Invalid synthesis parameters rejected by ElevenLabs (HTTP 422)".into(),
        code => format!("ElevenLabs API error (HTTP {code})"),
    }
}

fn cache_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Cannot resolve app data directory: {e}"))?
        .join("generated")
        .join("elevenlabs-cache");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create cache folder: {e}"))?;
    Ok(dir)
}

fn synthesis_cache_key(req: &ElevenLabsSynthesisRequest) -> String {
    let mut hasher = Sha256::new();
    let payload = serde_json::json!({
        "voice_id": req.voice_id,
        "model_id": req.model_id,
        "text": req.text,
        "stability": (req.stability * 100.0).round() / 100.0,
        "similarity_boost": (req.similarity_boost * 100.0).round() / 100.0,
        "style": req.style.map(|v| (v * 100.0).round() / 100.0),
        "use_speaker_boost": req.use_speaker_boost,
        "format": "pcm_22050",
    });
    hasher.update(payload.to_string().as_bytes());
    format!("{:x}", hasher.finalize())
}

fn write_pcm_s16le_to_wav(pcm: &[u8], out_path: &Path, rate: u32) -> Result<f64, String> {
    if pcm.is_empty() || pcm.len() < 2 {
        return Err("ElevenLabs returned empty audio".into());
    }
    let samples: Vec<f32> = pcm
        .chunks_exact(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
        .collect();
    let frames = samples.len();
    wav_output::write(out_path, rate, 1, 16, frames, |w| w.samples(&samples))?;
    Ok(frames as f64 / f64::from(rate))
}

pub(crate) fn ensure_cloud_allowed(app: &AppHandle) -> Result<(), String> {
    let allowed = app
        .path()
        .app_config_dir()
        .ok()
        .and_then(|d| crate::settings::load_from(&d.join("settings.json")).ok())
        .map(|s| s.privacy.allow_cloud_providers)
        .unwrap_or(true);
    if !allowed {
        return Err("CLOUD_DISABLED: Cloud voice providers are disabled in Privacy settings.".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn elevenlabs_test_connection(app: AppHandle) -> Result<SubscriptionInfo, String> {
    ensure_cloud_allowed(&app)?;
    tauri::async_runtime::spawn_blocking(|| {
        let key = require_key()?;
        let client = http_client()?;
        let resp = client
            .get(format!("{API_BASE}/user/subscription"))
            .header("xi-api-key", key)
            .send()
            .map_err(|e| format!("Network error connecting to ElevenLabs: {e}"))?;
        if !resp.status().is_success() {
            return Err(map_status_error(resp.status()));
        }
        let raw = resp
            .bytes()
            .map_err(|e| format!("Failed reading subscription response: {e}"))?;
        let body: serde_json::Value = serde_json::from_slice(&raw)
            .map_err(|e| format!("Invalid subscription response: {e}"))?;
        Ok(SubscriptionInfo {
            ok: true,
            tier: body["tier"].as_str().unwrap_or("unknown").to_string(),
            character_count: body["character_count"].as_u64().unwrap_or(0),
            character_limit: body["character_limit"].as_u64().unwrap_or(0),
            next_reset_unix: body["next_character_count_reset_unix"].as_u64(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn elevenlabs_list_voices(app: AppHandle) -> Result<Vec<ElevenLabsVoice>, String> {
    ensure_cloud_allowed(&app)?;
    tauri::async_runtime::spawn_blocking(|| {
        let key = require_key()?;
        let client = http_client()?;
        let resp = client
            .get(format!("{API_BASE}/voices"))
            .header("xi-api-key", key)
            .send()
            .map_err(|e| format!("Network error fetching voices: {e}"))?;
        if !resp.status().is_success() {
            return Err(map_status_error(resp.status()));
        }
        let raw = resp
            .bytes()
            .map_err(|e| format!("Failed reading voices response: {e}"))?;
        let body: serde_json::Value = serde_json::from_slice(&raw)
            .map_err(|e| format!("Invalid voices response: {e}"))?;
        let mut voices = Vec::new();
        if let Some(arr) = body["voices"].as_array() {
            for v in arr {
                let Some(id) = v["voice_id"].as_str() else { continue };
                voices.push(ElevenLabsVoice {
                    voice_id: id.to_string(),
                    name: v["name"].as_str().unwrap_or(id).to_string(),
                    category: v["category"].as_str().unwrap_or("premade").to_string(),
                    preview_url: v["preview_url"].as_str().map(String::from),
                    labels: v["labels"].clone(),
                });
            }
        }
        voices.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(voices)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn elevenlabs_list_models(app: AppHandle) -> Result<Vec<ElevenLabsModel>, String> {
    ensure_cloud_allowed(&app)?;
    tauri::async_runtime::spawn_blocking(|| {
        let key = require_key()?;
        let client = http_client()?;
        let resp = client
            .get(format!("{API_BASE}/models"))
            .header("xi-api-key", key)
            .send()
            .map_err(|e| format!("Network error fetching models: {e}"))?;
        if !resp.status().is_success() {
            return Err(map_status_error(resp.status()));
        }
        let raw = resp
            .bytes()
            .map_err(|e| format!("Failed reading models response: {e}"))?;
        let arr: Vec<serde_json::Value> = serde_json::from_slice(&raw)
            .map_err(|e| format!("Invalid models response: {e}"))?;
        let models = arr
            .into_iter()
            .filter(|m| m["can_do_text_to_speech"].as_bool().unwrap_or(false))
            .filter_map(|m| {
                let id = m["model_id"].as_str()?.to_string();
                let languages = m["languages"]
                    .as_array()
                    .map(|list| {
                        list.iter()
                            .filter_map(|l| l["language_id"].as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                Some(ElevenLabsModel {
                    model_id: id.clone(),
                    name: m["name"].as_str().unwrap_or(&id).to_string(),
                    description: m["description"].as_str().unwrap_or("").to_string(),
                    can_do_text_to_speech: true,
                    can_use_style: m["can_use_style"].as_bool().unwrap_or(false),
                    can_use_speaker_boost: m["can_use_speaker_boost"].as_bool().unwrap_or(false),
                    languages,
                })
            })
            .collect();
        Ok(models)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn elevenlabs_cancel(state: State<'_, ElevenLabsState>) {
    state.cancel_flag.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub async fn elevenlabs_synthesize(
    app: AppHandle,
    state: State<'_, ElevenLabsState>,
    request: ElevenLabsSynthesisRequest,
) -> Result<ElevenLabsSynthesisResult, String> {
    ensure_cloud_allowed(&app)?;
    let text = request.text.trim();
    if text.is_empty() {
        return Err("Text cannot be empty".into());
    }
    let char_count = text.chars().count();
    if char_count > MAX_TEXT_CHARS {
        return Err(format!("Text exceeds {MAX_TEXT_CHARS} characters"));
    }
    if request.voice_id.trim().is_empty() || request.model_id.trim().is_empty() {
        return Err("Select a voice and model".into());
    }

    let cancel = state.cancel_flag.clone();
    cancel.store(false, Ordering::SeqCst);
    let cache = cache_dir(&app)?;
    let hash = synthesis_cache_key(&request);
    let cached_path = cache.join(format!("{hash}.wav"));

    tauri::async_runtime::spawn_blocking(move || {
        if cached_path.is_file() {
            if let Ok(audio) = crate::audio::read_wav(&cached_path) {
                return Ok(ElevenLabsSynthesisResult {
                    path: cached_path.to_string_lossy().into_owned(),
                    duration_sec: audio.duration_sec(),
                    sample_rate: audio.sample_rate,
                    cached: true,
                    characters_used: 0,
                });
            }
        }
        if cancel.load(Ordering::SeqCst) {
            return Err("Cancelled".into());
        }
        let key = require_key()?;
        let mut voice_settings = serde_json::json!({
            "stability": request.stability.clamp(0.0, 1.0),
            "similarity_boost": request.similarity_boost.clamp(0.0, 1.0),
        });
        if let Some(style) = request.style {
            voice_settings["style"] = serde_json::json!(style.clamp(0.0, 1.0));
        }
        if let Some(boost) = request.use_speaker_boost {
            voice_settings["use_speaker_boost"] = serde_json::json!(boost);
        }
        let body = serde_json::json!({
            "text": request.text.trim(),
            "model_id": request.model_id,
            "voice_settings": voice_settings,
        });
        let client = http_client()?;
        let resp = client
            .post(format!(
                "{API_BASE}/text-to-speech/{}?output_format=pcm_{PCM_RATE}",
                request.voice_id
            ))
            .header("xi-api-key", key)
            .header("Content-Type", "application/json")
            .body(body.to_string())
            .send()
            .map_err(|e| format!("Network error during synthesis: {e}"))?;
        if cancel.load(Ordering::SeqCst) {
            return Err("Cancelled".into());
        }
        if !resp.status().is_success() {
            return Err(map_status_error(resp.status()));
        }
        let pcm = resp
            .bytes()
            .map_err(|e| format!("Failed reading ElevenLabs audio: {e}"))?;
        if cancel.load(Ordering::SeqCst) {
            return Err("Cancelled".into());
        }
        let duration_sec = write_pcm_s16le_to_wav(&pcm, &cached_path, PCM_RATE)?;
        Ok(ElevenLabsSynthesisResult {
            path: cached_path.to_string_lossy().into_owned(),
            duration_sec,
            sample_rate: PCM_RATE,
            cached: false,
            characters_used: char_count,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn elevenlabs_preview_voice(app: AppHandle, preview_url: String) -> Result<tauri::ipc::Response, String> {
    ensure_cloud_allowed(&app)?;
    let url = preview_url.trim().to_string();
    if !url.starts_with("https://") {
        return Err("Invalid preview URL".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let client = http_client()?;
        let resp = client
            .get(&url)
            .send()
            .map_err(|e| format!("Preview download failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Preview unavailable (HTTP {})", resp.status().as_u16()));
        }
        let bytes = resp.bytes().map_err(|e| e.to_string())?;
        if bytes.len() > 10 * 1024 * 1024 {
            return Err("Preview audio exceeds size limit".into());
        }
        Ok(tauri::ipc::Response::new(bytes.to_vec()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_key_is_deterministic_and_sensitive_to_params() {
        let a = ElevenLabsSynthesisRequest {
            voice_id: "v1".into(),
            model_id: "eleven_multilingual_v2".into(),
            text: "Hello".into(),
            stability: 0.5,
            similarity_boost: 0.75,
            style: None,
            use_speaker_boost: Some(true),
        };
        let b = ElevenLabsSynthesisRequest {
            voice_id: "v1".into(),
            model_id: "eleven_multilingual_v2".into(),
            text: "Hello!".into(),
            stability: 0.5,
            similarity_boost: 0.75,
            style: None,
            use_speaker_boost: Some(true),
        };
        assert_eq!(synthesis_cache_key(&a), synthesis_cache_key(&a));
        assert_ne!(synthesis_cache_key(&a), synthesis_cache_key(&b));
    }

    #[test]
    fn pcm_to_wav_wraps_s16le_accurately() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("el.wav");
        let pcm: Vec<u8> = [0i16, 16384, -16384, 0]
            .into_iter()
            .flat_map(i16::to_le_bytes)
            .collect();
        let dur = write_pcm_s16le_to_wav(&pcm, &out, 22050).unwrap();
        assert!((dur - 4.0 / 22050.0).abs() < 1e-6);
        let audio = crate::audio::read_wav(&out).unwrap();
        assert_eq!(audio.sample_rate, 22050);
        assert_eq!(audio.channels, 1);
        assert_eq!(audio.samples.len(), 4);
    }

    #[test]
    fn status_error_messages_are_clear() {
        assert!(map_status_error(reqwest::StatusCode::UNAUTHORIZED).contains("401"));
        assert!(map_status_error(reqwest::StatusCode::TOO_MANY_REQUESTS).contains("429"));
    }
}
