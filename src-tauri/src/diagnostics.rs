use crate::audio_device::{discover_output_devices, AudioDeviceInfo};
use crate::commands::WorkerState;
use crate::export::ffmpeg_path;
use crate::plugins::{plugin_list, InstalledPlugin};
use crate::settings::{load_from, Settings};
use crate::singing::SingingState;
use crate::voice_provider::{list_voice_providers, VoiceProviderInfo};
use serde::Serialize;
use std::process::Command;
use tauri::{AppHandle, Manager, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsReport {
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub memory_rss_mb: Option<f64>,
    pub python_executable: String,
    pub python_version: Option<String>,
    pub speech_worker_running: bool,
    pub ffmpeg_available: bool,
    pub settings: Settings,
    pub audio_devices: Vec<AudioDeviceInfo>,
    pub voice_providers: Vec<VoiceProviderInfo>,
    pub plugins: Vec<InstalledPlugin>,
}

#[cfg(windows)]
fn process_rss_mb() -> Option<f64> {
    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut ProcessMemoryCounters, cb: u32) -> i32;
    }
    unsafe {
        let mut counters = std::mem::zeroed::<ProcessMemoryCounters>();
        counters.cb = std::mem::size_of::<ProcessMemoryCounters>() as u32;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) != 0 {
            Some(counters.working_set_size as f64 / (1024.0 * 1024.0))
        } else {
            None
        }
    }
}

#[cfg(not(windows))]
fn process_rss_mb() -> Option<f64> {
    None
}

fn detect_python_version(exe: &str) -> Option<String> {
    let mut cmd = Command::new(exe);
    cmd.arg("--version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    let text = if out.stdout.is_empty() {
        String::from_utf8_lossy(&out.stderr).into_owned()
    } else {
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let trimmed = text.trim();
    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
}

#[tauri::command]
pub async fn get_diagnostics(
    app: AppHandle,
    worker: State<'_, WorkerState>,
    singing: State<'_, SingingState>,
) -> Result<DiagnosticsReport, String> {
    let speech_worker_running = worker.0.try_lock().map(|g| g.is_some()).unwrap_or(false);
    let voice_providers = list_voice_providers(app.clone(), worker, singing);
    let plugins = plugin_list(app.clone()).unwrap_or_default();
    let settings_path = app
        .path()
        .app_config_dir()
        .map_err(|e| e.to_string())?
        .join("settings.json");
    let settings = load_from(&settings_path).unwrap_or_default();
    let app_version = app.package_info().version.to_string();

    tauri::async_runtime::spawn_blocking(move || {
        let py = std::env::var("ENERGY_PYTHON").unwrap_or_else(|_| "python".into());
        let python_version = detect_python_version(&py);
        let audio_devices = discover_output_devices();
        Ok(DiagnosticsReport {
            app_version,
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            memory_rss_mb: process_rss_mb(),
            python_executable: py,
            python_version,
            speech_worker_running,
            ffmpeg_available: ffmpeg_path().is_some(),
            settings,
            audio_devices,
            voice_providers,
            plugins,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}
