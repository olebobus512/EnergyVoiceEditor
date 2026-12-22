//! Connection checks for optional cloud voice providers (Azure AI Speech, Google Gemini TTS).
//! API keys live in the OS credential vault; nothing here performs synthesis yet.

use crate::credentials;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const AZURE_SPEECH_KEY_HEADER: &str = "Ocp-Apim-Subscription-Key";
const GOOGLE_GEMINI_MODELS_URL: &str = "https://generativelanguage.googleapis.com/v1beta/models";

fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

/// Azure regions are plain identifiers such as "westeurope" or "eastus2".
/// Restricting the charset also keeps the region safe to embed in the hostname.
fn validate_azure_region(region: &str) -> Result<String, String> {
    let normalized = region.trim().to_ascii_lowercase();
    if normalized.len() < 3
        || normalized.len() > 32
        || !normalized.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        return Err("Azure region must look like \"westeurope\" (letters and digits only)".into());
    }
    Ok(normalized)
}

fn map_status_error(provider: &str, status: reqwest::StatusCode) -> String {
    match status.as_u16() {
        401 | 403 => format!("Invalid {provider} API key (HTTP {})", status.as_u16()),
        404 => format!("{provider} endpoint not found (HTTP 404). Check the Azure region."),
        429 => format!("{provider} quota exceeded or rate limited (HTTP 429)"),
        code => format!("{provider} API error (HTTP {code})"),
    }
}

fn azure_token_url(region: &str) -> String {
    format!("https://{region}.api.cognitive.microsoft.com/sts/v1.0/issueToken")
}

fn test_azure(region: &str, key: &str) -> Result<String, String> {
    let region = validate_azure_region(region)?;
    let client = http_client()?;
    let resp = client
        .post(azure_token_url(&region))
        .header(AZURE_SPEECH_KEY_HEADER, key)
        .header("Content-Length", "0")
        .send()
        .map_err(|e| format!("Network error connecting to Azure Speech: {e}"))?;
    if !resp.status().is_success() {
        return Err(map_status_error("Azure Speech", resp.status()));
    }
    Ok(format!("Connected · Azure Speech token issued ({region})"))
}

fn parse_google_model_count(body: &serde_json::Value) -> usize {
    body.get("models")
        .and_then(|m| m.as_array())
        .map(|models| models.len())
        .unwrap_or(0)
}

fn test_google(key: &str) -> Result<String, String> {
    let client = http_client()?;
    let resp = client
        .get(GOOGLE_GEMINI_MODELS_URL)
        .header("x-goog-api-key", key)
        .send()
        .map_err(|e| format!("Network error connecting to Google Gemini: {e}"))?;
    if !resp.status().is_success() {
        return Err(map_status_error("Google Gemini", resp.status()));
    }
    let raw = resp
        .bytes()
        .map_err(|e| format!("Failed reading Google Gemini response: {e}"))?;
    let body: serde_json::Value = serde_json::from_slice(&raw)
        .map_err(|e| format!("Invalid Google Gemini response: {e}"))?;
    let count = parse_google_model_count(&body);
    Ok(format!("Connected · {count} Gemini model(s) visible"))
}

fn azure_region_setting(app: &AppHandle) -> Option<String> {
    app.path()
        .app_config_dir()
        .ok()
        .and_then(|d| crate::settings::load_from(&d.join("settings.json")).ok())
        .and_then(|s| s.voice_providers.azure_region)
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty())
}

#[tauri::command]
pub async fn provider_test_connection(app: AppHandle, provider_id: String) -> Result<String, String> {
    crate::elevenlabs::ensure_cloud_allowed(&app)?;
    if !matches!(provider_id.as_str(), "azure-speech" | "google-gemini-tts") {
        return Err(format!("Connection check is not supported for provider: {provider_id}"));
    }
    let region = if provider_id == "azure-speech" {
        Some(azure_region_setting(&app).ok_or_else(|| {
            "Azure region is not set. Enter a region such as \"westeurope\" and save it first."
                .to_string()
        })?)
    } else {
        None
    };
    tauri::async_runtime::spawn_blocking(move || {
        let key = credentials::get_key_for(&provider_id)?
            .ok_or_else(|| "API key is not configured".to_string())?;
        match provider_id.as_str() {
            "azure-speech" => test_azure(region.as_deref().unwrap_or_default(), &key),
            "google-gemini-tts" => test_google(&key),
            other => Err(format!("Connection check is not supported for provider: {other}")),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn azure_region_validation_accepts_real_regions_and_rejects_host_injection() {
        assert_eq!(validate_azure_region(" WestEurope ").unwrap(), "westeurope");
        assert_eq!(validate_azure_region("eastus2").unwrap(), "eastus2");
        assert!(validate_azure_region("").is_err());
        assert!(validate_azure_region("ab").is_err());
        assert!(validate_azure_region("westeurope.evil.com").is_err());
        assert!(validate_azure_region("west/us").is_err());
        assert!(validate_azure_region(&"a".repeat(33)).is_err());
    }

    #[test]
    fn azure_token_url_uses_region_subdomain() {
        assert_eq!(
            azure_token_url("westeurope"),
            "https://westeurope.api.cognitive.microsoft.com/sts/v1.0/issueToken"
        );
    }

    #[test]
    fn google_model_count_handles_missing_or_odd_payloads() {
        assert_eq!(parse_google_model_count(&serde_json::json!({})), 0);
        assert_eq!(parse_google_model_count(&serde_json::json!({"models": "nope"})), 0);
        assert_eq!(
            parse_google_model_count(&serde_json::json!({"models": [{}, {}, {}]})),
            3
        );
    }

    #[test]
    fn status_errors_are_provider_specific() {
        assert!(map_status_error("Azure Speech", reqwest::StatusCode::UNAUTHORIZED).contains("Azure Speech"));
        assert!(map_status_error("Google Gemini", reqwest::StatusCode::TOO_MANY_REQUESTS).contains("429"));
        assert!(map_status_error("Google Gemini", reqwest::StatusCode::BAD_GATEWAY).contains("502"));
    }
}
