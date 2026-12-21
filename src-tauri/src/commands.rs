use crate::audio;
use crate::note_voice::NoteVoice;
use crate::effects::{self, Chain, Instance};
use crate::settings::{self, Settings};
use crate::worker::PythonWorker;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, TryLockError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

const WORKER_SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../engines/python-runtime/main.py");
/// Engines the worker should load. It skips the ones that are unavailable on this machine and only offers the
/// debug tone generator when no real speech engine has a voice.
const ENGINE_NAMES: [&str; 3] = ["sapi", "piper", "debug"];
const MAX_TEXT_LENGTH: usize = 2000;

pub type CmdResult<T> = Result<T, String>;

/// Shared handle to the single Python worker. `None` until the first synthesis-related call.
#[derive(Default)]
pub struct WorkerState(pub Arc<Mutex<Option<PythonWorker>>>);

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Voice {
    pub id: String,
    pub name: String,
    pub languages: Vec<String>,
    /// Engine that provides the voice ("sapi", "piper", "debug").
    #[serde(default)]
    pub engine: String,
    #[serde(default)]
    pub gender: String,
    #[serde(default = "default_true")]
    pub supports_pitch: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthesisResult {
    pub path: String,
    pub duration_sec: f64,
    pub sample_rate: u32,
}

fn ensure_worker<'a>(
    slot: &'a mut Option<PythonWorker>,
    app: &AppHandle,
) -> CmdResult<&'a mut PythonWorker> {
    if !slot.as_mut().is_some_and(PythonWorker::is_running) {
        let log_app = app.clone();
        let script = if cfg!(debug_assertions) {
            PathBuf::from(WORKER_SCRIPT)
        } else {
            app.path().resource_dir().map_err(|e| e.to_string())?.join("python-runtime/main.py")
        };
        let mut worker = PythonWorker::spawn(python_executable().as_str(), &script, move |line| {
            let _ = log_app.emit("worker-log", line);
        })?;
        let voices_dir = voices_root(app)?;
        worker.request(
            "init",
            json!({ "engines": ENGINE_NAMES, "voices_dir": voices_dir.to_string_lossy() }),
            |_| {},
        )?;
        *slot = Some(worker);
    }
    Ok(slot.as_mut().expect("worker was just initialized"))
}

/// Folder for user-installed voice models (`voices/piper/` inside it holds Piper models). Created on demand.
fn voices_root(app: &AppHandle) -> CmdResult<PathBuf> {
    let root = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Cannot resolve app data directory: {e}"))?
        .join("voices");
    let piper = root.join("piper");
    std::fs::create_dir_all(&piper).map_err(|e| format!("Cannot create {}: {e}", piper.display()))?;
    Ok(root)
}

#[tauri::command]
pub fn get_voices_dir(app: AppHandle) -> CmdResult<String> {
    Ok(voices_root(&app)?.join("piper").to_string_lossy().into_owned())
}

fn python_executable() -> String {
    std::env::var("ENERGY_PYTHON").unwrap_or_else(|_| "python".to_string())
}

fn generated_dir(app: &AppHandle) -> CmdResult<PathBuf> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Cannot resolve app data directory: {e}"))?
        .join("generated");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    Ok(dir)
}

fn validate_synthesis_params(text: &str, speed: f64, pitch: f64) -> CmdResult<()> {
    if text.trim().is_empty() {
        return Err("Text is empty".into());
    }
    if text.chars().count() > MAX_TEXT_LENGTH {
        return Err(format!("Text is longer than {MAX_TEXT_LENGTH} characters"));
    }
    if !(0.5..=2.0).contains(&speed) {
        return Err("Speed must be between 0.5 and 2.0".into());
    }
    if !(-12.0..=12.0).contains(&pitch) {
        return Err("Pitch must be between -12 and 12 semitones".into());
    }
    Ok(())
}

/// Only files inside the generated-audio directory with a .wav extension may be read.
fn validate_audio_path(dir: &Path, requested: &str) -> CmdResult<PathBuf> {
    let path = Path::new(requested)
        .canonicalize()
        .map_err(|e| format!("Audio file not found: {e}"))?;
    let root = dir.canonicalize().map_err(|e| e.to_string())?;
    let is_wav = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("wav"));
    if !path.starts_with(&root) || !is_wav {
        return Err("Audio path is outside the generated audio directory".into());
    }
    Ok(path)
}

fn now_millis() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

#[tauri::command]
pub async fn list_voices(
    app: AppHandle,
    state: State<'_, WorkerState>,
    refresh: Option<bool>,
) -> CmdResult<Vec<Voice>> {
    let refresh = refresh.unwrap_or(false);
    let slot = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || -> CmdResult<Vec<Voice>> {
        let mut guard = slot.lock().map_err(|_| "Worker lock poisoned".to_string())?;
        let worker = ensure_worker(&mut guard, &app)?;
        let result = worker.request("list_voices", json!({ "refresh": refresh }), |_| {})?;
        serde_json::from_value(result["voices"].clone()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn synthesize(
    app: AppHandle,
    state: State<'_, WorkerState>,
    text: String,
    voice: String,
    speed: f64,
    pitch: f64,
) -> CmdResult<SynthesisResult> {
    validate_synthesis_params(&text, speed, pitch)?;
    let output = generated_dir(&app)?.join(format!("take-{}.wav", now_millis()));
    let slot = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || -> CmdResult<SynthesisResult> {
        let mut guard = slot.lock().map_err(|_| "Worker lock poisoned".to_string())?;
        let worker = ensure_worker(&mut guard, &app)?;
        let progress_app = app.clone();
        let params = json!({
            "text": text,
            "voice": voice,
            "speed": speed,
            "pitch": pitch,
            "output_path": output.to_string_lossy(),
        });
        let result = worker.request("synthesize", params, move |event: &Value| {
            let _ = progress_app.emit("synthesis-progress", event["progress"].clone());
        })?;
        Ok(SynthesisResult {
            path: result["path"].as_str().unwrap_or_default().to_string(),
            duration_sec: result["duration_sec"].as_f64().unwrap_or_default(),
            sample_rate: result["sample_rate"].as_u64().unwrap_or_default() as u32,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn preview_note(app: AppHandle, instrument: String, midi: u8, lyric: String, sample_rate: Option<u32>, velocity: Option<f32>) -> CmdResult<Vec<f32>> {
    let preset = crate::extensions::resolve(&app, &instrument)?;
    let voice = NoteVoice::resolve(&instrument, preset.as_ref())?;
    let audio = voice.render(midi, &lyric, 0.5, sample_rate.unwrap_or(22050), velocity.unwrap_or(1.0))?;
    Ok(audio.samples)
}

#[tauri::command]
pub fn read_audio(app: AppHandle, path: String) -> CmdResult<tauri::ipc::Response> {
    let dir = generated_dir(&app)?;
    let file = validate_audio_path(&dir, &path)?;
    let bytes = std::fs::read(&file).map_err(|e| format!("Cannot read audio: {e}"))?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn read_mix_preview(app: AppHandle, path: String) -> CmdResult<tauri::ipc::Response> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = generated_dir(&app)?.join("renders").canonicalize().map_err(|e| e.to_string())?;
        let file = validate_audio_path(&root, &path)?;
        let generated = file.file_stem().and_then(|name| name.to_str()).and_then(|name| name.strip_prefix("render-"))
            .and_then(|name| name.split_once('-')).is_some_and(|(time, id)| time.parse::<u128>().is_ok() && id.parse::<u64>().is_ok());
        if file.parent() != Some(root.as_path()) || !generated {
            return Err("Invalid mix preview file".into());
        }
        let bytes = std::fs::read(&file).map_err(|e| format!("Cannot read preview: {e}"))?;
        let _ = std::fs::remove_file(&file);
        Ok(tauri::ipc::Response::new(bytes))
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn export_audio(app: AppHandle, path: String) -> CmdResult<String> {
    let source = validate_audio_path(&generated_dir(&app)?, &path)?;
    let exports = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Cannot resolve app data directory: {e}"))?
        .join("exports");
    std::fs::create_dir_all(&exports).map_err(|e| format!("Cannot create {}: {e}", exports.display()))?;
    let target = exports.join(format!("export-{}.wav", now_millis()));
    std::fs::copy(&source, &target).map_err(|e| format!("Export failed: {e}"))?;
    Ok(target.to_string_lossy().into_owned())
}

fn settings_path(app: &AppHandle) -> CmdResult<PathBuf> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("Cannot resolve config directory: {e}"))?;
    Ok(dir.join("settings.json"))
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> CmdResult<Settings> {
    settings::load_from(&settings_path(&app)?)
}

#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> CmdResult<Settings> {
    settings::save_to(&settings_path(&app)?, settings)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioInfo {
    pub path: String,
    pub duration_sec: f64,
    pub sample_rate: u32,
    pub channels: u16,
}

#[tauri::command]
pub async fn import_audio(path: String) -> CmdResult<AudioInfo> {
    if !path.to_lowercase().ends_with(".wav") {
        return Err("Only WAV files can be imported for now".into());
    }
    tauri::async_runtime::spawn_blocking(move || -> CmdResult<AudioInfo> {
        let audio = audio::read_wav(Path::new(&path))?;
        Ok(AudioInfo {
            duration_sec: audio.duration_sec(),
            sample_rate: audio.sample_rate,
            channels: audio.channels,
            path,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Waveform {
    duration_sec: f64,
    peaks: Vec<[f32; 2]>,
}

type WaveformCacheKey = (PathBuf, u64, u128);

fn waveform_cache() -> &'static Mutex<std::collections::HashMap<WaveformCacheKey, Waveform>> {
    static CACHE: std::sync::OnceLock<Mutex<std::collections::HashMap<WaveformCacheKey, Waveform>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

#[tauri::command]
pub async fn audio_waveform(app: AppHandle, path: String) -> CmdResult<Waveform> {
    if !path.to_lowercase().ends_with(".wav") {
        return Err("Only WAV files are supported".into());
    }
    let cache_limit = app
        .path()
        .app_config_dir()
        .ok()
        .and_then(|d| settings::load_from(&d.join("settings.json")).ok())
        .map(|s| s.performance.waveform_cache_limit as usize)
        .unwrap_or(256);
    tauri::async_runtime::spawn_blocking(move || {
        let p = Path::new(&path);
        let canon = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
        let cache_key = std::fs::metadata(&canon).ok().map(|m| {
            let modified = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis())
                .unwrap_or(0);
            (canon.clone(), m.len(), modified)
        });
        if let Some(key) = &cache_key {
            if let Ok(cache) = waveform_cache().lock() {
                if let Some(hit) = cache.get(key) {
                    return Ok(hit.clone());
                }
            }
        }
        let audio = audio::read_wav(&canon)?;
        let channels = usize::from(audio.channels.max(1));
        let frames = audio.samples.len() / channels;
        let bins = frames.min(2048);
        let mut peaks = Vec::with_capacity(bins);
        for bin in 0..bins {
            let start = bin * frames / bins * channels;
            let end = (bin + 1) * frames / bins * channels;
            let mut low = 0.0_f32;
            let mut high = 0.0_f32;
            for sample in &audio.samples[start..end] {
                if sample.is_finite() {
                    low = low.min(*sample);
                    high = high.max(*sample);
                }
            }
            peaks.push([low.clamp(-1.0, 1.0), high.clamp(-1.0, 1.0)]);
        }
        let waveform = Waveform { duration_sec: audio.duration_sec(), peaks };
        if let Some(key) = cache_key {
            if let Ok(mut cache) = waveform_cache().lock() {
                if cache.len() > cache_limit {
                    cache.clear();
                }
                cache.insert(key, waveform.clone());
            }
        }
        Ok(waveform)
    }).await.map_err(|e| e.to_string())?
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderClip {
    pub path: String,
    pub start: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderTrack {
    #[serde(default)]
    pub effects: Option<Chain>,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub instrument: String,
    pub volume: f32,
    pub pan: f32,
    pub clips: Vec<RenderClip>,
    #[serde(default)]
    pub notes: Vec<RenderNote>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderNote {
    pub midi: u8,
    #[serde(default = "full_velocity")]
    pub velocity: f32,
    pub lyric: String,
    pub start: f64,
    pub duration: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderRequest {
    pub sample_rate: u32,
    pub channels: u16,
    pub bit_depth: u16,
    pub from_sec: f64,
    pub tracks: Vec<RenderTrack>,
    #[serde(default)]
    pub master_effects: Chain,
    #[serde(default = "default_master_volume")]
    pub master_volume: f32,
    #[serde(default = "default_tempo")]
    pub tempo: f32,
    #[serde(default = "default_include_tails")]
    pub include_tails: bool,
    pub monitor: Option<audio::Monitor>,
    #[serde(default)]
    pub include_mixer_meters: bool,
    /// Target WAV file for exports. `None` renders a preview into the generated-audio folder.
    pub output: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderResult {
    pub path: String,
    pub duration_sec: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meters: Option<audio::MeterTimeline>,
}

fn default_master_volume() -> f32 { 1.0 }
fn full_velocity() -> f32 { 1.0 }
fn default_tempo() -> f32 { 120.0 }
fn default_include_tails() -> bool { true }

const MAX_TRACKS: usize = 64;
const MAX_CLIPS: usize = 2000;

fn validate_render(request: &RenderRequest) -> CmdResult<()> {
    if !(8000..=192_000).contains(&request.sample_rate) {
        return Err("Sample rate must be between 8000 and 192000 Hz".into());
    }
    if request.channels != 1 && request.channels != 2 {
        return Err("Channels must be 1 (mono) or 2 (stereo)".into());
    }
    if request.bit_depth != 16 && request.bit_depth != 24 && request.bit_depth != 32 {
        return Err("Bit depth must be 16, 24 or 32".into());
    }
    if !request.from_sec.is_finite() || request.from_sec < 0.0 {
        return Err("Render start must be a non-negative time".into());
    }
    if request.tracks.len() > MAX_TRACKS {
        return Err(format!("Too many tracks (max {MAX_TRACKS})"));
    }
    if !(0.0..=1.0).contains(&request.master_volume) || !(1.0..=1000.0).contains(&request.tempo) {
        return Err("Invalid master level or project tempo".into());
    }
    request.master_effects.validate()?;
    let clip_count: usize = request.tracks.iter().map(|track| track.clips.len()).sum();
    if clip_count > MAX_CLIPS {
        return Err(format!("Too many clips (max {MAX_CLIPS})"));
    }
    let note_count: usize = request.tracks.iter().map(|track| track.notes.len()).sum();
    let note_seconds: f64 = request.tracks.iter().flat_map(|track| &track.notes).map(|note| note.duration).sum();
    if crate::note_stream::supports(request) {
        if note_count > 100_000 || note_seconds * f64::from(request.sample_rate) > 512_000_000.0 {
            return Err("Note render exceeds the event or synthesis-work budget".into());
        }
    } else if note_count > MAX_CLIPS || !note_seconds.is_finite() || note_seconds > 600.0 {
        return Err("Too many notes or total note duration exceeds 600 seconds".into());
    }
    for track in &request.tracks {
        if let Some(effects) = &track.effects {
            effects.validate()?;
        }
        if !(0.0..=2.0).contains(&track.volume) || !(-1.0..=1.0).contains(&track.pan) {
            return Err("Track volume must be 0..2 and pan -1..1".into());
        }
        for clip in &track.clips {
            if !clip.start.is_finite() || clip.start < 0.0 {
                return Err("Clip start must be a non-negative time".into());
            }
            if !clip.path.to_lowercase().ends_with(".wav") {
                return Err(format!("Clip is not a WAV file: {}", clip.path));
            }
        }
        for note in &track.notes {
            if note.midi > 127 || !(0.0..=1.0).contains(&note.velocity) || !note.start.is_finite() || !(0.0..=3600.0).contains(&note.start)
                || !note.duration.is_finite() || !(0.01..=60.0).contains(&note.duration)
                || note.start + note.duration > 3600.0 || note.lyric.chars().count() > 100 {
                return Err("Invalid note timing, pitch or lyric".into());
            }
        }
    }
    if let Some(output) = &request.output {
        if !output.to_lowercase().ends_with(".wav") {
            return Err("Exports must be WAV files".into());
        }
    }
    Ok(())
}

#[tauri::command]
pub fn fx_eq_response(effect: Instance, sample_rate: u32) -> CmdResult<Vec<f64>> {
    effects::eq_response(&effect, sample_rate)
}

#[tauri::command]
pub async fn render_mix(app: AppHandle, request: RenderRequest) -> CmdResult<RenderResult> {
    validate_render(&request)?;
    let output = match &request.output {
        Some(path) => PathBuf::from(path),
        None => {
            let dir = generated_dir(&app)?.join("renders");
            std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
            static RENDER_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let id = RENDER_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            dir.join(format!("render-{}-{id}.wav", now_millis()))
        }
    };
    tauri::async_runtime::spawn_blocking(move || -> CmdResult<RenderResult> {
        if crate::note_stream::supports(&request) {
            let presets = request.tracks.iter().map(|t| crate::extensions::resolve(&app, &t.instrument))
                .collect::<Result<Vec<_>, _>>()?;
            let duration_sec = crate::note_stream::render(&request, &presets, &output)?;
            return Ok(RenderResult { path: output.to_string_lossy().into_owned(), duration_sec, meters: None });
        }
        let mut tracks = Vec::with_capacity(request.tracks.len());
        for track in request.tracks {
            let plugin = crate::extensions::resolve(&app, &track.instrument)?;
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
                        audio: voice.render(note.midi, &note.lyric, note.duration, request.sample_rate, note.velocity)?,
                        start: note.start,
                    });
                }
            }
            tracks.push(audio::MixTrack {
                id: track.id,
                volume: track.volume,
                pan: track.pan,
                clips,
                effects: track.effects.unwrap_or_default(),
            });
        }
        let (mixed, meters) = audio::mix(&tracks, &audio::MixOptions {
            rate: request.sample_rate,
            channels: request.channels,
            from: request.from_sec,
            tempo: request.tempo,
            include_tails: request.include_tails,
            master_volume: request.master_volume,
            master_effects: &request.master_effects,
            monitor: request.monitor.as_ref(),
            include_mixer_meters: request.include_mixer_meters,
        })?;
        audio::write_wav(&output, &mixed, request.bit_depth)?;
        Ok(RenderResult {
            path: output.to_string_lossy().into_owned(),
            duration_sec: mixed.duration_sec(),
            meters,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub engine_running: bool,
}

#[tauri::command]
pub fn get_app_info(app: AppHandle, state: State<'_, WorkerState>) -> CmdResult<AppInfo> {
    let engine_running = state.0.lock().map(|guard| guard.is_some()).unwrap_or(false);
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        engine_running,
    })
}

/// Stops the Python worker. Waits briefly for a running synthesis to release the lock, then gives up
/// instead of blocking: the app must always be able to exit.
pub fn shutdown_worker(state: &WorkerState) {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match state.0.try_lock() {
            Ok(mut guard) => {
                if let Some(worker) = guard.as_mut() {
                    worker.shutdown();
                }
                *guard = None;
                return;
            }
            Err(TryLockError::Poisoned(poisoned)) => {
                *poisoned.into_inner() = None;
                return;
            }
            Err(TryLockError::WouldBlock) => {
                if Instant::now() >= deadline {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

/// Quits the application. Closing the window is not enough on its own: the window API needs extra permissions,
/// while this goes through the normal exit path, which stops the Python worker and the console shell.
pub fn voices_dir_path(app: &AppHandle) -> Option<PathBuf> {
    if let Ok(env_dir) = std::env::var("ENERGY_VOICES_DIR") {
        let p = PathBuf::from(env_dir);
        if !p.as_os_str().is_empty() { return Some(p); }
    }
    if cfg!(debug_assertions) {
        Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../engines/python-runtime/voices"))
    } else {
        app.path().app_data_dir().ok().map(|d| d.join("voices"))
    }
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = std::fs::read_dir(dir) else { return 0; };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            total += entry.metadata().map(|m| m.len()).unwrap_or(0);
        } else if path.is_dir() {
            total += dir_size_bytes(&path);
        }
    }
    total
}

fn clear_dir_files(dir: &Path) -> (usize, u64) {
    let mut removed = 0usize;
    let mut freed = 0u64;
    let Ok(entries) = std::fs::read_dir(dir) else { return (0, 0); };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if std::fs::remove_file(&path).is_ok() {
                removed += 1;
                freed += len;
            }
        }
    }
    (removed, freed)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageStats {
    pub renders_cache_bytes: u64,
    pub singing_cache_bytes: u64,
    pub speech_generated_bytes: u64,
    pub elevenlabs_cache_bytes: u64,
    pub autosave_bytes: u64,
    pub total_cache_bytes: u64,
    pub config_dir: String,
    pub data_dir: String,
    pub voices_dir: String,
    pub voicebanks_dir: String,
    pub cpu_cores: usize,
    pub memory_rss_mb: Option<f64>,
}

#[cfg(windows)]
fn current_rss_mb() -> Option<f64> {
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
        let mut c = std::mem::zeroed::<ProcessMemoryCounters>();
        c.cb = std::mem::size_of::<ProcessMemoryCounters>() as u32;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) != 0 {
            Some(c.working_set_size as f64 / (1024.0 * 1024.0))
        } else {
            None
        }
    }
}

#[cfg(not(windows))]
fn current_rss_mb() -> Option<f64> { None }

#[tauri::command]
pub async fn get_storage_stats(app: AppHandle) -> CmdResult<StorageStats> {
    let config_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let voices = voices_dir_path(&app).unwrap_or_else(|| data_dir.join("voices"));
    let voicebanks = data_dir.join("voicebanks");
    tauri::async_runtime::spawn_blocking(move || {
        let generated = data_dir.join("generated");
        let renders = dir_size_bytes(&generated.join("renders"));
        let singing = dir_size_bytes(&generated.join("singing"));
        let el = dir_size_bytes(&generated.join("elevenlabs-cache"));
        let speech = generated
            .read_dir()
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|e| e.path().is_file())
                    .map(|e| e.metadata().map(|m| m.len()).unwrap_or(0))
                    .sum::<u64>()
            })
            .unwrap_or(0);
        let autosave = std::fs::metadata(data_dir.join("autosave.json")).map(|m| m.len()).unwrap_or(0);
        let total = renders + singing + el + speech + autosave;
        let cpu_cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        Ok(StorageStats {
            renders_cache_bytes: renders,
            singing_cache_bytes: singing,
            speech_generated_bytes: speech,
            elevenlabs_cache_bytes: el,
            autosave_bytes: autosave,
            total_cache_bytes: total,
            config_dir: config_dir.to_string_lossy().into_owned(),
            data_dir: data_dir.to_string_lossy().into_owned(),
            voices_dir: voices.to_string_lossy().into_owned(),
            voicebanks_dir: voicebanks.to_string_lossy().into_owned(),
            cpu_cores,
            memory_rss_mb: current_rss_mb(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearCachesResult {
    pub removed_files: usize,
    pub freed_bytes: u64,
}

#[tauri::command]
pub async fn clear_app_caches(app: AppHandle) -> CmdResult<ClearCachesResult> {
    let generated = app.path().app_data_dir().map_err(|e| e.to_string())?.join("generated");
    tauri::async_runtime::spawn_blocking(move || {
        let mut removed_files = 0usize;
        let mut freed_bytes = 0u64;
        for sub in ["renders", "singing", "elevenlabs-cache"] {
            let (r, f) = clear_dir_files(&generated.join(sub));
            removed_files += r;
            freed_bytes += f;
        }
        if let Ok(mut cache) = waveform_cache().lock() {
            cache.clear();
        }
        Ok(ClearCachesResult { removed_files, freed_bytes })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_url: String,
    pub message: String,
}

#[tauri::command]
pub async fn check_for_updates(app: AppHandle) -> CmdResult<UpdateCheckResult> {
    let current_version = app.package_info().version.to_string();
    let allowed = app
        .path()
        .app_config_dir()
        .ok()
        .and_then(|d| settings::load_from(&d.join("settings.json")).ok())
        .map(|s| s.privacy.allow_update_checks)
        .unwrap_or(false);
    if !allowed {
        return Err("UPDATE_CHECKS_DISABLED: Enable update checks in Privacy settings first.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let fallback_url = "https://github.com/olebobus512/EnergyVoiceEditor/releases".to_string();
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(8))
            .user_agent(format!("EnergyVoiceEditor/{current_version}"))
            .build()
            .map_err(|e| e.to_string())?;
        let resp = client
            .get("https://api.github.com/repos/olebobus512/EnergyVoiceEditor/releases/latest")
            .send()
            .map_err(|e| format!("Network error checking updates: {e}"))?;
        if resp.status().as_u16() == 404 {
            return Ok(UpdateCheckResult {
                current_version,
                latest_version: None,
                update_available: false,
                release_url: fallback_url,
                message: "No published GitHub releases found yet.".into(),
            });
        }
        if !resp.status().is_success() {
            return Err(format!("GitHub API returned HTTP {}", resp.status().as_u16()));
        }
        let raw = resp.bytes().map_err(|e| e.to_string())?;
        let body: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        let tag = body["tag_name"].as_str().map(|s| s.trim_start_matches('v').to_string());
        let url = body["html_url"].as_str().map(String::from).unwrap_or(fallback_url);
        let update_available = tag.as_deref().is_some_and(|latest| latest != current_version);
        let message = match &tag {
            Some(latest) if update_available => format!("Update available: v{latest}"),
            Some(latest) => format!("You are up to date (v{latest})."),
            None => "Could not determine latest version.".into(),
        };
        Ok(UpdateCheckResult {
            current_version,
            latest_version: tag,
            update_available,
            release_url: url,
            message,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn exit_app(app: AppHandle) {
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_synthesis_params() {
        assert!(validate_synthesis_params("", 1.0, 0.0).is_err());
        assert!(validate_synthesis_params("hi", 3.0, 0.0).is_err());
        assert!(validate_synthesis_params("hi", 1.0, 20.0).is_err());
        assert!(validate_synthesis_params(&"a".repeat(2001), 1.0, 0.0).is_err());
        assert!(validate_synthesis_params("hi", 1.0, 0.0).is_ok());
    }

    #[test]
    fn audio_path_must_be_wav_inside_generated_dir() {
        let base = std::env::temp_dir().join(format!("eve-test-{}", now_millis()));
        let inside = base.join("generated");
        std::fs::create_dir_all(&inside).unwrap();
        let wav = inside.join("take.wav");
        let txt = inside.join("notes.txt");
        std::fs::write(&wav, b"RIFF").unwrap();
        std::fs::write(&txt, b"x").unwrap();
        let outside = base.join("secret.wav");
        std::fs::write(&outside, b"RIFF").unwrap();

        assert!(validate_audio_path(&inside, wav.to_str().unwrap()).is_ok());
        assert!(validate_audio_path(&inside, txt.to_str().unwrap()).is_err());
        assert!(validate_audio_path(&inside, outside.to_str().unwrap()).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
