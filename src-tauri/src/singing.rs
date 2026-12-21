//! Single independently supervised singing job. Never holds the speech-worker lock.
use crate::{audio, vocal::SingingScore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{io::{BufRead, BufReader, Read, Write}, path::{Path, PathBuf}, process::{Child, Command, Stdio}, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc}, time::{Duration, Instant}};
use tauri::{AppHandle, Emitter, Manager, State};

const MODEL_ASSETS: &str = include_str!("../../engines/singing/model-assets.json");
const DEADLINE: Duration = Duration::from_secs(300);
const MAX_EVENT_BYTES: usize = 512 * 1024;

#[derive(Default)]
pub struct SingingState(Arc<Mutex<Option<Arc<Job>>>>);
struct Job { id: String, cancelled: AtomicBool, child: Mutex<Option<Child>> }
impl Job {
    fn stop(&self) {
        self.cancelled.store(true, Ordering::Release);
        if let Ok(mut slot) = self.child.lock() {
            if let Some(child) = slot.as_mut() { let _ = child.kill(); let _ = child.wait(); }
        }
    }
}
struct Cleanup { slot: Arc<Mutex<Option<Arc<Job>>>>, job: Arc<Job> }
impl Drop for Cleanup {
    fn drop(&mut self) {
        self.job.stop();
        if let Ok(mut slot) = self.slot.lock() {
            if slot.as_ref().is_some_and(|j| Arc::ptr_eq(j, &self.job)) { *slot = None; }
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingingStatus { root: String, ready: bool, backend: String, mode: String, languages: Vec<String>, sample_rate: u32, provider: String }

fn script(app: &AppHandle) -> Result<PathBuf, String> {
    if cfg!(debug_assertions) { Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../engines/singing/backend.py")) }
    else { Ok(app.path().resource_dir().map_err(|e| e.to_string())?.join("singing/backend.py")) }
}
fn python(root: &Path) -> PathBuf {
    root.join(if cfg!(windows) { "venv/Scripts/python.exe" } else { "venv/bin/python" })
}
fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_config_dir().map_err(|e| e.to_string())?.join("singing-root.json"))
}
fn root(app: &AppHandle) -> Result<PathBuf, String> {
    if let Ok(value) = std::env::var("ENERGY_SINGING_HOME") { return Ok(PathBuf::from(value)); }
    if let Ok(data) = std::fs::read(config_path(app)?) {
        return serde_json::from_slice::<String>(&data).map(PathBuf::from).map_err(|e| e.to_string());
    }
    if cfg!(debug_assertions) { Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.local/singing")) }
    else { Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("singing")) }
}
fn ready(root: &Path) -> bool {
    python(root).is_file() && serde_json::from_str::<std::collections::BTreeMap<String, String>>(MODEL_ASSETS)
        .is_ok_and(|assets| !assets.is_empty() && assets.keys().all(|file| root.join(file).is_file()))
}
pub fn singing_status_inner(app: &AppHandle) -> Option<bool> {
    let root = root(app).ok()?;
    let script_ok = script(app).map(|p| p.is_file()).unwrap_or(false);
    Some(ready(&root) && script_ok)
}

pub fn singing_root_string(app: &AppHandle) -> Option<String> {
    root(app).ok().map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn singing_onnx_providers(app: AppHandle) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root_path = root(&app).ok();
        if let Some(root_dir) = root_path {
            let py = python(&root_dir);
            if py.is_file() {
                let mut cmd = Command::new(&py);
                cmd.args(["-c", "import json, onnxruntime as ort; print(json.dumps(ort.get_available_providers()))"]);
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000);
                }
                if let Ok(out) = cmd.output() {
                    if out.status.success() {
                        if let Ok(list) = serde_json::from_slice::<Vec<String>>(&out.stdout) {
                            if !list.is_empty() {
                                return Ok(list);
                            }
                        }
                    }
                }
            }
        }
        Ok(vec!["CPUExecutionProvider".into()])
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn singing_status(app: AppHandle) -> Result<SingingStatus, String> {
    let root = root(&app)?;
    Ok(SingingStatus { ready: ready(&root) && script(&app)?.is_file(), root: root.to_string_lossy().into_owned(),
        backend: "Qixuan 2.7 / DiffSinger ONNX".into(), mode: "singing".into(), languages: vec!["en".into()],
        sample_rate: 44100, provider: "CPU".into() })
}
#[tauri::command]
pub fn singing_configure(app: AppHandle, path: String) -> Result<SingingStatus, String> {
    if std::env::var_os("ENERGY_SINGING_HOME").is_some() { return Err("ENERGY_SINGING_HOME overrides the runtime folder".into()); }
    let path = Path::new(&path).canonicalize().map_err(|e| e.to_string())?;
    if !ready(&path) { return Err("RUNTIME_MISSING: choose the singing folder containing venv and models".into()); }
    let config = config_path(&app)?;
    std::fs::create_dir_all(config.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&config, serde_json::to_vec(&path.to_string_lossy()).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    singing_status(app)
}
// The UI can request only the shipped installer and the application's own model folder.
static INSTALLATION: Mutex<()> = Mutex::new(());

#[tauri::command]
pub async fn singing_install(app: AppHandle) -> Result<SingingStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = INSTALLATION.try_lock().map_err(|_| "INSTALL_BUSY".to_string())?;
        if singing_status(app.clone())?.ready { return singing_status(app); }
        if std::env::var_os("ENERGY_SINGING_HOME").is_some() {
            return Err("ENERGY_SINGING_HOME overrides the installation folder".into());
        }
        let installer = if cfg!(debug_assertions) {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/setup_singing.py")
        } else {
            app.path().resource_dir().map_err(|e| e.to_string())?.join("tools/setup_singing.py")
        };
        let target = app.path().app_data_dir().map_err(|e| e.to_string())?.join("singing");
        let mut command = Command::new(if cfg!(windows) { "py" } else { "python3.12" });
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.arg("-3.12").creation_flags(0x08000000);
        }
        command.arg("-I").arg(installer).arg("--root").arg(&target)
            .env("PYTHONUTF8", "1")
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|e| format!("PYTHON: {e}"))?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let log_app = app.clone();
        let out_handle = std::thread::spawn(move || {
            if let Some(stream) = stdout {
                let reader = BufReader::new(stream);
                for line in reader.lines().map_while(Result::ok) {
                    if let Some(json_str) = line.strip_prefix("EVE_PROGRESS:") {
                        if let Ok(val) = serde_json::from_str::<Value>(json_str) {
                            let _ = log_app.emit("singing-install-progress", val);
                        }
                    } else if !line.trim().is_empty() {
                        let _ = log_app.emit("worker-log", line);
                    }
                }
            }
        });
        let err_lines = std::thread::spawn(move || {
            let mut lines = Vec::new();
            if let Some(stream) = stderr {
                let reader = BufReader::new(stream);
                for line in reader.lines().map_while(Result::ok) {
                    lines.push(line);
                }
            }
            lines
        });
        let status = child.wait().map_err(|e| e.to_string())?;
        let _ = out_handle.join();
        let stderr_lines = err_lines.join().unwrap_or_default();
        if !status.success() {
            return Err(stderr_lines.into_iter().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"));
        }
        singing_configure(app, target.to_string_lossy().into_owned())
    }).await.map_err(|e| e.to_string())?
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct VocalParameterSpec {
    pub id: String,
    pub min: f32,
    pub max: f32,
    pub default_value: f32,
    pub step: f32,
    pub unit: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SingingModelInfo {
    pub id: String,
    pub name: String,
    pub engine: String,
    pub provider_id: String,
    pub languages: Vec<String>,
    pub size_bytes: u64,
    pub installed: bool,
    pub status: String,
    pub license: String,
    pub license_url: String,
    pub vocoder_license_url: String,
    pub sample_rate: u32,
    pub root: String,
    pub supported_parameters: Vec<VocalParameterSpec>,
    pub unsupported_reason: Option<String>,
}

fn qixuan_parameters() -> Vec<VocalParameterSpec> {
    vec![
        VocalParameterSpec { id: "pitch".into(), min: -12.0, max: 12.0, default_value: 0.0, step: 0.5, unit: "st".into() },
        VocalParameterSpec { id: "vibrato".into(), min: 0.0, max: 1.0, default_value: 0.0, step: 0.01, unit: "%".into() },
        VocalParameterSpec { id: "breathiness".into(), min: -1.0, max: 1.0, default_value: 0.0, step: 0.02, unit: "%".into() },
        VocalParameterSpec { id: "energy".into(), min: -1.0, max: 1.0, default_value: 0.0, step: 0.02, unit: "%".into() },
        VocalParameterSpec { id: "gender".into(), min: -1.0, max: 1.0, default_value: 0.0, step: 0.02, unit: "%".into() },
        VocalParameterSpec { id: "phonemeTiming".into(), min: 0.5, max: 2.0, default_value: 1.0, step: 0.02, unit: "×".into() },
    ]
}

#[tauri::command]
pub fn singing_list_models(app: AppHandle) -> Result<Vec<SingingModelInfo>, String> {
    let root_path = root(&app)?;
    let is_ready = ready(&root_path) && script(&app)?.is_file();
    let mut models = vec![SingingModelInfo {
        id: "diffsinger:qixuan-2.7".into(),
        name: "Qixuan 2.7".into(),
        engine: "DiffSinger ONNX".into(),
        provider_id: "local-singing".into(),
        languages: vec!["en".into()],
        size_bytes: 473_468_237,
        installed: is_ready,
        status: if is_ready { "ready".into() } else { "missing".into() },
        license: "Qixuan Terms · OpenVPI CC BY-NC-SA 4.0".into(),
        license_url: "https://github.com/yqzhishen/qixuan-diffsinger".into(),
        vocoder_license_url: "https://openvpi.github.io/vocoders/".into(),
        sample_rate: 44100,
        root: root_path.to_string_lossy().into_owned(),
        supported_parameters: qixuan_parameters(),
        unsupported_reason: None,
    }];
    if let Ok(app_data) = app.path().app_data_dir() {
        if let Ok(store) = crate::evbank::store::VoicebankStore::new(app_data.join("voicebanks")) {
            for bank in store.list() {
                if bank.synthesis_types.iter().any(|t| t.eq_ignore_ascii_case("singing")) || bank.usable_backends.is_empty() {
                    let has_backend = !bank.usable_backends.is_empty();
                    models.push(SingingModelInfo {
                        id: format!("evbank:{}", bank.id),
                        name: bank.name,
                        engine: bank.supported_backends.first().cloned().unwrap_or_else(|| "evbank".into()),
                        provider_id: "evbank".into(),
                        languages: bank.languages,
                        size_bytes: bank.size_bytes,
                        installed: true,
                        status: if has_backend { "ready".into() } else { "unsupported".into() },
                        license: bank.license.as_ref().map(|l| l.name.clone()).unwrap_or_default(),
                        license_url: bank.license.and_then(|l| l.url).unwrap_or_default(),
                        vocoder_license_url: String::new(),
                        sample_rate: 44100,
                        root: bank.path,
                        supported_parameters: vec![],
                        unsupported_reason: if has_backend { None } else { Some("No compatible singing backend in this version yet.".into()) },
                    });
                }
            }
        }
    }
    Ok(models)
}

#[tauri::command]
pub async fn singing_update(app: AppHandle) -> Result<SingingStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = INSTALLATION.try_lock().map_err(|_| "INSTALL_BUSY".to_string())?;
        if std::env::var_os("ENERGY_SINGING_HOME").is_some() {
            return Err("ENERGY_SINGING_HOME overrides the installation folder".into());
        }
        let installer = if cfg!(debug_assertions) {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/setup_singing.py")
        } else {
            app.path().resource_dir().map_err(|e| e.to_string())?.join("tools/setup_singing.py")
        };
        let target = root(&app)?;
        std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        let mut command = Command::new(if cfg!(windows) { "py" } else { "python3.12" });
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.arg("-3.12").creation_flags(0x08000000);
        }
        command.arg("-I").arg(installer).arg("--root").arg(&target)
            .env("PYTHONUTF8", "1")
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|e| format!("PYTHON: {e}"))?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let log_app = app.clone();
        let out_handle = std::thread::spawn(move || {
            if let Some(stream) = stdout {
                for line in BufReader::new(stream).lines().map_while(Result::ok) {
                    if let Some(json_str) = line.strip_prefix("EVE_PROGRESS:") {
                        if let Ok(val) = serde_json::from_str::<Value>(json_str) {
                            let _ = log_app.emit("singing-install-progress", val);
                        }
                    } else if !line.trim().is_empty() {
                        let _ = log_app.emit("worker-log", line);
                    }
                }
            }
        });
        let err_lines = std::thread::spawn(move || {
            stderr.map(|s| BufReader::new(s).lines().map_while(Result::ok).collect::<Vec<_>>()).unwrap_or_default()
        });
        let status = child.wait().map_err(|e| e.to_string())?;
        let _ = out_handle.join();
        let stderr_lines = err_lines.join().unwrap_or_default();
        if !status.success() {
            return Err(stderr_lines.into_iter().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"));
        }
        singing_status(app)
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn singing_uninstall(app: AppHandle) -> Result<SingingStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = INSTALLATION.try_lock().map_err(|_| "INSTALL_BUSY".to_string())?;
        if std::env::var_os("ENERGY_SINGING_HOME").is_some() {
            return Err("ENERGY_SINGING_HOME overrides the installation folder".into());
        }
        let target = root(&app)?;
        let managed = app.path().app_data_dir().map_err(|e| e.to_string())?.join("singing");
        let target_canon = target.canonicalize().unwrap_or_else(|_| target.clone());
        let managed_canon = managed.canonicalize().unwrap_or_else(|_| managed.clone());
        let is_managed = target_canon == managed_canon || target.join("installation.json").is_file();
        if !is_managed {
            return Err("Cannot uninstall an unmanaged external runtime folder".into());
        }
        for sub in ["models", "venv"] {
            let p = target.join(sub);
            if p.exists() {
                let _ = std::fs::remove_dir_all(&p);
            }
        }
        let manifest = target.join("installation.json");
        if manifest.is_file() {
            let _ = std::fs::remove_file(manifest);
        }
        if let Ok(cfg) = config_path(&app) {
            if cfg.is_file() {
                let _ = std::fs::remove_file(cfg);
            }
        }
        singing_status(app)
    }).await.map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SingingDiagnostics {
    pub python312_found: bool,
    pub python312_version: String,
    pub venv_exists: bool,
    pub packages: std::collections::BTreeMap<String, String>,
    pub assets_total: usize,
    pub assets_present: usize,
    pub missing_assets: Vec<String>,
    pub cache_files: usize,
    pub cache_bytes: u64,
    pub root: String,
    pub issues: Vec<String>,
}

#[tauri::command]
pub async fn singing_diagnose(app: AppHandle) -> Result<SingingDiagnostics, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root_path = root(&app)?;
        let mut issues = Vec::new();
        let mut py_cmd = Command::new(if cfg!(windows) { "py" } else { "python3.12" });
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            py_cmd.arg("-3.12").creation_flags(0x08000000);
        }
        let (python312_found, python312_version) = match py_cmd.arg("--version").output() {
            Ok(out) if out.status.success() => (true, String::from_utf8_lossy(&out.stdout).trim().to_string()),
            _ => {
                issues.push("Python 3.12 not found in PATH.".into());
                (false, String::new())
            }
        };
        let venv_py = python(&root_path);
        let venv_exists = venv_py.is_file();
        let mut packages = std::collections::BTreeMap::new();
        if venv_exists {
            let mut probe = Command::new(&venv_py);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                probe.creation_flags(0x08000000);
            }
            let code = "import json, importlib.metadata as m; out={}; \
for p in ['onnxruntime','numpy','PyYAML']: \
    try: out[p]=m.version(p) \
    except Exception: out[p]='missing' \
print(json.dumps(out))";
            if let Ok(out) = probe.args(["-c", code]).output() {
                if out.status.success() {
                    if let Ok(map) = serde_json::from_slice::<std::collections::BTreeMap<String, String>>(&out.stdout) {
                        for (k, v) in &map {
                            if v == "missing" {
                                issues.push(format!("Missing Python package: {k}"));
                            }
                        }
                        packages = map;
                    }
                }
            }
        } else {
            issues.push("Singing virtual environment (venv) is not installed.".into());
        }
        let expected: std::collections::BTreeMap<String, String> = serde_json::from_str(MODEL_ASSETS).unwrap_or_default();
        let assets_total = expected.len();
        let mut missing_assets = Vec::new();
        for key in expected.keys() {
            if !root_path.join(key).is_file() {
                missing_assets.push(key.clone());
            }
        }
        let assets_present = assets_total.saturating_sub(missing_assets.len());
        if !missing_assets.is_empty() {
            issues.push(format!("{} of {} model files are missing.", missing_assets.len(), assets_total));
        }
        let cache_dir = app.path().app_data_dir().map(|d| d.join("generated/singing")).unwrap_or_default();
        let mut cache_files = 0usize;
        let mut cache_bytes = 0u64;
        if let Ok(entries) = std::fs::read_dir(&cache_dir) {
            for entry in entries.flatten() {
                if let Ok(meta) = entry.metadata() {
                    if meta.is_file() {
                        cache_files += 1;
                        cache_bytes += meta.len();
                    }
                }
            }
        }
        Ok(SingingDiagnostics {
            python312_found,
            python312_version,
            venv_exists,
            packages,
            assets_total,
            assets_present,
            missing_assets,
            cache_files,
            cache_bytes,
            root: root_path.to_string_lossy().into_owned(),
            issues,
        })
    }).await.map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheClearResult {
    pub removed_files: usize,
    pub freed_bytes: u64,
}

#[tauri::command]
pub async fn singing_clear_cache(app: AppHandle) -> Result<CacheClearResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("generated/singing");
        let mut removed_files = 0usize;
        let mut freed_bytes = 0u64;
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && p.extension().is_some_and(|e| e == "wav" || e == "json") {
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    if std::fs::remove_file(&p).is_ok() {
                        removed_files += 1;
                        freed_bytes += size;
                    }
                }
            }
        }
        Ok(CacheClearResult { removed_files, freed_bytes })
    }).await.map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricCheckItem {
    pub word: String,
    pub known: bool,
    pub phonemes: Vec<String>,
    pub kind: String,
}

fn load_dict_and_inventory(root: &Path) -> Option<(std::collections::HashMap<String, Vec<String>>, std::collections::HashSet<String>)> {
    static CACHE: std::sync::OnceLock<Mutex<Option<(PathBuf, std::collections::HashMap<String, Vec<String>>, std::collections::HashSet<String>)>>> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((cached_root, dict, inv)) = guard.as_ref() {
            if cached_root == root {
                return Some((dict.clone(), inv.clone()));
            }
        }
    }
    let bank = root.join("models/qixuan/Qixuan_v2.7.0_DiffSinger_OpenUtau");
    let dict_raw = std::fs::read_to_string(bank.join("dsdur/dsdict-en.yaml")).ok()?;
    let inv_raw = std::fs::read_to_string(bank.join("0101_qixuan_muon1_acoustic.phonemes.json")).ok()?;
    let inv_map: std::collections::HashMap<String, Value> = serde_json::from_str(&inv_raw).ok()?;
    let inv: std::collections::HashSet<String> = inv_map.into_keys().collect();
    let mut dict = std::collections::HashMap::new();
    // Parse OpenUtau dsdict-en.yaml entries: "- grapheme: foo\n  phonemes: [p1, p2]" or block list.
    let mut current_word: Option<String> = None;
    let mut in_phonemes = false;
    let mut current_phones: Vec<String> = Vec::new();
    let flush = |dict: &mut std::collections::HashMap<String, Vec<String>>, w: &mut Option<String>, phones: &mut Vec<String>| {
        if let Some(word) = w.take() {
            if !phones.is_empty() {
                dict.insert(word, std::mem::take(phones));
            }
        }
        phones.clear();
    };
    for raw_line in dict_raw.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if let Some(rest) = line.strip_prefix("- grapheme:").or_else(|| line.strip_prefix("grapheme:")) {
            flush(&mut dict, &mut current_word, &mut current_phones);
            let w = rest.trim().trim_matches('"').trim_matches('\'').to_lowercase();
            current_word = if w.is_empty() { None } else { Some(w) };
            in_phonemes = false;
        } else if let Some(rest) = line.strip_prefix("phonemes:") {
            let val = rest.trim();
            if val.starts_with('[') && val.ends_with(']') {
                current_phones = val[1..val.len() - 1]
                    .split(',')
                    .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                in_phonemes = false;
            } else {
                in_phonemes = true;
            }
        } else if in_phonemes {
            if let Some(item) = line.strip_prefix("- ") {
                let p = item.trim().trim_matches('"').trim_matches('\'');
                if !p.is_empty() { current_phones.push(p.to_string()); }
            } else if !line.is_empty() && !line.starts_with('#') {
                in_phonemes = false;
            }
        }
    }
    flush(&mut dict, &mut current_word, &mut current_phones);
    if dict.is_empty() {
        return None;
    }
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((root.to_path_buf(), dict.clone(), inv.clone()));
    }
    Some((dict, inv))
}

#[tauri::command]
pub fn singing_check_lyrics(app: AppHandle, words: Vec<String>) -> Result<Vec<LyricCheckItem>, String> {
    let root_path = root(&app)?;
    let Some((dict, inv)) = load_dict_and_inventory(&root_path) else {
        return Ok(vec![]);
    };
    let normalize = |p: &str| {
        let up = p.to_uppercase();
        if up == "SP" || up == "AP" { up }
        else if p.contains('/') { p.to_string() }
        else { format!("en/{}", p.to_lowercase()) }
    };
    Ok(words.into_iter().map(|word| {
        let trimmed = word.trim();
        if trimmed == "-" {
            return LyricCheckItem { word, known: true, phonemes: vec!["—".into()], kind: "melisma".into() };
        }
        let lower = trimmed.to_lowercase();
        if lower.starts_with('[') && lower.ends_with(']') {
            let phones: Vec<String> = lower[1..lower.len() - 1].split_whitespace().map(normalize).collect();
            let valid = !phones.is_empty() && phones.len() <= 32 && phones.iter().all(|p| inv.contains(p));
            let kind = if phones.iter().all(|p| p == "SP" || p == "AP") { "pause" } else { "phoneme" };
            return LyricCheckItem { word, known: valid, phonemes: phones, kind: kind.into() };
        }
        if let Some(raw_phones) = dict.get(&lower) {
            let phones: Vec<String> = raw_phones.iter().map(|p| normalize(p)).collect();
            let valid = phones.iter().all(|p| inv.contains(p));
            return LyricCheckItem { word, known: valid, phonemes: phones, kind: "word".into() };
        }
        LyricCheckItem { word, known: false, phonemes: vec![], kind: "unknown".into() }
    }).collect())
}

#[tauri::command]
pub fn singing_cancel(state: State<'_, SingingState>, job_id: String) -> Result<(), String> {
    let job = state.0.lock().map_err(|e| e.to_string())?.clone();
    if let Some(job) = job.filter(|j| j.id == job_id) { job.stop(); }
    Ok(())
}
pub fn shutdown(state: &SingingState) {
    if let Ok(slot) = state.0.lock() { if let Some(job) = slot.as_ref() { job.stop(); } }
}

// Bounded protocol reader: overlong records abort the job instead of allocating forever.
fn read_events(stream: impl Read + Send + 'static) -> mpsc::Receiver<Result<Value, String>> {
    let (tx, rx) = mpsc::sync_channel(32);
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut total = 0;
        loop {
            let mut bytes = Vec::new();
            match (&mut reader).take(MAX_EVENT_BYTES as u64 + 1).read_until(b'\n', &mut bytes) {
                Ok(0) => break,
                Ok(n) if n <= MAX_EVENT_BYTES && total + n <= 1024 * 1024 => {
                    total += n;
                    let value = serde_json::from_slice(&bytes).map_err(|e| format!("PROTOCOL: {e}"));
                    let invalid = value.is_err();
                    if tx.send(value).is_err() || invalid { break; }
                }
                _ => { let _ = tx.send(Err("PROTOCOL: output limit exceeded".into())); break; }
            }
        }
    });
    rx
}

fn supervise(job: &Job, events: mpsc::Receiver<Result<Value, String>>, mut progress: impl FnMut(Value), deadline: Duration) -> Result<Value, String> {
    let started = Instant::now();
    let mut result = None;
    loop {
        if job.cancelled.load(Ordering::Acquire) { return Err("CANCELLED".into()); }
        if started.elapsed() > deadline { job.stop(); return Err("TIMEOUT: singing exceeded its deadline".into()); }
        match events.recv_timeout(Duration::from_millis(40)) {
            Ok(value) => {
                let value = value?;
                match value["event"].as_str() {
                    Some("progress") => progress(value),
                    Some("complete") => result = Some(value),
                    Some("failed") => return Err(value["message"].as_str().unwrap_or("Singing failed").into()),
                    _ => return Err("PROTOCOL: unknown singing event".into()),
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let status = job.child.lock().map_err(|e| e.to_string())?.as_mut().ok_or("Missing child")?.try_wait().map_err(|e| e.to_string())?;
                if let Some(status) = status {
                    if job.cancelled.load(Ordering::Acquire) { return Err("CANCELLED".into()); }
                    if !status.success() { return Err("WORKER_EXIT: singing runtime failed; see console log".into()); }
                    return result.ok_or("PROTOCOL: worker exited without audio".into());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

#[tauri::command]
pub async fn singing_render(app: AppHandle, state: State<'_, SingingState>, score: SingingScore, job_id: String) -> Result<Value, String> {
    score.validate()?;
    let request = serde_json::to_string(&score).map_err(|e| e.to_string())?;
    if request.len() > 65536 { return Err("REQUEST_SIZE: exceeds 64 KiB".into()); }
    if job_id.is_empty() || job_id.len() > 64 || !job_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err("JOB_ID: invalid id".into());
    }
    let root = root(&app)?;
    if !ready(&root) { return Err("RUNTIME_MISSING: run tools/setup_singing.py with Python 3.12".into()); }
    let script = script(&app)?;
    let slot = state.0.clone();
    let job = Arc::new(Job { id: job_id, cancelled: AtomicBool::new(false), child: Mutex::new(None) });
    {
        let mut active = slot.lock().map_err(|e| e.to_string())?;
        if active.is_some() { return Err("BUSY: one singing job is already running".into()); }
        *active = Some(job.clone());
    }
    let perf = app
        .path()
        .app_config_dir()
        .ok()
        .and_then(|d| crate::settings::load_from(&d.join("settings.json")).ok())
        .map(|s| s.performance)
        .unwrap_or_default();
    let cleanup = Cleanup { slot, job: job.clone() };
    tauri::async_runtime::spawn_blocking(move || {
        let _cleanup = cleanup;
        let output = app.path().app_data_dir().map_err(|e| e.to_string())?.join("generated/singing");
        std::fs::create_dir_all(&output).map_err(|e| e.to_string())?;
        let mut command = Command::new(python(&root));
        command.arg("-u").arg(&script).arg("--root").arg(&root).arg("--output").arg(&output)
            .env("PYTHONUTF8", "1")
            .env("EVE_ONNX_THREADS", perf.onnx_threads.to_string())
            .env("EVE_ONNX_PROVIDER", &perf.onnx_provider)
            .env("EVE_SINGING_CACHE", if perf.singing_cache_enabled { "1" } else { "0" })
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)] { use std::os::windows::process::CommandExt; command.creation_flags(0x08000000); }
        let (mut stdin, stdout, stderr) = {
            let mut child_slot = job.child.lock().map_err(|e| e.to_string())?;
            if job.cancelled.load(Ordering::Acquire) { return Err("CANCELLED".into()); }
            let mut child = command.spawn().map_err(|e| format!("RUNTIME_START: {e}"))?;
            let pipes = (child.stdin.take().unwrap(), child.stdout.take().unwrap(), child.stderr.take().unwrap());
            *child_slot = Some(child); pipes
        };
        let log_app = app.clone();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stderr);
            let mut budget = 16384;
            loop {
                let mut buffer = [0; 2048];
                match reader.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => { let n = n.min(budget); if n > 0 { let _ = log_app.emit("worker-log", String::from_utf8_lossy(&buffer[..n])); budget -= n; } }
                }
            }
        });
        // A hung worker may never read stdin. Keep pipe writes off the supervisor
        // so cancellation and the deadline also cover startup/import failures.
        std::thread::spawn(move || { let _ = writeln!(stdin, "{request}"); });
        let result = supervise(&job, read_events(stdout), |value| { let _ = app.emit("singing-progress", json!({"jobId": job.id, "progress": value["progress"], "stage": value["stage"]})); }, DEADLINE)?;
        let path = PathBuf::from(result["path"].as_str().ok_or("Missing audio path")?).canonicalize().map_err(|e| e.to_string())?;
        if !path.starts_with(output.canonicalize().map_err(|e| e.to_string())?) || path.extension().is_none_or(|s| s != "wav") {
            return Err("OUTPUT_PATH: audio is outside generated/singing".into());
        }
        if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > 4 * 1024 * 1024 { return Err("OUTPUT_SIZE: audio too large".into()); }
        let wav = audio::read_wav(&path)?;
        if wav.sample_rate != 44100 || wav.channels != 1 || wav.duration_sec() > 31.0 || wav.samples.is_empty() {
            return Err("OUTPUT_FORMAT: invalid singing audio".into());
        }
        Ok(result)
    }).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protocol_rejects_oversized_and_invalid_records() {
        assert!(read_events(std::io::Cursor::new(vec![b'x'; MAX_EVENT_BYTES + 1])).recv().unwrap().is_err());
        assert!(read_events(std::io::Cursor::new(b"not json\n".to_vec())).recv().unwrap().is_err());
    }
    #[test]
    fn cancelled_job_does_not_wait_for_worker_output() {
        let job = Job { id: "test".into(), cancelled: AtomicBool::new(true), child: Mutex::new(None) };
        let (_tx, rx) = mpsc::channel();
        assert_eq!(supervise(&job, rx, |_| {}, Duration::from_secs(1)).unwrap_err(), "CANCELLED");
    }
    #[test]
    fn stalled_job_has_a_deadline() {
        let job = Job { id: "test".into(), cancelled: AtomicBool::new(false), child: Mutex::new(None) };
        let (_tx, rx) = mpsc::channel();
        assert!(supervise(&job, rx, |_| {}, Duration::from_millis(1)).unwrap_err().starts_with("TIMEOUT"));
    }
    #[test]
    fn cancellation_terminates_and_reaps_a_real_process() {
        let Some(executable) = ["python", "python3"].into_iter().find(|p| Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success())) else { return; };
        let mut command = Command::new(executable);
        command.args(["-c", "import time; time.sleep(60)"]).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)] { use std::os::windows::process::CommandExt; command.creation_flags(0x08000000); }
        let mut child = command.spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let job = Arc::new(Job { id: "real".into(), cancelled: AtomicBool::new(false), child: Mutex::new(Some(child)) });
        let cancel = job.clone();
        let thread = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(100)); cancel.stop(); });
        let started = Instant::now();
        assert_eq!(supervise(&job, read_events(stdout), |_| {}, Duration::from_secs(5)).unwrap_err(), "CANCELLED");
        thread.join().unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(job.child.lock().unwrap().as_mut().unwrap().try_wait().unwrap().is_some());
    }

    #[test]
    #[ignore = "requires the separately installed local singing runtime and models"]
    fn real_singing_model_renders_through_rust_supervisor() {
        let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let root = repository.join(".local/singing");
        let output = root.join("rust-smoke");
        let mut command = Command::new(python(&root));
        command.arg("-u").arg(repository.join("engines/singing/backend.py"))
            .arg("--root").arg(&root).arg("--output").arg(&output)
            .arg("--score").arg(repository.join("examples/singing/english-light.json"))
            .stdout(Stdio::piped()).stderr(Stdio::inherit());
        #[cfg(windows)] { use std::os::windows::process::CommandExt; command.creation_flags(0x08000000); }
        let mut child = command.spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let job = Arc::new(Job { id: "smoke".into(), cancelled: AtomicBool::new(false), child: Mutex::new(Some(child)) });
        let _cleanup = Cleanup { slot: Arc::new(Mutex::new(None)), job: job.clone() };
        let result = supervise(&job, read_events(stdout), |_| {}, DEADLINE).unwrap();
        let wav = audio::read_wav(Path::new(result["path"].as_str().unwrap())).unwrap();
        assert_eq!(wav.sample_rate, 44100);
        assert_eq!(wav.channels, 1);
        assert!((4.0..4.5).contains(&wav.duration_sec()));
        assert!(wav.samples.iter().all(|v| v.is_finite()));
        assert!(wav.samples.iter().any(|v| v.abs() > 0.01));
        println!("rendered {:.3}s, elapsed {}s, cache {}", wav.duration_sec(), result["elapsedSec"], result["cacheHit"]);
    }
}
