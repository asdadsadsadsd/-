use crate::crypto::SecretString;
use crate::sync::SyncConfig;
use keyring::Entry;
use std::path::PathBuf;
use std::sync::Arc;
use zeroize::Zeroizing;

const SERVICE_NAME: &str = "gpui-notes";
const KEYRING_ACCOUNT: &str = "sync-token";
const PASSPHRASE_ACCOUNT: &str = "notes-passphrase";
const CONFIG_FILE: &str = "sync.json";
const APP_DIR: &str = "gpui-notes";

pub fn store_token(token: &str) -> Result<(), String> {
    let entry = Entry::new(SERVICE_NAME, KEYRING_ACCOUNT).map_err(|e| e.to_string())?;
    entry.set_password(token).map_err(|e| e.to_string())
}

pub fn load_token() -> Result<Option<Arc<SecretString>>, String> {
    let entry = Entry::new(SERVICE_NAME, KEYRING_ACCOUNT).map_err(|e| e.to_string())?;
    match entry.get_password() {
        Ok(token) => Ok(Some(Arc::new(SecretString::new(token)))),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn delete_token() -> Result<(), String> {
    let entry = Entry::new(SERVICE_NAME, KEYRING_ACCOUNT).map_err(|e| e.to_string())?;
    match entry.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

pub fn store_passphrase(passphrase: &str) -> Result<(), String> {
    let entry = Entry::new(SERVICE_NAME, PASSPHRASE_ACCOUNT).map_err(|e| e.to_string())?;
    entry.set_password(passphrase).map_err(|e| e.to_string())
}

pub fn load_passphrase() -> Result<Option<Arc<SecretString>>, String> {
    let entry = Entry::new(SERVICE_NAME, PASSPHRASE_ACCOUNT).map_err(|e| e.to_string())?;
    match entry.get_password() {
        Ok(passphrase) => Ok(Some(Arc::new(SecretString::new(passphrase)))),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn delete_passphrase() -> Result<(), String> {
    let entry = Entry::new(SERVICE_NAME, PASSPHRASE_ACCOUNT).map_err(|e| e.to_string())?;
    match entry.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

pub fn validate_token_format(token: &str) -> Result<(), String> {
    if token.is_empty() {
        return Err("Token cannot be empty".to_string());
    }
    // GitHub tokens: classic (ghp_), fine-grained (github_pat_), GitHub App (ghu_, ghs_, ghr_, gho_)
    // Accept any gh*_ or github_pat_ prefix for broader compatibility
    let valid_prefix = token.starts_with("ghp_")
        || token.starts_with("github_pat_")
        || token.starts_with("ghu_")
        || token.starts_with("ghs_")
        || token.starts_with("ghr_")
        || token.starts_with("gho_");
    if !valid_prefix {
        return Err("Invalid token format. Expected GitHub Personal Access Token (ghp_...), Fine-grained PAT (github_pat_...), or GitHub App token (gh*_...)".to_string());
    }
    if token.len() < 20 {
        return Err("Token appears too short".to_string());
    }
    // Prevent excessively long tokens that could cause buffer issues
    if token.len() > 500 {
        return Err("Token exceeds maximum length".to_string());
    }
    Ok(())
}

/// Comprueba el token contra la API de GitHub (se ejecuta en el runtime de Tokio).
pub async fn test_token(token: &str) -> Result<(), String> {
    // Copia que se borra de memoria al terminar, igual que el resto de secretos.
    let token = Zeroizing::new(token.to_owned());
    crate::net::run(async move { test_token_impl(&token).await }).await
}

async fn test_token_impl(token: &str) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .user_agent("gpui-notes/0.1.0")
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get("https://api.github.com/user")
        .bearer_auth(token)
        .header("Accept", "application/vnd.github.v3+json")
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if !resp.status().is_success() {
        let status = resp.status();
        return Err(match status.as_u16() {
            401 => "Invalid token or token expired".to_string(),
            403 => "Token lacks required permissions".to_string(),
            _ => format!("GitHub API error: {}", status),
        });
    }

    Ok(())
}

fn config_dir() -> PathBuf {
    let mut p = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    p.push(APP_DIR);
    p
}

fn config_path() -> PathBuf {
    config_dir().join(CONFIG_FILE)
}

pub fn save_sync_config(config: &SyncConfig) -> Result<(), String> {
    let dir = config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&dir).map_err(|e| e.to_string())?.permissions();
        perms.set_mode(0o700);
        std::fs::set_permissions(&dir, perms).map_err(|e| e.to_string())?;
    }

    let json = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;

    let tmp = config_path().with_extension("json.tmp");
    {
        #[cfg(unix)]
        {
            use std::fs::OpenOptions;
            use std::os::unix::fs::OpenOptionsExt;
            let mut file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&tmp)
                .map_err(|e| e.to_string())?;
            use std::io::Write;
            file.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
            file.flush().map_err(|e| e.to_string())?;
        }
        #[cfg(not(unix))]
        {
            std::fs::write(&tmp, &json).map_err(|e| e.to_string())?;
        }
    }

    std::fs::rename(&tmp, config_path()).map_err(|e| e.to_string())
}

pub fn load_sync_config() -> Result<Option<SyncConfig>, String> {
    let path = config_path();
    if !path.exists() {
        return Ok(None);
    }
    let json = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let config: SyncConfig = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    Ok(Some(config))
}

pub fn delete_sync_config() -> Result<(), String> {
    let path = config_path();
    if path.exists() {
        std::fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}