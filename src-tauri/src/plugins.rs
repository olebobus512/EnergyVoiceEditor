//! Python Plugin API v2 manager.
//! Runs Python plugins out-of-process with deadlines, output size caps, and explicit user consent.
//! Note: process isolation improves stability against crashes/hangs; it is NOT a security sandbox.

use crate::project_io::write_atomic;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

pub const PLUGIN_API_VERSION: u32 = 2;
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_IO_BYTES: usize = 2 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PluginParameter {
    pub id: String,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub default: Value,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub api_version: u32,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    pub entry: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub parameters: Vec<PluginParameter>,
}

impl PluginManifest {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || self.id.len() > 64
            || !self
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        {
            return Err("Invalid plugin id (use lowercase letters, digits, '-' or '_')".into());
        }
        if self.name.trim().is_empty() || self.name.len() > 120 {
            return Err("Invalid plugin name".into());
        }
        if self.version.trim().is_empty() {
            return Err("Plugin version is required".into());
        }
        if self.api_version != PLUGIN_API_VERSION {
            return Err(format!(
                "Unsupported plugin API version {} (expected {PLUGIN_API_VERSION})",
                self.api_version
            ));
        }
        if self.entry.contains("..")
            || self.entry.starts_with('/')
            || self.entry.starts_with('\\')
            || !self.entry.ends_with(".py")
        {
            return Err("Plugin entry must be a relative .py file inside the plugin folder".into());
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPlugin {
    pub manifest: PluginManifest,
    pub enabled: bool,
    pub path: String,
}

#[derive(Serialize, Deserialize, Default)]
struct PluginRegistryState {
    enabled: BTreeMap<String, bool>,
}

fn plugins_root(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("plugins");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn load_state(root: &Path) -> PluginRegistryState {
    std::fs::read_to_string(root.join("plugins-state.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(root: &Path, state: &PluginRegistryState) -> Result<(), String> {
    let text = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    write_atomic(&root.join("plugins-state.json"), &text)
}

fn read_manifest(path: &Path) -> Result<PluginManifest, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Cannot read manifest: {e}"))?;
    if meta.len() > MAX_MANIFEST_BYTES {
        return Err("Plugin manifest exceeds 64 KB".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let manifest: PluginManifest =
        serde_json::from_slice(&bytes).map_err(|e| format!("Invalid plugin manifest: {e}"))?;
    manifest.validate()?;
    Ok(manifest)
}

pub fn list_plugins_in(root: &Path) -> Result<Vec<InstalledPlugin>, String> {
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let state = load_state(root);
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root).map_err(|e| e.to_string())? {
        let dir = entry.map_err(|e| e.to_string())?.path();
        if !dir.is_dir() {
            continue;
        }
        let manifest_path = dir.join("plugin.json");
        if !manifest_path.is_file() {
            continue;
        }
        if let Ok(manifest) = read_manifest(&manifest_path) {
            let enabled = *state.enabled.get(&manifest.id).unwrap_or(&true);
            out.push(InstalledPlugin {
                manifest,
                enabled,
                path: dir.to_string_lossy().into_owned(),
            });
        }
    }
    out.sort_by(|a, b| a.manifest.name.cmp(&b.manifest.name));
    Ok(out)
}

pub fn install_plugin_in(root: &Path, source: &Path) -> Result<InstalledPlugin, String> {
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    if source.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
        let manifest = read_manifest(source)?;
        let src_dir = source.parent().ok_or("Manifest has no parent folder")?;
        let entry_src = src_dir.join(&manifest.entry);
        if !entry_src.is_file() {
            return Err(format!("Plugin entry script not found: {}", manifest.entry));
        }
        let target = root.join(&manifest.id);
        if target.exists() {
            return Err(format!("Plugin '{}' is already installed", manifest.id));
        }
        std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        let copy_res = (|| -> Result<(), String> {
            std::fs::copy(source, target.join("plugin.json")).map_err(|e| e.to_string())?;
            let dst_entry = target.join(&manifest.entry);
            if let Some(p) = dst_entry.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::copy(&entry_src, &dst_entry).map_err(|e| e.to_string())?;
            Ok(())
        })();
        if let Err(e) = copy_res {
            let _ = std::fs::remove_dir_all(&target);
            return Err(e);
        }
        let mut state = load_state(root);
        state.enabled.insert(manifest.id.clone(), true);
        save_state(root, &state)?;
        Ok(InstalledPlugin {
            manifest,
            enabled: true,
            path: target.to_string_lossy().into_owned(),
        })
    } else if source.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        let file = std::fs::File::open(source).map_err(|e| e.to_string())?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Invalid plugin zip: {e}"))?;
        let mut manifest_bytes = Vec::new();
        {
            let mut m = archive.by_name("plugin.json").map_err(|_| "Zip archive missing plugin.json")?;
            if m.size() > MAX_MANIFEST_BYTES {
                return Err("Plugin manifest exceeds 64 KB".into());
            }
            m.read_to_end(&mut manifest_bytes).map_err(|e| e.to_string())?;
        }
        let manifest: PluginManifest =
            serde_json::from_slice(&manifest_bytes).map_err(|e| format!("Invalid plugin manifest: {e}"))?;
        manifest.validate()?;
        let target = root.join(&manifest.id);
        if target.exists() {
            return Err(format!("Plugin '{}' is already installed", manifest.id));
        }
        std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().map_err(|e| e.to_string())?.replace('\\', "/");
            if name.starts_with('/') || name.contains("..") || name.contains(':') {
                let _ = std::fs::remove_dir_all(&target);
                return Err(format!("Unsafe path in plugin zip: {name}"));
            }
            let out = target.join(&name);
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let mut f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut f).map_err(|e| e.to_string())?;
        }
        let mut state = load_state(root);
        state.enabled.insert(manifest.id.clone(), true);
        save_state(root, &state)?;
        Ok(InstalledPlugin {
            manifest,
            enabled: true,
            path: target.to_string_lossy().into_owned(),
        })
    } else {
        Err("Select a plugin.json manifest or .zip plugin package".into())
    }
}

pub fn uninstall_plugin_in(root: &Path, id: &str) -> Result<(), String> {
    if id.is_empty() || id.contains("..") || id.contains('/') || id.contains('\\') {
        return Err("Invalid plugin id".into());
    }
    let dir = root.join(id);
    if dir.is_dir() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("Cannot remove plugin: {e}"))?;
    }
    let mut state = load_state(root);
    state.enabled.remove(id);
    save_state(root, &state)?;
    Ok(())
}

pub fn set_enabled_in(root: &Path, id: &str, enabled: bool) -> Result<(), String> {
    let mut state = load_state(root);
    state.enabled.insert(id.to_string(), enabled);
    save_state(root, &state)
}

fn python_exe() -> String {
    std::env::var("ENERGY_PYTHON").unwrap_or_else(|_| "python".into())
}

fn run_python_with_timeout(args: &[&str], stdin_data: &str, timeout: Duration) -> Result<String, String> {
    if stdin_data.len() > MAX_IO_BYTES {
        return Err("Plugin input exceeds 2 MB".into());
    }
    let mut cmd = Command::new(python_exe());
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| format!("Cannot start Python: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let bytes = stdin_data.as_bytes().to_vec();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
        });
    }
    let stdout = child.stdout.take().ok_or("Missing stdout")?;
    let stderr = child.stderr.take().ok_or("Missing stderr")?;
    let (tx, rx) = std::sync::mpsc::channel();
    for (kind, reader) in [
        (0u8, Box::new(stdout) as Box<dyn Read + Send>),
        (1u8, Box::new(stderr) as Box<dyn Read + Send>),
    ] {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let res = reader.take(MAX_IO_BYTES as u64 + 1).read_to_end(&mut buf);
            let _ = tx.send((kind, res.map(|_| buf)));
        });
    }
    drop(tx);
    let deadline = Instant::now() + timeout;
    let mut out_buf = None;
    let mut err_buf = None;
    loop {
        while let Ok((kind, res)) = rx.try_recv() {
            let bytes = match res {
                Ok(b) => b,
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(e.to_string());
                }
            };
            if bytes.len() > MAX_IO_BYTES {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Plugin output exceeds 2 MB".into());
            }
            if kind == 0 {
                out_buf = Some(bytes);
            } else {
                err_buf = Some(bytes);
            }
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("Plugin timed out after {} seconds", timeout.as_secs()));
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            if let (Some(out), Some(err)) = (&out_buf, &err_buf) {
                if !status.success() {
                    return Err(String::from_utf8_lossy(err).chars().take(4000).collect());
                }
                return Ok(String::from_utf8_lossy(out).into_owned());
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DependencyStatus {
    pub name: String,
    pub installed: bool,
}

pub fn check_dependencies_for(deps: &[String]) -> Result<Vec<DependencyStatus>, String> {
    if deps.is_empty() {
        return Ok(Vec::new());
    }
    let checker = r#"import importlib.util, json, sys
deps = json.loads(sys.stdin.read())
out = [{"name": d, "installed": importlib.util.find_spec(d.split("[")[0].split("=")[0].split("<")[0].split(">")[0].strip()) is not None} for d in deps]
print(json.dumps(out))"#;
    let payload = serde_json::to_string(deps).map_err(|e| e.to_string())?;
    let stdout = run_python_with_timeout(&["-X", "utf8", "-c", checker], &payload, Duration::from_secs(10))?;
    serde_json::from_str(&stdout).map_err(|e| format!("Dependency check parse error: {e}"))
}

#[tauri::command]
pub fn plugin_list(app: AppHandle) -> Result<Vec<InstalledPlugin>, String> {
    list_plugins_in(&plugins_root(&app)?)
}

#[tauri::command]
pub fn plugin_install(app: AppHandle, path: String) -> Result<InstalledPlugin, String> {
    install_plugin_in(&plugins_root(&app)?, Path::new(&path))
}

#[tauri::command]
pub fn plugin_uninstall(app: AppHandle, id: String) -> Result<(), String> {
    uninstall_plugin_in(&plugins_root(&app)?, &id)
}

#[tauri::command]
pub fn plugin_set_enabled(app: AppHandle, id: String, enabled: bool) -> Result<(), String> {
    set_enabled_in(&plugins_root(&app)?, &id, enabled)
}

#[tauri::command]
pub async fn plugin_check_dependencies(app: AppHandle, id: String) -> Result<Vec<DependencyStatus>, String> {
    let plugins = list_plugins_in(&plugins_root(&app)?)?;
    let found = plugins
        .into_iter()
        .find(|p| p.manifest.id == id)
        .ok_or_else(|| format!("Plugin not found: {id}"))?;
    tauri::async_runtime::spawn_blocking(move || check_dependencies_for(&found.manifest.dependencies))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn plugin_run(
    app: AppHandle,
    id: String,
    confirmed: bool,
    input: Value,
) -> Result<Value, String> {
    if !confirmed {
        return Err("Explicit user confirmation is required before executing a Python plugin".into());
    }
    let plugins = list_plugins_in(&plugins_root(&app)?)?;
    let found = plugins
        .into_iter()
        .find(|p| p.manifest.id == id)
        .ok_or_else(|| format!("Plugin not found: {id}"))?;
    if !found.enabled {
        return Err(format!("Plugin '{}' is disabled", found.manifest.name));
    }
    let entry_path = PathBuf::from(&found.path).join(&found.manifest.entry);
    let payload = serde_json::to_string(&json!({
        "apiVersion": PLUGIN_API_VERSION,
        "pluginId": found.manifest.id,
        "input": input,
    }))
    .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let entry_str = entry_path.to_string_lossy().into_owned();
        let stdout = run_python_with_timeout(&["-X", "utf8", &entry_str], &payload, Duration::from_secs(30))?;
        serde_json::from_str(&stdout).map_err(|e| format!("Plugin must return valid JSON: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_validation_and_lifecycle() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        let manifest = PluginManifest {
            id: "test-plugin".into(),
            name: "Test Plugin".into(),
            version: "1.0.0".into(),
            api_version: PLUGIN_API_VERSION,
            description: "Unit test plugin".into(),
            author: "EVE".into(),
            entry: "main.py".into(),
            capabilities: vec!["notes".into()],
            dependencies: vec!["json".into()],
            permissions: vec!["read_project".into()],
            parameters: vec![],
        };
        assert!(manifest.validate().is_ok());
        std::fs::write(src.join("plugin.json"), serde_json::to_string(&manifest).unwrap()).unwrap();
        std::fs::write(src.join("main.py"), "import sys, json; print(json.dumps({'ok': True}))").unwrap();

        let store = dir.path().join("store");
        let installed = install_plugin_in(&store, &src.join("plugin.json")).unwrap();
        assert_eq!(installed.manifest.id, "test-plugin");
        assert!(installed.enabled);

        set_enabled_in(&store, "test-plugin", false).unwrap();
        assert!(!list_plugins_in(&store).unwrap()[0].enabled);

        uninstall_plugin_in(&store, "test-plugin").unwrap();
        assert!(list_plugins_in(&store).unwrap().is_empty());
    }

    #[test]
    fn dependency_checker_detects_stdlib_and_missing_modules() {
        let res = check_dependencies_for(&["json".into(), "eve_nonexistent_module_xyz".into()]).unwrap();
        assert_eq!(res.len(), 2);
        assert!(res[0].installed);
        assert!(!res[1].installed);
    }
}
