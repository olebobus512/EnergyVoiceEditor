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

/// Runtime signals needed to build the provider catalogue. Kept separate from
/// Tauri handles so the card list can be unit-tested.
#[derive(Clone, Debug)]
pub struct ProviderSignals {
    pub worker_running: bool,
    pub singing_ready: bool,
    pub cloud_allowed: bool,
    pub elevenlabs_key: bool,
    pub azure_key: bool,
    pub google_key: bool,
    pub azure_region_set: bool,
    pub kokoro_ready: bool,
    pub silero_ready: bool,
}

fn cloud_provider_card(
    id: &str,
    name: &str,
    cloud_allowed: bool,
    has_key: bool,
    extra_missing: Option<&str>,
    ready_hint: &str,
) -> VoiceProviderInfo {
    let configured = has_key && extra_missing.is_none();
    VoiceProviderInfo {
        id: id.into(),
        name: name.into(),
        kind: "cloud".into(),
        // These APIs are speech synthesis, NOT pitch-controlled singing.
        capabilities: vec![ProviderCapability::TextToSpeech],
        available: cloud_allowed,
        requires_api_key: true,
        configured,
        status_message: if !cloud_allowed {
            "Disabled in Privacy settings".into()
        } else if let Some(missing) = extra_missing {
            missing.into()
        } else if has_key {
            ready_hint.into()
        } else {
            "API key not configured (optional)".into()
        },
    }
}

fn local_free_card(id: &str, name: &str, ready: bool) -> VoiceProviderInfo {
    VoiceProviderInfo {
        id: id.into(),
        name: name.into(),
        kind: "local".into(),
        capabilities: vec![ProviderCapability::TextToSpeech],
        available: ready,
        requires_api_key: false,
        configured: ready,
        status_message: if ready {
            "Runtime detected in speech worker's Python".into()
        } else {
            "Optional runtime not installed".into()
        },
    }
}

pub fn build_providers(s: &ProviderSignals) -> Vec<VoiceProviderInfo> {
    vec![
        VoiceProviderInfo {
            id: "local-speech".into(),
            name: "Local Speech (SAPI / Piper)".into(),
            kind: "local".into(),
            capabilities: vec![ProviderCapability::TextToSpeech],
            available: true,
            requires_api_key: false,
            configured: true,
            status_message: if s.worker_running {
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
            available: s.singing_ready,
            requires_api_key: false,
            configured: s.singing_ready,
            status_message: if s.singing_ready {
                "Model verified".into()
            } else {
                "Optional singing runtime not installed".into()
            },
        },
        cloud_provider_card(
            "elevenlabs",
            "ElevenLabs (Cloud TTS · BYOK)",
            s.cloud_allowed,
            s.elevenlabs_key,
            None,
            "API key stored in OS credential vault",
        ),
        cloud_provider_card(
            "azure-speech",
            "Microsoft Azure AI Speech (Cloud TTS · BYOK)",
            s.cloud_allowed,
            s.azure_key,
            (!s.azure_region_set).then_some("Azure region not set"),
            "API key stored in OS credential vault · region set",
        ),
        cloud_provider_card(
            "google-gemini-tts",
            "Google Gemini TTS (Cloud · BYOK)",
            s.cloud_allowed,
            s.google_key,
            None,
            "API key stored in OS credential vault",
        ),
        local_free_card("kokoro-tts", "Kokoro TTS (Local · free)", s.kokoro_ready),
        local_free_card("silero-tts", "Silero TTS (Local · free)", s.silero_ready),
    ]
}

pub fn collect_providers(
    app: &AppHandle,
    worker_running: bool,
    singing_ready: bool,
) -> Vec<VoiceProviderInfo> {
    let stored = app
        .path()
        .app_config_dir()
        .ok()
        .and_then(|d| settings::load_from(&d.join("settings.json")).ok());
    let cloud_allowed = stored
        .as_ref()
        .map(|s| s.privacy.allow_cloud_providers)
        .unwrap_or(true);
    let azure_region_set = stored
        .as_ref()
        .and_then(|s| s.voice_providers.azure_region.as_deref())
        .is_some_and(|r| !r.trim().is_empty());
    let signals = ProviderSignals {
        worker_running,
        singing_ready,
        cloud_allowed,
        elevenlabs_key: credentials::has_key_for("elevenlabs"),
        azure_key: credentials::has_key_for("azure-speech"),
        google_key: credentials::has_key_for("google-gemini-tts"),
        azure_region_set,
        kokoro_ready: probe_python_module("kokoro").0,
        silero_ready: probe_python_module("torch").0,
    };
    build_providers(&signals)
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

/// Checks whether a Python module is importable in the speech worker's interpreter.
fn probe_python_module(module: &str) -> (bool, String) {
    let exe = std::env::var("ENERGY_PYTHON").unwrap_or_else(|_| "python".into());
    let mut cmd = Command::new(&exe);
    cmd.args(["-c", &format!("import {module}; print(getattr({module}, '__file__', 'ok'))")]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    match cmd.output() {
        Ok(out) if out.status.success() => (true, format!("{module} available")),
        Ok(_) => (false, format!("{module} is not importable")),
        Err(err) => (false, format!("Python not found ({exe}): {err}")),
    }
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

    fn signals() -> ProviderSignals {
        ProviderSignals {
            worker_running: false,
            singing_ready: false,
            cloud_allowed: true,
            elevenlabs_key: false,
            azure_key: false,
            google_key: false,
            azure_region_set: false,
            kokoro_ready: false,
            silero_ready: false,
        }
    }

    fn find<'a>(list: &'a [VoiceProviderInfo], id: &str) -> &'a VoiceProviderInfo {
        list.iter().find(|p| p.id == id).unwrap_or_else(|| panic!("missing provider {id}"))
    }

    #[test]
    fn catalogue_contains_all_sound_services() {
        let list = build_providers(&signals());
        let ids: Vec<&str> = list.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "local-speech",
                "local-singing",
                "elevenlabs",
                "azure-speech",
                "google-gemini-tts",
                "kokoro-tts",
                "silero-tts",
            ]
        );
        for cloud in ["elevenlabs", "azure-speech", "google-gemini-tts"] {
            let p = find(&list, cloud);
            assert_eq!(p.kind, "cloud");
            assert!(p.requires_api_key);
            assert_eq!(p.capabilities, vec![ProviderCapability::TextToSpeech]);
            assert!(!p.configured);
        }
        for local in ["kokoro-tts", "silero-tts"] {
            let p = find(&list, local);
            assert_eq!(p.kind, "local");
            assert!(!p.requires_api_key);
            assert!(!p.configured);
            assert!(!p.available);
        }
    }

    #[test]
    fn azure_requires_region_in_addition_to_key() {
        let mut s = signals();
        s.azure_key = true;
        let list = build_providers(&s);
        let azure = find(&list, "azure-speech");
        assert!(!azure.configured);
        assert!(azure.status_message.contains("region"));

        s.azure_region_set = true;
        let list = build_providers(&s);
        let azure = find(&list, "azure-speech");
        assert!(azure.configured);
        assert!(azure.available);
    }

    #[test]
    fn cloud_cards_are_disabled_when_privacy_forbids_cloud() {
        let mut s = signals();
        s.cloud_allowed = false;
        s.elevenlabs_key = true;
        s.google_key = true;
        let list = build_providers(&s);
        for id in ["elevenlabs", "azure-speech", "google-gemini-tts"] {
            let p = find(&list, id);
            assert!(!p.available);
            assert_eq!(p.status_message, "Disabled in Privacy settings");
        }
    }

    #[test]
    fn local_free_cards_reflect_runtime_detection() {
        let mut s = signals();
        s.kokoro_ready = true;
        let list = build_providers(&s);
        assert!(find(&list, "kokoro-tts").configured);
        assert!(find(&list, "kokoro-tts").available);
        assert!(!find(&list, "silero-tts").available);
    }
}
