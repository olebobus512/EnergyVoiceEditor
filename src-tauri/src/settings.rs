use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const CURRENT_SCHEMA_VERSION: u32 = 2;
pub const LANGUAGES: [&str; 6] = ["en", "ru", "ja", "zh", "es", "he"];
pub const PROJECT_EXTENSION: &str = ".eveproj";
pub const PRESETS: [&str; 5] = ["concept", "light", "ocean", "amoled", "custom"];
pub const COLOR_KEYS: [&str; 8] = [
    "background",
    "panel",
    "bar",
    "barText",
    "button",
    "buttonText",
    "text",
    "accent",
];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralSettings {
    /// "empty" or "restoreLast"
    pub startup_behavior: String,
    pub restore_autosave: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            startup_behavior: "empty".into(),
            restore_autosave: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Theme {
    pub preset: String,
    pub colors: BTreeMap<String, String>,
    pub frosted_glass: bool,
    pub blur_intensity: u32,
    pub panel_opacity: u32,
    pub animations: bool,
    pub font_size: u32,
    pub compact_mode: bool,
    /// Subtle frosted-glass flashlight glow around mouse cursor (off by default).
    pub cursor_spotlight: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            preset: "concept".into(),
            colors: default_colors(),
            frosted_glass: true,
            blur_intensity: 26,
            panel_opacity: 68,
            animations: true,
            font_size: 14,
            compact_mode: false,
            cursor_spotlight: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Workspace {
    pub track_panel: bool,
    pub piano_roll: bool,
    pub terminal: bool,
    pub px_per_sec: f64,
    pub track_panel_width: f64,
    pub bottom_height: f64,
    pub terminal_width: f64,
    pub ui_scale: f64,
    pub default_snap: bool,
    pub snap_division: u32,
    pub zoom_wheel_step: f64,
    /// "track" or "accent"
    pub note_color_mode: String,
    pub remember_layout: bool,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            track_panel: true,
            piano_roll: true,
            terminal: false,
            px_per_sec: 60.0,
            track_panel_width: 300.0,
            bottom_height: 420.0,
            terminal_width: 511.0,
            ui_scale: 1.0,
            default_snap: true,
            snap_division: 16,
            zoom_wheel_step: 1.25,
            note_color_mode: "track".into(),
            remember_layout: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioSettings {
    pub output_device: Option<String>,
    pub input_device: Option<String>,
    pub buffer_size: u32,
    pub sample_rate: u32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            output_device: None,
            input_device: None,
            buffer_size: 512,
            sample_rate: 48000,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PerformanceSettings {
    pub onnx_threads: u32,
    /// "cpu" or "dml"
    pub onnx_provider: String,
    pub waveform_cache_limit: u32,
    pub singing_cache_enabled: bool,
    pub low_power_mode: bool,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            onnx_threads: 4,
            onnx_provider: "cpu".into(),
            waveform_cache_limit: 256,
            singing_cache_enabled: true,
            low_power_mode: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct FilesSettings {
    pub projects_dir: String,
    pub exports_dir: String,
    /// 0 disables autosave; otherwise seconds (30, 60, 120, 300).
    pub autosave_interval_sec: u32,
    pub max_backups: u32,
}

impl Default for FilesSettings {
    fn default() -> Self {
        Self {
            projects_dir: String::new(),
            exports_dir: String::new(),
            autosave_interval_sec: 60,
            max_backups: 3,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PrivacySettings {
    pub allow_cloud_providers: bool,
    pub allow_update_checks: bool,
    pub verbose_diagnostics_log: bool,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            allow_cloud_providers: true,
            allow_update_checks: false,
            verbose_diagnostics_log: false,
        }
    }
}

pub const MAX_RECENT: usize = 10;

/// Non-secret configuration for cloud voice providers. API keys live in the OS
/// credential vault, never in settings.json.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct VoiceProviderSettings {
    /// Azure AI Speech region, e.g. "westeurope". Required for Azure connection checks.
    pub azure_region: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub schema_version: u32,
    pub language: String,
    pub general: GeneralSettings,
    pub theme: Theme,
    pub workspace: Workspace,
    pub audio: AudioSettings,
    pub performance: PerformanceSettings,
    pub files: FilesSettings,
    pub privacy: PrivacySettings,
    pub shortcuts: BTreeMap<String, String>,
    pub recent_projects: Vec<String>,
    pub voice_providers: VoiceProviderSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            language: "en".into(),
            general: GeneralSettings::default(),
            theme: Theme::default(),
            workspace: Workspace::default(),
            audio: AudioSettings::default(),
            performance: PerformanceSettings::default(),
            files: FilesSettings::default(),
            privacy: PrivacySettings::default(),
            shortcuts: BTreeMap::new(),
            recent_projects: Vec::new(),
            voice_providers: VoiceProviderSettings::default(),
        }
    }
}

fn default_colors() -> BTreeMap<String, String> {
    [
        ("background", "#101010"),
        ("panel", "#181818"),
        ("bar", "#252525"),
        ("barText", "#EEEEEE"),
        ("button", "#292929"),
        ("buttonText", "#EEEEEE"),
        ("text", "#EEEEEE"),
        ("accent", "#F2CD65"),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_string(), value.to_string()))
    .collect()
}

fn is_hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

impl Settings {
    /// Rejects unknown languages, presets, colour keys and malformed values.
    /// Missing colour keys are filled from the default theme.
    pub fn validate(self) -> Result<Self, String> {
        if !LANGUAGES.contains(&self.language.as_str()) {
            return Err(format!("Unsupported language: {}", self.language));
        }
        if !matches!(self.general.startup_behavior.as_str(), "empty" | "restoreLast") {
            return Err(format!("Invalid startup behavior: {}", self.general.startup_behavior));
        }
        if !PRESETS.contains(&self.theme.preset.as_str()) {
            return Err(format!("Unknown theme preset: {}", self.theme.preset));
        }
        if let Some(key) = self.theme.colors.keys().find(|key| !COLOR_KEYS.contains(&key.as_str())) {
            return Err(format!("Unknown colour key: {key}"));
        }
        let defaults = default_colors();
        let mut colors = BTreeMap::new();
        for key in COLOR_KEYS {
            let value = self
                .theme
                .colors
                .get(key)
                .cloned()
                .unwrap_or_else(|| defaults[key].clone());
            if !is_hex_color(&value) {
                return Err(format!("Invalid colour for {key}: {value}"));
            }
            colors.insert(key.to_string(), value);
        }
        if self.theme.blur_intensity > 40 {
            return Err("Blur intensity must be between 0 and 40 px".into());
        }
        if !(45..=100).contains(&self.theme.panel_opacity) {
            return Err("Panel opacity must be between 45 and 100%".into());
        }
        if !(12..=18).contains(&self.theme.font_size) {
            return Err("Font size must be between 12 and 18 px".into());
        }
        if !(10.0..=400.0).contains(&self.workspace.px_per_sec) {
            return Err("Timeline zoom must be between 10 and 400 pixels per second".into());
        }
        if !(160.0..=600.0).contains(&self.workspace.track_panel_width)
            || !(160.0..=1200.0).contains(&self.workspace.bottom_height)
            || !(200.0..=1200.0).contains(&self.workspace.terminal_width)
        {
            return Err("Panel sizes are outside the allowed range".into());
        }
        if !(0.85..=1.5).contains(&self.workspace.ui_scale) {
            return Err("UI scale must be between 0.85 and 1.5".into());
        }
        if ![4, 8, 16, 32].contains(&self.workspace.snap_division) {
            return Err("Snap division must be 4, 8, 16, or 32".into());
        }
        if !self.workspace.zoom_wheel_step.is_finite() || !(1.1..=1.5).contains(&self.workspace.zoom_wheel_step) {
            return Err("Zoom wheel step must be between 1.1 and 1.5".into());
        }
        if !matches!(self.workspace.note_color_mode.as_str(), "track" | "accent") {
            return Err("Note color mode must be 'track' or 'accent'".into());
        }
        if ![128, 256, 512, 1024, 2048].contains(&self.audio.buffer_size) {
            return Err("Audio buffer size must be 128, 256, 512, 1024 or 2048".into());
        }
        if !(8000..=192000).contains(&self.audio.sample_rate) {
            return Err("Audio sample rate must be between 8000 and 192000 Hz".into());
        }
        if !(1..=16).contains(&self.performance.onnx_threads) {
            return Err("ONNX thread count must be between 1 and 16".into());
        }
        if !matches!(self.performance.onnx_provider.as_str(), "cpu" | "dml") {
            return Err("ONNX provider must be 'cpu' or 'dml'".into());
        }
        if !(64..=1024).contains(&self.performance.waveform_cache_limit) {
            return Err("Waveform cache limit must be between 64 and 1024".into());
        }
        if ![0, 30, 60, 120, 300].contains(&self.files.autosave_interval_sec) {
            return Err("Autosave interval must be 0, 30, 60, 120, or 300 seconds".into());
        }
        if self.files.max_backups > 20 {
            return Err("Max backups must be between 0 and 20".into());
        }
        let mut shortcuts = BTreeMap::new();
        for (action, combo) in self.shortcuts {
            let trimmed = combo.trim();
            if action.is_empty() || action.len() > 40 || trimmed.is_empty() || trimmed.len() > 40 {
                return Err(format!("Invalid shortcut binding for '{action}'"));
            }
            shortcuts.insert(action, trimmed.to_string());
        }
        let mut recent_projects: Vec<String> = Vec::new();
        for path in self.recent_projects {
            if path.ends_with(PROJECT_EXTENSION) && !recent_projects.contains(&path) {
                recent_projects.push(path);
            }
        }
        recent_projects.truncate(MAX_RECENT);
        Ok(Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            language: self.language,
            general: self.general,
            theme: Theme {
                preset: self.theme.preset,
                colors,
                frosted_glass: self.theme.frosted_glass,
                blur_intensity: self.theme.blur_intensity,
                panel_opacity: self.theme.panel_opacity,
                animations: self.theme.animations,
                font_size: self.theme.font_size,
                compact_mode: self.theme.compact_mode,
                cursor_spotlight: self.theme.cursor_spotlight,
            },
            workspace: self.workspace,
            audio: self.audio,
            performance: self.performance,
            files: self.files,
            privacy: self.privacy,
            shortcuts,
            recent_projects,
            voice_providers: self.voice_providers,
        })
    }
}

pub fn load_from(path: &Path) -> Result<Settings, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let mut settings: Settings = serde_json::from_str(&text).map_err(|e| format!("Invalid settings file: {e}"))?;
            // Migrate legacy concept palettes.
            let colors = &settings.theme.colors;
            let old_concept = colors.get("panel").is_some_and(|c| c == "#000000") && colors.get("accent").is_some_and(|c| c == "#FFFFFF");
            let old_blue = colors.get("panel").is_some_and(|c| c == "#151822") && colors.get("accent").is_some_and(|c| c == "#ffd166");
            if settings.theme.preset == "concept" && (old_concept || old_blue) {
                settings.theme.colors = default_colors();
            }
            // Migrate schema v1 -> v2 transparently.
            if settings.schema_version < CURRENT_SCHEMA_VERSION {
                settings.schema_version = CURRENT_SCHEMA_VERSION;
            }
            settings.validate()
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(format!("Cannot read settings: {e}")),
    }
}

pub fn save_to(path: &Path, settings: Settings) -> Result<Settings, String> {
    let valid = settings.validate()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Cannot create settings directory: {e}"))?;
    }
    let text = serde_json::to_string_pretty(&valid).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("Cannot write settings: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Cannot save settings: {e}")
    })?;
    Ok(valid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("eve-settings-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("settings.json")
    }

    #[test]
    fn defaults_are_valid() {
        let s = Settings::default().validate().unwrap();
        assert_eq!(s.schema_version, CURRENT_SCHEMA_VERSION);
        assert!(!s.theme.cursor_spotlight);
    }

    #[test]
    fn rejects_bad_language_preset_and_colours() {
        let mut settings = Settings::default();
        settings.language = "fr".into();
        assert!(settings.validate().is_err());

        let mut settings = Settings::default();
        settings.theme.preset = "neon".into();
        assert!(settings.validate().is_err());

        let mut settings = Settings::default();
        settings.theme.colors.insert("panel".into(), "red".into());
        assert!(settings.validate().is_err());

        let mut settings = Settings::default();
        settings.theme.colors.insert("unknown".into(), "#000000".into());
        assert!(settings.validate().is_err());
    }

    #[test]
    fn accepts_amoled_and_validates_new_v2_fields() {
        let mut settings = Settings::default();
        settings.theme.preset = "amoled".into();
        settings.theme.blur_intensity = 30;
        settings.theme.panel_opacity = 80;
        settings.theme.cursor_spotlight = true;
        settings.shortcuts.insert("playPause".into(), "Ctrl+Space".into());
        assert!(settings.validate().is_ok());

        let mut bad_blur = Settings::default();
        bad_blur.theme.blur_intensity = 99;
        assert!(bad_blur.validate().is_err());

        let mut bad_opacity = Settings::default();
        bad_opacity.theme.panel_opacity = 10;
        assert!(bad_opacity.validate().is_err());

        let mut bad_threads = Settings::default();
        bad_threads.performance.onnx_threads = 0;
        assert!(bad_threads.validate().is_err());

        let mut bad_autosave = Settings::default();
        bad_autosave.files.autosave_interval_sec = 45;
        assert!(bad_autosave.validate().is_err());
    }

    #[test]
    fn fills_missing_colour_keys_from_defaults() {
        let mut settings = Settings::default();
        settings.theme.colors.remove("accent");
        let valid = settings.validate().unwrap();
        assert_eq!(valid.theme.colors["accent"], "#F2CD65");
    }

    #[test]
    fn missing_file_returns_defaults_and_save_round_trips() {
        let path = temp_file("roundtrip");
        assert_eq!(load_from(&path).unwrap(), Settings::default());

        let mut settings = Settings::default();
        settings.language = "ja".into();
        settings.theme.preset = "custom".into();
        settings.theme.colors.insert("bar".into(), "#123456".into());
        settings.theme.cursor_spotlight = true;
        settings.performance.onnx_threads = 6;
        settings.files.max_backups = 5;
        settings.privacy.allow_cloud_providers = false;
        settings.shortcuts.insert("save".into(), "Ctrl+Alt+S".into());
        let saved = save_to(&path, settings).unwrap();
        assert_eq!(load_from(&path).unwrap(), saved);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn old_settings_with_track_colours_still_load_and_migrate_to_v2() {
        let path = temp_file("old-track-colours");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            r##"{"language":"ru","theme":{"preset":"concept","trackColors":["#FF0000","#1EFF00","#004AFF"]}}"##,
        )
        .unwrap();
        let loaded = load_from(&path).unwrap();
        assert_eq!(loaded.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(loaded.language, "ru");
        assert_eq!(loaded.theme.colors["accent"], "#F2CD65");
        assert!(loaded.theme.frosted_glass);
        assert!(!loaded.theme.cursor_spotlight);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn corrupt_file_is_reported() {
        let path = temp_file("corrupt");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{ not json").unwrap();
        assert!(load_from(&path).is_err());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
