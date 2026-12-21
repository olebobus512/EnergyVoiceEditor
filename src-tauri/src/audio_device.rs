use cpal::traits::{DeviceTrait, HostTrait};
use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceInfo {
    pub name: String,
    pub is_default: bool,
    pub sample_rates: Vec<u32>,
    pub channels: Vec<u16>,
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

#[tauri::command]
pub fn list_audio_devices() -> Vec<AudioDeviceInfo> {
    discover_output_devices()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_discovery_never_panics() {
        let _devices = discover_output_devices();
    }
}
