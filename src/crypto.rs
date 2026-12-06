use aes_gcm::{
    aead::{Aead, AeadCore, KeyInit, OsRng},
    Aes256Gcm, Nonce,
};
use argon2::{
    password_hash::rand_core::RngCore,
    Argon2,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use zeroize::Zeroize;

const KDF_SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
const KEY_LEN: usize = 32;
const MAX_NOTE_SIZE: usize = 1_048_576;

#[derive(Clone)]
pub struct SecretString {
    inner: String,
}

impl Zeroize for SecretString {
    fn zeroize(&mut self) {
        self.inner.zeroize();
    }
}

impl zeroize::ZeroizeOnDrop for SecretString {}

impl SecretString {
    pub fn new(s: String) -> Self {
        Self { inner: s }
    }

    pub fn as_str(&self) -> &str {
        &self.inner
    }

    pub fn expose_secret(&self) -> &str {
        &self.inner
    }
}

impl Drop for SecretString {
    fn drop(&mut self) {
        self.inner.zeroize();
    }
}

impl AsRef<str> for SecretString {
    fn as_ref(&self) -> &str {
        &self.inner
    }
}

impl std::fmt::Debug for SecretString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecretString")
            .field("len", &self.inner.len())
            .finish()
    }
}

impl Serialize for SecretString {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str("***REDACTED***")
    }
}

impl<'de> Deserialize<'de> for SecretString {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        Ok(SecretString::new(s))
    }
}

pub type SharedSecret = Arc<SecretString>;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct EncryptedEnvelope {
    pub kdf_salt: String,
    pub nonce: String,
    pub ciphertext: String,
}

impl EncryptedEnvelope {
    pub fn encrypt(data: &[u8], passphrase: &str) -> Result<Self, String> {
        if data.len() > MAX_NOTE_SIZE {
            return Err(format!("Data exceeds maximum size of {} bytes", MAX_NOTE_SIZE));
        }

        let mut salt = [0u8; KDF_SALT_LEN];
        OsRng.fill_bytes(&mut salt);

        let argon2 = Argon2::new(
            argon2::Algorithm::Argon2id,
            argon2::Version::V0x13,
            argon2::Params::new(65536, 3, 1, Some(KEY_LEN)).map_err(|e| e.to_string())?,
        );

        let mut key = [0u8; KEY_LEN];
        argon2
            .hash_password_into(passphrase.as_bytes(), &salt, &mut key)
            .map_err(|e| e.to_string())?;

        let cipher = Aes256Gcm::new(&key.into());
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let ciphertext = cipher
            .encrypt(&nonce, data)
            .map_err(|e| format!("Encryption failed: {}", e))?;

        Ok(EncryptedEnvelope {
            kdf_salt: STANDARD.encode(&salt),
            nonce: STANDARD.encode(nonce.as_slice()),
            ciphertext: STANDARD.encode(&ciphertext),
        })
    }

    pub fn decrypt(&self, passphrase: &str) -> Result<Vec<u8>, String> {
        let salt = STANDARD.decode(&self.kdf_salt).map_err(|e| e.to_string())?;
        if salt.len() != KDF_SALT_LEN {
            return Err("Invalid salt length".to_string());
        }

        let argon2 = Argon2::new(
            argon2::Algorithm::Argon2id,
            argon2::Version::V0x13,
            argon2::Params::new(65536, 3, 1, Some(KEY_LEN)).map_err(|e| e.to_string())?,
        );

        let mut key = [0u8; KEY_LEN];
        argon2
            .hash_password_into(passphrase.as_bytes(), &salt, &mut key)
            .map_err(|e| e.to_string())?;

        let cipher = Aes256Gcm::new(&key.into());
        let nonce = STANDARD.decode(&self.nonce).map_err(|e| e.to_string())?;
        if nonce.len() != NONCE_LEN {
            return Err("Invalid nonce length".to_string());
        }
        let nonce = Nonce::from_slice(&nonce);

        let ciphertext = STANDARD.decode(&self.ciphertext).map_err(|e| e.to_string())?;
        if ciphertext.len() < TAG_LEN {
            return Err("Ciphertext too short".to_string());
        }

        let plaintext = cipher
            .decrypt(nonce, ciphertext.as_ref())
            .map_err(|e| format!("Decryption failed: {}", e))?;

        if plaintext.len() > MAX_NOTE_SIZE {
            return Err("Decrypted data exceeds maximum size".to_string());
        }

        Ok(plaintext)
    }
}

pub fn derive_key(passphrase: &str, salt: &[u8]) -> Result<[u8; KEY_LEN], String> {
    let argon2 = Argon2::new(
        argon2::Algorithm::Argon2id,
        argon2::Version::V0x13,
        argon2::Params::new(65536, 3, 1, Some(KEY_LEN)).map_err(|e| e.to_string())?,
    );
    let mut key = [0u8; KEY_LEN];
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|e| e.to_string())?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encrypt_decrypt_roundtrip() {
        let data = b"Hello, world! This is a test note with some content.";
        let passphrase = "test-passphrase-123";

        let envelope = EncryptedEnvelope::encrypt(data, passphrase).unwrap();
        let decrypted = envelope.decrypt(passphrase).unwrap();

        assert_eq!(decrypted, data);
    }

    #[test]
    fn test_wrong_passphrase_fails() {
        let data = b"Secret data";
        let envelope = EncryptedEnvelope::encrypt(data, "correct-passphrase").unwrap();
        let result = envelope.decrypt("wrong-passphrase");
        assert!(result.is_err());
    }

    #[test]
    fn test_empty_data() {
        let data = b"";
        let passphrase = "pass";
        let envelope = EncryptedEnvelope::encrypt(data, passphrase).unwrap();
        let decrypted = envelope.decrypt(passphrase).unwrap();
        assert_eq!(decrypted, data);
    }

    #[test]
    fn test_large_data() {
        let data = vec![b'x'; MAX_NOTE_SIZE];
        let passphrase = "pass";
        let envelope = EncryptedEnvelope::encrypt(&data, passphrase).unwrap();
        let decrypted = envelope.decrypt(passphrase).unwrap();
        assert_eq!(decrypted, data);
    }

    #[test]
    fn test_oversized_data_fails() {
        let data = vec![b'x'; MAX_NOTE_SIZE + 1];
        let passphrase = "pass";
        let result = EncryptedEnvelope::encrypt(&data, passphrase);
        assert!(result.is_err());
    }

    #[test]
    fn test_secret_string_zeroize() {
        let mut secret = SecretString::new("sensitive".to_string());
        assert_eq!(secret.as_str(), "sensitive");
        secret.zeroize();
        assert_eq!(secret.as_str(), "");
    }

    #[test]
    fn test_shared_secret() {
        let secret = SharedSecret::new(SecretString::new("shared".to_string()));
        let cloned = secret.clone();
        assert_eq!(secret.as_str(), cloned.as_str());
    }
}