use aes_gcm::{
    aead::{Aead, AeadCore, KeyInit, OsRng},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use keyring::Entry;
use rand::RngCore;
use std::path::PathBuf;
use zeroize::Zeroize;

const SERVICE_NAME: &str = "gpui-notes";
const KEYRING_ACCOUNT: &str = "sync-token";
const CONFIG_FILE: &str = "sync.enc";
const APP_DIR: &str = "gpui-notes";

struct EncryptionKey([u8; 32]);

impl Zeroize for EncryptionKey {
    fn zeroize(&mut self) {
        self.0.zeroize();
    }
}

impl Drop for EncryptionKey {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl EncryptionKey {
    fn derive() -> Result<Self, String> {
        let entry = Entry::new(SERVICE_NAME, KEYRING_ACCOUNT).map_err(|e| e.to_string())?;

        let master_key = match entry.get_password() {
            Ok(key) => {
                let decoded = STANDARD.decode(&key).map_err(|e| e.to_string())?;
                if decoded.len() != 32 {
                    return Err("Invalid master key length".to_string());
                }
                let mut arr = [0u8; 32];
                arr.copy_from_slice(&decoded);
                arr
            }
            Err(keyring::Error::NoEntry) => {
                let mut key = [0u8; 32];
                OsRng.fill_bytes(&mut key);
                let encoded = STANDARD.encode(&key);
                entry.set_password(&encoded).map_err(|e| e.to_string())?;
                key
            }
            Err(e) => return Err(e.to_string()),
        };

        Ok(EncryptionKey(master_key))
    }
}

struct EncryptedData {
    nonce: [u8; 12],
    ciphertext: Vec<u8>,
}

impl Zeroize for EncryptedData {
    fn zeroize(&mut self) {
        self.nonce.zeroize();
        self.ciphertext.zeroize();
    }
}

impl Drop for EncryptedData {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl EncryptedData {
    fn encrypt(data: &[u8], key: &EncryptionKey) -> Result<Self, String> {
        let cipher = Aes256Gcm::new(&key.0.into());
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let ciphertext = cipher
            .encrypt(&nonce, data)
            .map_err(|e| format!("Encryption failed: {}", e))?;
        Ok(EncryptedData {
            nonce: nonce.into(),
            ciphertext,
        })
    }

    fn decrypt(&self, key: &EncryptionKey) -> Result<Vec<u8>, String> {
        let cipher = Aes256Gcm::new(&key.0.into());
        let nonce = Nonce::from_slice(&self.nonce);
        cipher
            .decrypt(nonce, self.ciphertext.as_ref())
            .map_err(|e| format!("Decryption failed: {}", e))
    }

    fn to_base64(&self) -> String {
        let mut combined = Vec::with_capacity(12 + self.ciphertext.len());
        combined.extend_from_slice(&self.nonce);
        combined.extend_from_slice(&self.ciphertext);
        STANDARD.encode(&combined)
    }

    fn from_base64(encoded: &str) -> Result<Self, String> {
        let decoded = STANDARD.decode(encoded).map_err(|e| e.to_string())?;
        if decoded.len() < 12 {
            return Err("Invalid encrypted data".to_string());
        }
        let mut nonce = [0u8; 12];
        nonce.copy_from_slice(&decoded[..12]);
        Ok(EncryptedData {
            nonce,
            ciphertext: decoded[12..].to_vec(),
        })
    }
}

fn config_path() -> PathBuf {
    let mut p = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    p.push(APP_DIR);
    p.push(CONFIG_FILE);
    p
}

fn ensure_config_dir() -> Result<(), String> {
    let path = config_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn store_token(token: &str) -> Result<(), String> {
    let key = EncryptionKey::derive()?;
    let encrypted = EncryptedData::encrypt(token.as_bytes(), &key)?;
    ensure_config_dir()?;
    std::fs::write(config_path(), encrypted.to_base64()).map_err(|e| e.to_string())
}

pub fn load_token() -> Result<Option<String>, String> {
    let path = config_path();
    if !path.exists() {
        return Ok(None);
    }
    let encoded = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let encrypted = EncryptedData::from_base64(&encoded)?;
    let key = EncryptionKey::derive()?;
    let decrypted = encrypted.decrypt(&key)?;
    let token = String::from_utf8(decrypted).map_err(|e| e.to_string())?;
    Ok(Some(token))
}

pub fn delete_token() -> Result<(), String> {
    let path = config_path();
    if path.exists() {
        std::fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    let entry = Entry::new(SERVICE_NAME, KEYRING_ACCOUNT).map_err(|e| e.to_string())?;
    entry.delete_credential().map_err(|e| e.to_string())
}

pub fn validate_token_format(token: &str) -> Result<(), String> {
    if token.is_empty() {
        return Err("Token cannot be empty".to_string());
    }
    if !token.starts_with("ghp_") && !token.starts_with("github_pat_") {
        return Err("Invalid token format. Expected GitHub Personal Access Token (ghp_...) or Fine-grained PAT (github_pat_...)".to_string());
    }
    if token.len() < 20 {
        return Err("Token appears too short".to_string());
    }
    Ok(())
}

pub async fn test_token(token: &str) -> Result<(), String> {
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