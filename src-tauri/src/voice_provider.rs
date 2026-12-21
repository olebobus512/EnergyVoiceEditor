use crate::commands::WorkerState;
use crate::credentials;
use crate::settings;
use crate::singing::SingingState;
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;
use tauri::{AppHandle, Manager, State};

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ProviderCapability {
    TextToSpeech,
    VoiceConversion,
    SingingSynthesis,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VoiceProviderInfo {
    pub id: String,
    pub name: String,
    /// "local" or "cloud"
    pub kind: String,
    pub capabilities: Vec<ProviderCapability>,
    pub available: bool,
    pub requires_api_key: bool,
    pub configured: bool,
    pub status_message: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VoiceEngineStatus {
    pub id: String,
    pub name: String,
    /// "local" or "cloud"
    pub kind: String,
    /// "speech" or "singing"
    pub category: String,
    /// "ready", "missing_dependency", "not_configured", "disabled", "unavailable"
    pub status: String,
    pub detail: String,
    pub voices_count: Option<usize>,
    pub path: Option<String>,
}

pub fn collect_providers(
    app: &AppHandle,
    worker_running: bool,
    singing_ready: bool,
) -> Vec<VoiceProviderInfo> {
    let elevenlabs_configured = credentials::has_key();
    let cloud_allowed = app
        .path()
        .app_config_dir()
        .ok()
        .and_then(|d| settings::load_from(&d.join("settings.json")).ok())
        .map(|s| s.privacy.allow_cloud_providers)
        .unwrap_or(true);
    vec![
        VoiceProviderInfo {
            id: "local-speech".into(),
            name: "Local Speech (SAPI / Piper)".into(),
            kind: "local".into(),
            capabilities: vec![ProviderCapability::TextToSpeech],
            available: true,
            requires_api_key: false,
            configured: true,
            status_message: if worker_running {
                "Worker active".into()
            } else {
                "Ready (starts on demand)".into()
            },
        },
        VoiceProviderInfo {
            id: "local-singing".into(),
            name: "Local Singing (DiffSinger ONNX)".into(),
            kind: "local".into(),
            capabilities: vec![ProviderCapability::SingingSynthesis],
            available: singing_ready,
            requires_api_key: false,
            configured: singing_ready,
            status_message: if singing_ready {
                "Model verified".into()
            } else {
                "Optional singing runtime not installed".into()
            },
        },
        VoiceProviderInfo {
            id: "elevenlabs".into(),
            name: "ElevenLabs (Cloud TTS · BYOK)".into(),
            kind: "cloud".into(),
            // ElevenLabs v1 TTS endpoint is speech synthesis, NOT pitch-controlled singing.
            capabilities: vec![ProviderCapability::TextToSpeech],
            available: cloud_allowed,
            requires_api_key: true,
            configured: elevenlabs_configured,
            status_message: if !cloud_allowed {
                "Disabled in Privacy settings".into()
            } else if elevenlabs_configured {
                "API key stored in OS credential vault".into()
            } else {
                "API key not configured (optional)".into()
            },
        },
    ]
}

#[tauri::command]
pub fn list_voice_providers(
    app: AppHandle,
    worker: State<'_, WorkerState>,
    singing: State<'_, SingingState>,
) -> Vec<VoiceProviderInfo> {
    let worker_running = worker.0.try_lock().map(|g| g.is_some()).unwrap_or(false);
    let singing_ready = singing_status_ready(&app, &singing);
    collect_providers(&app, worker_running, singing_ready)
}

fn singing_status_ready(app: &AppHandle, _state: &SingingState) -> bool {
    let status = crate::singing::singing_status_inner(app);
    status.is_some_and(|ready| ready)
}

fn count_onnx_models(dir: &PathBuf) -> usize {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.path().extension().is_some_and(|ext| ext.eq_ignore_ascii_case("onnx")))
                .count()
        })
        .unwrap_or(0)
}

fn probe_piper_installed() -> (bool, String) {
    let exe = std::env::var("ENERGY_PYTHON").unwrap_or_else(|_| "python".into());
    let mut cmd = Command::new(&exe);
    cmd.args(["-c", "import piper; print(getattr(piper, '__file__', 'ok'))"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    match cmd.output() {
        Ok(out) if out.status.success() => (true, "piper-tts available".into()),
        Ok(_) => (
            false,
            "PIPER_RUNTIME_MISSING: install piper-tts in the speech worker's Python environment".into(),
        ),
        Err(err) => (false, format!("Python not found ({exe}): {err}")),
    }
}

#[tauri::command]
pub async fn get_voice_engines_status(
    app: AppHandle,
    worker: State<'_, WorkerState>,
    _singing: State<'_, SingingState>,
) -> Result<Vec<VoiceEngineStatus>, String> {
    let worker_running = worker.0.try_lock().map(|g| g.is_some()).unwrap_or(false);
    let singing_ready = crate::singing::singing_status_inner(&app).unwrap_or(false);
    let singing_root = crate::singing::singing_root_string(&app);
    let voices_dir = crate::commands::voices_dir_path(&app);
    let voicebanks_dir = app.path().app_data_dir().ok().map(|d| d.join("voicebanks"));
    let cloud_allowed = app
        .path()
        .app_config_dir()
        .ok()
        .and_then(|d| settings::load_from(&d.join("settings.json")).ok())
        .map(|s| s.privacy.allow_cloud_providers)
        .unwrap_or(true);

    tauri::async_runtime::spawn_blocking(move || {
        // Check Windows SAPI independently.
        let sapi_status = if cfg!(windows) {
            VoiceEngineStatus {
                id: "sapi".into(),
                name: "Windows SAPI".into(),
                kind: "local".into(),
                category: "speech".into(),
                status: "ready".into(),
                detail: if worker_running {
                    "System speech engine active".into()
                } else {
                    "Available (starts on demand)".into()
                },
                voices_count: None,
                path: None,
            }
        } else {
            VoiceEngineStatus {
                id: "sapi".into(),
                name: "Windows SAPI".into(),
                kind: "local".into(),
                category: "speech".into(),
                status: "unavailable".into(),
                detail: "Windows only".into(),
                voices_count: Some(0),
                path: None,
            }
        };

        // Check Piper independently — working SAPI MUST NEVER hide missing Piper!
        let (piper_ok, piper_detail) = probe_piper_installed();
        let onnx_count = voices_dir.as_ref().map(count_onnx_models).unwrap_or(0);
        let piper_status = VoiceEngineStatus {
            id: "piper".into(),
            name: "Piper ONNX".into(),
            kind: "local".into(),
            category: "speech".into(),
            status: if piper_ok { "ready".into() } else { "missing_dependency".into() },
            detail: if piper_ok {
                if onnx_count > 0 {
                    format!("Runtime ready · {onnx_count} .onnx model(s)")
                } else {
                    "Runtime ready · no .onnx models installed yet".into()
                }
            } else {
                piper_detail
            },
            voices_count: Some(onnx_count),
            path: voices_dir.map(|p| p.to_string_lossy().into_owned()),
        };

        let diffsinger_status = VoiceEngineStatus {
            id: "diffsinger".into(),
            name: "DiffSinger ONNX (Qixuan 2.7)".into(),
            kind: "local".into(),
            category: "singing".into(),
            status: if singing_ready { "ready".into() } else { "missing_dependency".into() },
            detail: if singing_ready {
                "Verified model & venv ready".into()
            } else {
                "Optional singing runtime not installed".into()
            },
            voices_count: Some(usize::from(singing_ready)),
            path: singing_root,
        };

        let has_key = credentials::has_key();
        let elevenlabs_status = VoiceEngineStatus {
            id: "elevenlabs".into(),
            name: "ElevenLabs Cloud TTS (BYOK)".into(),
            kind: "cloud".into(),
            category: "speech".into(),
            status: if !cloud_allowed {
                "disabled".into()
            } else if has_key {
                "ready".into()
            } else {
                "not_configured".into()
            },
            detail: if !cloud_allowed {
                "Disabled by Privacy settings".into()
            } else if has_key {
                "API key stored in OS Credential Vault".into()
            } else {
                "Optional API key not configured".into()
            },
            voices_count: None,
            path: None,
        };

        let evbank_count = voicebanks_dir
            .as_ref()
            .and_then(|dir| crate::evbank::store::VoicebankStore::new(dir.clone()).ok())
            .map(|store| store.list().len())
            .unwrap_or(0);
        let evbank_status = VoiceEngineStatus {
            id: "evbank".into(),
            name: "Voicebank Store (.evbank)".into(),
            kind: "local".into(),
            category: "singing".into(),
            status: if evbank_count > 0 { "ready".into() } else { "not_configured".into() },
            detail: format!("{evbank_count} package(s) installed"),
            voices_count: Some(evbank_count),
            path: voicebanks_dir.map(|p| p.to_string_lossy().into_owned()),
        };

        Ok(vec![sapi_status, piper_status, diffsinger_status, elevenlabs_status, evbank_status])
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_capabilities_separate_tts_from_singing() {
        let cap_tts = ProviderCapability::TextToSpeech;
        let cap_sing = ProviderCapability::SingingSynthesis;
        assert_ne!(cap_tts, cap_sing);
        assert_ne!(cap_tts, ProviderCapability::VoiceConversion);
    }
}
