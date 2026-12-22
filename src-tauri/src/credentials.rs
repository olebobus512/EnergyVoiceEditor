//! Secure OS credential storage for cloud voice provider API keys.
//! Keys are stored in Windows Credential Manager and never written to JSON, logs, or source code.

const SERVICE: &str = "com.suharikstudios.energyvoiceeditor";
const ELEVENLABS_ACCOUNT: &str = "elevenlabs_api_key";
const AZURE_ACCOUNT: &str = "azure_api_key";
const GOOGLE_ACCOUNT: &str = "google_api_key";

/// Map a public provider id to its credential-vault account name.
/// Only known cloud providers are accepted so arbitrary ids can never
/// create or overwrite unrelated vault entries.
fn account_for(provider_id: &str) -> Result<&'static str, String> {
    match provider_id {
        "elevenlabs" => Ok(ELEVENLABS_ACCOUNT),
        "azure-speech" => Ok(AZURE_ACCOUNT),
        "google-gemini-tts" => Ok(GOOGLE_ACCOUNT),
        other => Err(format!("Unknown cloud voice provider: {other}")),
    }
}

const ELEVENLABS: &str = "elevenlabs";

fn entry(account: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, account).map_err(|e| format!("Credential vault error: {e}"))
}

fn validate_api_key(api_key: &str) -> Result<&str, String> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return Err("API key must be a non-empty string".into());
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("API key cannot contain whitespace or control characters".into());
    }
    Ok(trimmed)
}

pub fn get_key_for(provider_id: &str) -> Result<Option<String>, String> {
    let account = account_for(provider_id)?;
    match entry(account)?.get_password() {
        Ok(secret) if !secret.trim().is_empty() => Ok(Some(secret)),
        Ok(_) => Ok(None),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("Cannot read API key from credential vault: {e}")),
    }
}

pub fn has_key_for(provider_id: &str) -> bool {
    get_key_for(provider_id).ok().flatten().is_some()
}

pub fn set_key_for(provider_id: &str, api_key: &str) -> Result<(), String> {
    let account = account_for(provider_id)?;
    let trimmed = validate_api_key(api_key)?;
    entry(account)?
        .set_password(trimmed)
        .map_err(|e| format!("Cannot save API key in credential vault: {e}"))
}

pub fn delete_key_for(provider_id: &str) -> Result<(), String> {
    let account = account_for(provider_id)?;
    match entry(account)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Cannot delete API key: {e}")),
    }
}

/// ElevenLabs helpers kept for the existing ElevenLabs studio commands.
pub fn get_key() -> Result<Option<String>, String> {
    get_key_for(ELEVENLABS)
}

pub fn has_key() -> bool {
    has_key_for(ELEVENLABS)
}

#[tauri::command]
pub fn elevenlabs_set_api_key(api_key: String) -> Result<(), String> {
    set_key_for(ELEVENLABS, &api_key)
}

#[tauri::command]
pub fn elevenlabs_has_api_key() -> bool {
    has_key()
}

#[tauri::command]
pub fn elevenlabs_delete_api_key() -> Result<(), String> {
    delete_key_for(ELEVENLABS)
}

#[tauri::command]
pub fn provider_set_api_key(provider_id: String, api_key: String) -> Result<(), String> {
    set_key_for(&provider_id, &api_key)
}

#[tauri::command]
pub fn provider_has_api_key(provider_id: String) -> bool {
    matches!(account_for(&provider_id), Ok(_)) && has_key_for(&provider_id)
}

#[tauri::command]
pub fn provider_delete_api_key(provider_id: String) -> Result<(), String> {
    delete_key_for(&provider_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_cloud_providers_map_to_distinct_vault_accounts() {
        let el = account_for("elevenlabs").unwrap();
        let azure = account_for("azure-speech").unwrap();
        let google = account_for("google-gemini-tts").unwrap();
        assert_ne!(el, azure);
        assert_ne!(azure, google);
        assert_ne!(el, google);
    }

    #[test]
    fn unknown_provider_is_rejected_before_touching_the_vault() {
        assert!(account_for("local-speech").is_err());
        assert!(account_for("kokoro-tts").is_err());
        assert!(account_for("../elevenlabs").is_err());
        assert!(set_key_for("local-speech", "sk-test").is_err());
        assert!(delete_key_for("unknown").is_err());
        assert!(!provider_has_api_key("unknown".into()));
    }

    #[test]
    fn api_key_validation_matches_original_rules() {
        assert_eq!(validate_api_key("  sk-abc  ").unwrap(), "sk-abc");
        assert!(validate_api_key("").is_err());
        assert!(validate_api_key("   ").is_err());
        assert!(validate_api_key("key with space").is_err());
        assert!(validate_api_key(&"a".repeat(513)).is_err());
        assert!(validate_api_key(&"a".repeat(512)).is_ok());
    }
}
