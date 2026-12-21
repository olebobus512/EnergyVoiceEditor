use crate::commands::WorkerState;
use crate::credentials;
use crate::singing::SingingState;
use serde::Serialize;
use tauri::{AppHandle, State};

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

pub fn collect_providers(
    app: &AppHandle,
    worker_running: bool,
    singing_ready: bool,
) -> Vec<VoiceProviderInfo> {
    let elevenlabs_configured = credentials::has_key();
    let _ = app;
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
            available: true,
            requires_api_key: true,
            configured: elevenlabs_configured,
            status_message: if elevenlabs_configured {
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
