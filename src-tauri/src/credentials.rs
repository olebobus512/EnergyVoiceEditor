//! Secure OS credential storage for cloud voice provider API keys.
//! Keys are stored in Windows Credential Manager and never written to JSON, logs, or source code.

const SERVICE: &str = "com.suharikstudios.energyvoiceeditor";
const ELEVENLABS_ACCOUNT: &str = "elevenlabs_api_key";

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, ELEVENLABS_ACCOUNT)
        .map_err(|e| format!("Credential vault error: {e}"))
}

pub fn get_key() -> Result<Option<String>, String> {
    match entry()?.get_password() {
        Ok(secret) if !secret.trim().is_empty() => Ok(Some(secret)),
        Ok(_) => Ok(None),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("Cannot read API key from credential vault: {e}")),
    }
}

pub fn has_key() -> bool {
    get_key().ok().flatten().is_some()
}

#[tauri::command]
pub fn elevenlabs_set_api_key(api_key: String) -> Result<(), String> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return Err("API key must be a non-empty string".into());
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("API key cannot contain whitespace or control characters".into());
    }
    entry()?
        .set_password(trimmed)
        .map_err(|e| format!("Cannot save API key in credential vault: {e}"))
}

#[tauri::command]
pub fn elevenlabs_has_api_key() -> bool {
    has_key()
}

#[tauri::command]
pub fn elevenlabs_delete_api_key() -> Result<(), String> {
    match entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Cannot delete API key: {e}")),
    }
}
