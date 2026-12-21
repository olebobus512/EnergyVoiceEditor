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
        let output = command.arg("-I").arg(installer).arg("--root").arg(&target)
            .stdin(Stdio::null()).output().map_err(|e| format!("PYTHON: {e}"))?;
        if !output.status.success() {
            let detail = String::from_utf8_lossy(&output.stderr);
            return Err(detail.lines().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"));
        }
        singing_configure(app, target.to_string_lossy().into_owned())
    }).await.map_err(|e| e.to_string())?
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
    let cleanup = Cleanup { slot, job: job.clone() };
    tauri::async_runtime::spawn_blocking(move || {
        let _cleanup = cleanup;
        let output = app.path().app_data_dir().map_err(|e| e.to_string())?.join("generated/singing");
        std::fs::create_dir_all(&output).map_err(|e| e.to_string())?;
        let mut command = Command::new(python(&root));
        command.arg("-u").arg(&script).arg("--root").arg(&root).arg("--output").arg(&output)
            .env("PYTHONUTF8", "1").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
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
