use crate::settings::PROJECT_EXTENSION;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

const MAX_PROJECT_BYTES: u64 = 100 * 1024 * 1024;
const MAX_BACKUPS: usize = 3;
const MAX_BUNDLE_ENTRIES: usize = 2000;
const MAX_BUNDLE_ENTRY_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Deserialize)]
struct DocumentVersion {
    version: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectV2 {
    sample_rate: u32,
    tracks: Vec<TrackV2>,
    #[serde(default)]
    markers: Vec<MarkerV3>,
}

#[derive(Deserialize)]
struct MarkerV3 {
    time: f64,
}

#[derive(Deserialize)]
struct TrackV2 {
    clips: Vec<ClipV2>,
}

#[derive(Deserialize)]
struct ClipV2 {
    #[serde(default)]
    notes: Vec<NoteV2>,
}

#[derive(Deserialize)]
struct NoteV2 {
    velocity: f64,
}

// Validate only fields owned by this revision. Return the original JSON so
// extension fields, numeric precision and formatting survive the IPC boundary.
fn validate_document(content: &str) -> Result<(), String> {
    let invalid = |e| format!("Invalid project: {e}");
    let header: DocumentVersion = serde_json::from_str(content).map_err(invalid)?;
    match header.version {
        1 => Ok(()),
        2 | 3 => {
            let project: ProjectV2 = serde_json::from_str(content).map_err(invalid)?;
            if !(8000..=192000).contains(&project.sample_rate) {
                return Err("Invalid project sample rate".into());
            }
            if project
                .tracks
                .iter()
                .flat_map(|t| &t.clips)
                .flat_map(|c| &c.notes)
                .any(|n| !n.velocity.is_finite() || !(0.0..=1.0).contains(&n.velocity))
            {
                return Err("Note velocity must be between 0 and 1".into());
            }
            if project
                .markers
                .iter()
                .any(|m| !m.time.is_finite() || m.time < 0.0)
            {
                return Err("Marker time must be a non-negative finite number".into());
            }
            Ok(())
        }
        version => Err(format!("Unsupported project version: {version}")),
    }
}

fn project_path(path: &str) -> Result<PathBuf, String> {
    if !path.to_lowercase().ends_with(PROJECT_EXTENSION) {
        return Err(format!("Project files must end with {PROJECT_EXTENSION}"));
    }
    Ok(PathBuf::from(path))
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn create_rolling_backup(target: &Path, max_backups: usize) {
    if max_backups == 0 || !target.is_file() {
        return;
    }
    let Some(parent) = target.parent() else { return };
    let Some(stem) = target.file_stem().and_then(|s| s.to_str()) else { return };
    let backup_dir = parent.join(".eve-backups");
    if std::fs::create_dir_all(&backup_dir).is_err() {
        return;
    }
    let prefix = format!("{stem}.bak.");
    let backup_path = backup_dir.join(format!("{prefix}{}{PROJECT_EXTENSION}", now_millis()));
    let _ = std::fs::copy(target, &backup_path);

    let Ok(entries) = std::fs::read_dir(&backup_dir) else { return };
    let mut matching: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| name.starts_with(&prefix) && name.ends_with(PROJECT_EXTENSION))
        })
        .collect();
    matching.sort();
    while matching.len() > max_backups {
        let oldest = matching.remove(0);
        let _ = std::fs::remove_file(oldest);
    }
}

fn save_project_inner(path: &str, content: &str, max_backups: usize) -> Result<(), String> {
    let target = project_path(path)?;
    if content.len() as u64 > MAX_PROJECT_BYTES {
        return Err("Project is too large to save".into());
    }
    validate_document(content)?;
    create_rolling_backup(&target, max_backups);
    write_atomic(&target, content)
}

/// Writes to a temporary file first, so a failed write never replaces the previous project.
#[tauri::command]
pub fn save_project_file(app: AppHandle, path: String, content: String) -> Result<(), String> {
    let max_backups = app
        .path()
        .app_config_dir()
        .ok()
        .and_then(|d| crate::settings::load_from(&d.join("settings.json")).ok())
        .map(|s| s.files.max_backups as usize)
        .unwrap_or(MAX_BACKUPS);
    save_project_inner(&path, &content, max_backups)
}

pub fn write_atomic(target: &Path, content: &str) -> Result<(), String> {
    let folder = target
        .parent()
        .filter(|parent| parent.is_dir())
        .ok_or("The project folder does not exist")?;
    static SAVE_ID: AtomicU64 = AtomicU64::new(0);
    let (temp, mut file) = loop {
        let id = SAVE_ID.fetch_add(1, Ordering::Relaxed);
        let path = folder.join(format!(".eve-save-{}-{id}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => break (path, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Cannot create temporary project: {e}")),
        }
    };
    let written = file
        .write_all(content.as_bytes())
        .and_then(|_| file.sync_all());
    drop(file);
    if let Err(error) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("Cannot write project: {error}"));
    }
    std::fs::rename(&temp, target).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        format!("Cannot save project: {e}")
    })
}

pub fn write_atomic_bytes(target: &Path, bytes: &[u8]) -> Result<(), String> {
    let folder = target
        .parent()
        .filter(|parent| parent.is_dir())
        .ok_or("The target folder does not exist")?;
    static SAVE_BYTES_ID: AtomicU64 = AtomicU64::new(0);
    let (temp, mut file) = loop {
        let id = SAVE_BYTES_ID.fetch_add(1, Ordering::Relaxed);
        let path = folder.join(format!(".eve-tmp-{}-{id}", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => break (path, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Cannot create temporary file: {e}")),
        }
    };
    let written = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if let Err(error) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("Cannot write file: {error}"));
    }
    std::fs::rename(&temp, target).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        format!("Cannot finalize file: {e}")
    })
}

#[tauri::command]
pub fn open_project_file(path: String) -> Result<String, String> {
    let source = project_path(&path)?;
    let meta = std::fs::metadata(&source).map_err(|e| format!("Cannot open project: {e}"))?;
    if !meta.is_file() {
        return Err("Selected path is not a file".into());
    }
    if meta.len() > MAX_PROJECT_BYTES {
        return Err("Project file is too large".into());
    }
    let mut content = String::new();
    std::fs::File::open(source)
        .and_then(|file| {
            file.take(MAX_PROJECT_BYTES + 1)
                .read_to_string(&mut content)
        })
        .map_err(|e| format!("Cannot read project: {e}"))?;
    if content.len() as u64 > MAX_PROJECT_BYTES {
        return Err("Project file is too large".into());
    }
    validate_document(&content)?;
    Ok(content)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AutosaveMeta {
    pub original_path: Option<String>,
    pub saved_at: u128,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AutosaveRecord {
    pub content: String,
    pub original_path: Option<String>,
    pub saved_at: u128,
}

fn autosave_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Cannot resolve app data directory: {e}"))?
        .join("autosave");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create autosave directory: {e}"))?;
    Ok(dir)
}

fn save_autosave_to(dir: &Path, content: &str, original_path: Option<String>) -> Result<(), String> {
    if content.len() as u64 > MAX_PROJECT_BYTES {
        return Err("Autosave content exceeds maximum size".into());
    }
    validate_document(content)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create autosave directory: {e}"))?;
    let meta = AutosaveMeta {
        original_path,
        saved_at: now_millis(),
    };
    write_atomic(&dir.join("recovery.eveproj"), content)?;
    let meta_json = serde_json::to_string(&meta).map_err(|e| e.to_string())?;
    write_atomic(&dir.join("recovery.meta.json"), &meta_json)?;
    Ok(())
}

fn load_autosave_from(dir: &Path) -> Result<Option<AutosaveRecord>, String> {
    let file = dir.join("recovery.eveproj");
    if !file.is_file() {
        return Ok(None);
    }
    let content = std::fs::read_to_string(&file).map_err(|e| format!("Cannot read autosave: {e}"))?;
    if validate_document(&content).is_err() {
        return Ok(None);
    }
    let meta: AutosaveMeta = std::fs::read_to_string(dir.join("recovery.meta.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(AutosaveMeta {
            original_path: None,
            saved_at: 0,
        });
    Ok(Some(AutosaveRecord {
        content,
        original_path: meta.original_path,
        saved_at: meta.saved_at,
    }))
}

fn clear_autosave_in(dir: &Path) {
    let _ = std::fs::remove_file(dir.join("recovery.eveproj"));
    let _ = std::fs::remove_file(dir.join("recovery.meta.json"));
}

#[tauri::command]
pub fn save_autosave(app: AppHandle, content: String, original_path: Option<String>) -> Result<(), String> {
    save_autosave_to(&autosave_dir(&app)?, &content, original_path)
}

#[tauri::command]
pub fn load_autosave(app: AppHandle) -> Result<Option<AutosaveRecord>, String> {
    load_autosave_from(&autosave_dir(&app)?)
}

#[tauri::command]
pub fn clear_autosave(app: AppHandle) -> Result<(), String> {
    clear_autosave_in(&autosave_dir(&app)?);
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableImportResult {
    pub project_path: String,
    pub content: String,
    pub media_count: usize,
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '.' | '-' | '_' => c,
            _ => '_',
        })
        .collect();
    if cleaned.is_empty() {
        "audio.wav".into()
    } else {
        cleaned
    }
}

fn export_portable_zip(path: &Path, content: &str) -> Result<usize, String> {
    validate_document(content)?;
    let mut doc: Value = serde_json::from_str(content).map_err(|e| format!("Invalid project: {e}"))?;
    let parent = path
        .parent()
        .filter(|p| p.is_dir())
        .ok_or("Target folder does not exist")?;
    let temp = parent.join(format!(".eve-bundle-{}-{}.tmp", std::process::id(), now_millis()));
    let file = std::fs::File::create(&temp).map_err(|e| format!("Cannot create bundle: {e}"))?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let mut media_map: HashMap<String, String> = HashMap::new();
    let mut media_count = 0usize;

    if let Some(tracks) = doc.get_mut("tracks").and_then(Value::as_array_mut) {
        for track in tracks {
            if let Some(clips) = track.get_mut("clips").and_then(Value::as_array_mut) {
                for clip in clips {
                    let Some(raw_path) = clip.get("path").and_then(Value::as_str) else { continue };
                    if raw_path.is_empty() {
                        continue;
                    }
                    let entry_name = if let Some(existing) = media_map.get(raw_path) {
                        existing.clone()
                    } else {
                        let source = Path::new(raw_path);
                        if !source.is_file() {
                            continue;
                        }
                        let filename = source
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("clip.wav");
                        let rel = format!("media/{media_count}-{}", sanitize_filename(filename));
                        let bytes = std::fs::read(source)
                            .map_err(|e| format!("Cannot read media {}: {e}", source.display()))?;
                        zip.start_file(&rel, options).map_err(|e| e.to_string())?;
                        zip.write_all(&bytes).map_err(|e| e.to_string())?;
                        media_map.insert(raw_path.to_string(), rel.clone());
                        media_count += 1;
                        rel
                    };
                    clip["path"] = Value::String(entry_name);
                }
            }
        }
    }

    let bundled_json = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    zip.start_file("project.eveproj", options).map_err(|e| e.to_string())?;
    zip.write_all(bundled_json.as_bytes()).map_err(|e| e.to_string())?;
    zip.finish().map_err(|e| e.to_string())?;

    std::fs::rename(&temp, path).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        format!("Cannot save portable bundle: {e}")
    })?;
    Ok(media_count)
}

fn import_portable_zip(archive_path: &Path, target_dir: &Path) -> Result<PortableImportResult, String> {
    std::fs::create_dir_all(target_dir).map_err(|e| format!("Cannot create target folder: {e}"))?;
    let canon_root = target_dir.canonicalize().map_err(|e| e.to_string())?;
    let file = std::fs::File::open(archive_path).map_err(|e| format!("Cannot open bundle: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Invalid zip archive: {e}"))?;
    if archive.len() > MAX_BUNDLE_ENTRIES {
        return Err("Bundle contains too many entries".into());
    }

    let mut media_count = 0usize;
    let mut extracted_media: HashMap<String, String> = HashMap::new();
    let mut raw_project: Option<String> = None;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(|e| e.to_string())?.replace('\\', "/");
        if name.starts_with('/') || name.contains("..") || name.contains(':') {
            return Err(format!("Unsafe archive entry path: {name}"));
        }
        if entry.size() > MAX_BUNDLE_ENTRY_BYTES {
            return Err(format!("Archive entry exceeds size limit: {name}"));
        }
        if name == "project.eveproj" {
            let mut text = String::new();
            entry.read_to_string(&mut text).map_err(|e| e.to_string())?;
            raw_project = Some(text);
        } else if name.starts_with("media/") {
            let out_path = canon_root.join(&name);
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out_file = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
            let mut limited = entry.take(MAX_BUNDLE_ENTRY_BYTES + 1);
            let copied = std::io::copy(&mut limited, &mut out_file).map_err(|e| e.to_string())?;
            if copied > MAX_BUNDLE_ENTRY_BYTES {
                return Err(format!("Archive entry exceeded limit during extract: {name}"));
            }
            extracted_media.insert(name, out_path.to_string_lossy().into_owned());
            media_count += 1;
        }
    }

    let text = raw_project.ok_or("Bundle does not contain project.eveproj")?;
    validate_document(&text)?;
    let mut doc: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if let Some(tracks) = doc.get_mut("tracks").and_then(Value::as_array_mut) {
        for track in tracks {
            if let Some(clips) = track.get_mut("clips").and_then(Value::as_array_mut) {
                for clip in clips {
                    if let Some(rel) = clip.get("path").and_then(Value::as_str) {
                        if let Some(abs) = extracted_media.get(rel) {
                            clip["path"] = Value::String(abs.clone());
                        }
                    }
                }
            }
        }
    }

    let content = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    let project_file = canon_root.join("project.eveproj");
    write_atomic(&project_file, &content)?;
    Ok(PortableImportResult {
        project_path: project_file.to_string_lossy().into_owned(),
        content,
        media_count,
    })
}

#[tauri::command]
pub async fn export_portable_project(path: String, content: String) -> Result<usize, String> {
    if !path.to_lowercase().ends_with(".zip") {
        return Err("Portable bundles must end with .zip".into());
    }
    tauri::async_runtime::spawn_blocking(move || export_portable_zip(Path::new(&path), &content))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn import_portable_project(archive_path: String, target_dir: String) -> Result<PortableImportResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        import_portable_zip(Path::new(&archive_path), Path::new(&target_dir))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eve-project-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn invalid_v2_does_not_replace_previous_save() {
        let dir = temp_dir("velocity");
        let path = dir.join("keys.eveproj").to_string_lossy().into_owned();
        let source = include_str!("../../tests/fixtures/legacy-velocity.eveproj");
        save_project_inner(&path, source, MAX_BACKUPS).unwrap();
        let mut project: serde_json::Value = serde_json::from_str(source).unwrap();
        project["version"] = 2.into();
        for velocity in [serde_json::Value::Null, (-1.0).into(), 1.01.into()] {
            project["tracks"][0]["clips"][0]["notes"][0]["velocity"] = velocity;
            assert!(save_project_inner(&path, &project.to_string(), MAX_BACKUPS).is_err());
            assert_eq!(open_project_file(path.clone()).unwrap(), source);
        }
        project["tracks"][0]["clips"][0]["notes"][0]["velocity"] = 0.5.into();
        project["future-extension"] = "keep".into();
        let saved = project.to_string();
        save_project_inner(&path, &saved, MAX_BACKUPS).unwrap();
        assert_eq!(open_project_file(path).unwrap(), saved);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn v3_validates_markers_and_creates_backups() {
        let dir = temp_dir("v3-backup");
        let file = dir.join("song.eveproj");
        let path = file.to_string_lossy().into_owned();
        let v3 = r#"{"version":3,"name":"Test","sampleRate":48000,"tracks":[],"markers":[{"id":"m1","name":"Chorus","time":8.5}]}"#;
        save_project_inner(&path, v3, MAX_BACKUPS).unwrap();
        assert_eq!(open_project_file(path.clone()).unwrap(), v3);

        let bad = r#"{"version":3,"name":"Test","sampleRate":48000,"tracks":[],"markers":[{"id":"m1","name":"Bad","time":-1.0}]}"#;
        assert!(save_project_inner(&path, bad, MAX_BACKUPS).is_err());

        for i in 0..5 {
            let content = format!(r#"{{"version":3,"name":"Save {i}","sampleRate":48000,"tracks":[]}}"#);
            save_project_inner(&path, &content, MAX_BACKUPS).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let backup_count = std::fs::read_dir(dir.join(".eve-backups")).unwrap().count();
        assert!(backup_count >= 1 && backup_count <= MAX_BACKUPS);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn autosave_round_trips_and_clears() {
        let dir = temp_dir("autosave");
        let content = r#"{"version":3,"name":"Recover","sampleRate":48000,"tracks":[]}"#;
        assert!(load_autosave_from(&dir).unwrap().is_none());
        save_autosave_to(&dir, content, Some("C:/song.eveproj".into())).unwrap();
        let loaded = load_autosave_from(&dir).unwrap().unwrap();
        assert_eq!(loaded.content, content);
        assert_eq!(loaded.original_path.as_deref(), Some("C:/song.eveproj"));
        clear_autosave_in(&dir);
        assert!(load_autosave_from(&dir).unwrap().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn portable_bundle_round_trips_media_paths() {
        let dir = temp_dir("portable");
        let media = dir.join("take.wav");
        std::fs::write(&media, b"RIFF0000WAVEfmt ").unwrap();
        let project = serde_json::json!({
            "version": 3,
            "name": "Bundle",
            "sampleRate": 48000,
            "tracks": [{
                "id": "t1",
                "type": "audio",
                "clips": [{ "id": "c1", "name": "Take", "path": media.to_string_lossy(), "start": 0.0, "duration": 1.0 }]
            }]
        });
        let zip_path = dir.join("bundle.zip");
        let packed = export_portable_zip(&zip_path, &project.to_string()).unwrap();
        assert_eq!(packed, 1);

        let dest = dir.join("unpacked");
        let imported = import_portable_zip(&zip_path, &dest).unwrap();
        assert_eq!(imported.media_count, 1);
        let doc: Value = serde_json::from_str(&imported.content).unwrap();
        let clip_path = doc["tracks"][0]["clips"][0]["path"].as_str().unwrap();
        assert!(Path::new(clip_path).is_file());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn save_then_open_round_trips() {
        let dir = temp_dir("roundtrip");
        let file = dir.join("song.eveproj");
        let path = file.to_string_lossy().into_owned();
        save_project_inner(&path, "{\"version\":1}", MAX_BACKUPS).unwrap();
        assert_eq!(open_project_file(path).unwrap(), "{\"version\":1}");
        assert!(!dir.join(".song.eveproj.tmp").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_wrong_extension_and_missing_folder() {
        let dir = temp_dir("bad");
        assert!(
            save_project_inner(
                &dir.join("x.txt").to_string_lossy(),
                "{}",
                MAX_BACKUPS,
            )
            .is_err()
        );
        let missing = dir.join("nope").join("x.eveproj");
        assert!(save_project_inner(&missing.to_string_lossy(), "{}", MAX_BACKUPS).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
