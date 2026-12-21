use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceInfo {
    pub name: String,
    pub is_default: bool,
    pub sample_rates: Vec<u32>,
    pub channels: Vec<u16>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AudioEnvironmentInfo {
    pub backend: String,
    pub output_devices: Vec<AudioDeviceInfo>,
    pub input_devices: Vec<AudioDeviceInfo>,
}

pub fn discover_output_devices() -> Vec<AudioDeviceInfo> {
    let host = cpal::default_host();
    let default_name = host.default_output_device().and_then(|d| d.name().ok());
    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for device in devices {
        let Ok(name) = device.name() else { continue };
        let is_default = default_name.as_deref() == Some(name.as_str());
        let mut rates = Vec::new();
        let mut channels = Vec::new();
        if let Ok(configs) = device.supported_output_configs() {
            for cfg in configs {
                let ch = cfg.channels();
                if !channels.contains(&ch) {
                    channels.push(ch);
                }
                let min_r = cfg.min_sample_rate().0;
                let max_r = cfg.max_sample_rate().0;
                for candidate in [44100, 48000, 88200, 96000, 192000] {
                    if candidate >= min_r && candidate <= max_r && !rates.contains(&candidate) {
                        rates.push(candidate);
                    }
                }
            }
        }
        rates.sort();
        channels.sort();
        out.push(AudioDeviceInfo {
            name,
            is_default,
            sample_rates: rates,
            channels,
        });
    }
    out.sort_by(|a, b| b.is_default.cmp(&a.is_default).then_with(|| a.name.cmp(&b.name)));
    out
}

pub fn discover_input_devices() -> Vec<AudioDeviceInfo> {
    let host = cpal::default_host();
    let default_name = host.default_input_device().and_then(|d| d.name().ok());
    let Ok(devices) = host.input_devices() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for device in devices {
        let Ok(name) = device.name() else { continue };
        let is_default = default_name.as_deref() == Some(name.as_str());
        let mut rates = Vec::new();
        let mut channels = Vec::new();
        if let Ok(configs) = device.supported_input_configs() {
            for cfg in configs {
                let ch = cfg.channels();
                if !channels.contains(&ch) {
                    channels.push(ch);
                }
                let min_r = cfg.min_sample_rate().0;
                let max_r = cfg.max_sample_rate().0;
                for candidate in [44100, 48000, 88200, 96000, 192000] {
                    if candidate >= min_r && candidate <= max_r && !rates.contains(&candidate) {
                        rates.push(candidate);
                    }
                }
            }
        }
        rates.sort();
        channels.sort();
        out.push(AudioDeviceInfo {
            name,
            is_default,
            sample_rates: rates,
            channels,
        });
    }
    out.sort_by(|a, b| b.is_default.cmp(&a.is_default).then_with(|| a.name.cmp(&b.name)));
    out
}

#[tauri::command]
pub fn list_audio_devices() -> Vec<AudioDeviceInfo> {
    discover_output_devices()
}

#[tauri::command]
pub fn list_audio_environment() -> AudioEnvironmentInfo {
    let host = cpal::default_host();
    AudioEnvironmentInfo {
        backend: host.id().name().to_string(),
        output_devices: discover_output_devices(),
        input_devices: discover_input_devices(),
    }
}

#[tauri::command]
pub async fn test_audio_output(device_name: Option<String>, sample_rate: Option<u32>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let host = cpal::default_host();
        let device = match device_name.as_deref().filter(|s| !s.is_empty()) {
            Some(target) => host
                .output_devices()
                .map_err(|e| format!("Failed listing audio devices: {e}"))?
                .find(|d| d.name().ok().as_deref() == Some(target))
                .ok_or_else(|| format!("Output device not found: {target}"))?,
            None => host
                .default_output_device()
                .ok_or_else(|| "No default audio output device available".to_string())?,
        };
        let mut config: cpal::StreamConfig = device
            .default_output_config()
            .map_err(|e| format!("Cannot query output format: {e}"))?
            .into();
        if let Some(requested) = sample_rate {
            if let Ok(mut supported) = device.supported_output_configs() {
                if supported.any(|c| requested >= c.min_sample_rate().0 && requested <= c.max_sample_rate().0) {
                    config.sample_rate = cpal::SampleRate(requested);
                }
            }
        }
        let channels = usize::from(config.channels.max(1));
        let rate = config.sample_rate.0 as f32;
        let total_frames = (rate * 0.35) as usize;
        let cursor = Arc::new(AtomicUsize::new(0));
        let cursor_cb = cursor.clone();
        let stream = device
            .build_output_stream(
                &config,
                move |data: &mut [f32], _| {
                    for frame in data.chunks_mut(channels) {
                        let idx = cursor_cb.fetch_add(1, Ordering::Relaxed);
                        let val = if idx < total_frames {
                            let t = idx as f32 / rate;
                            let env = (t / 0.02).min(1.0) * ((0.35 - t) / 0.08).clamp(0.0, 1.0);
                            (std::f32::consts::TAU * 440.0 * t).sin() * env * 0.18
                        } else {
                            0.0
                        };
                        for sample in frame.iter_mut() {
                            *sample = val;
                        }
                    }
                },
                |_| {},
                None,
            )
            .map_err(|e| format!("Cannot open audio stream: {e}"))?;
        stream.play().map_err(|e| format!("Cannot start audio test playback: {e}"))?;
        std::thread::sleep(Duration::from_millis(420));
        drop(stream);
        Ok(format!("OK ({} Hz)", config.sample_rate.0))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_discovery_never_panics() {
        let _devices = discover_output_devices();
        let _inputs = discover_input_devices();
    }
}
