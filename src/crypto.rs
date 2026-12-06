use aes_gcm::{
    aead::{Aead, AeadCore, KeyInit, OsRng, Payload},
    Aes256Gcm, Nonce,
};
use argon2::{
    password_hash::rand_core::RngCore,
    Argon2,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

const KDF_SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
const KEY_LEN: usize = 32;
const MAX_PAYLOAD: usize = 10_485_760;
#[allow(dead_code)]
const MAX_NOTE_SIZE: usize = 1_048_576;
const AAD: &[u8] = b"gpui-notes-v1";

pub struct SecretString {
    inner: String,
}

impl Zeroize for SecretString {
    fn zeroize(&mut self) {
        self.inner.zeroize();
    }
}

impl ZeroizeOnDrop for SecretString {}

impl SecretString {
    pub fn new(s: String) -> Self {
        Self { inner: s }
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
        f.write_str("SecretString(*** )")
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct EncryptedEnvelope {
    pub v: u8,
    pub kdf: String,
    pub kdf_salt: String,
    pub nonce: String,
    pub ciphertext: String,
}

impl EncryptedEnvelope {
    pub fn encrypt(data: &[u8], passphrase: &str) -> Result<Self, String> {
        if data.len() > MAX_PAYLOAD {
            return Err(format!("Data exceeds maximum size of {} bytes", MAX_PAYLOAD));
        }

        let mut salt = [0u8; KDF_SALT_LEN];
        OsRng.fill_bytes(&mut salt);

        let argon2 = Argon2::new(
            argon2::Algorithm::Argon2id,
            argon2::Version::V0x13,
            argon2::Params::new(65536, 3, 1, Some(KEY_LEN)).map_err(|e| e.to_string())?,
        );

        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        argon2
            .hash_password_into(passphrase.as_bytes(), &salt, &mut *key)
            .map_err(|e| e.to_string())?;

        let cipher = Aes256Gcm::new((&*key).into());
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let ciphertext = cipher
            .encrypt(&nonce, Payload { msg: data, aad: AAD })
            .map_err(|e| format!("Encryption failed: {}", e))?;

        Ok(EncryptedEnvelope {
            v: 1,
            kdf: "argon2id".to_string(),
            kdf_salt: STANDARD.encode(salt),
            nonce: STANDARD.encode(nonce.as_slice()),
            ciphertext: STANDARD.encode(&ciphertext),
        })
    }

    pub fn decrypt(&self, passphrase: &str) -> Result<Vec<u8>, String> {
        if self.v != 1 {
            return Err(format!("Unsupported envelope version: {}", self.v));
        }
        if self.kdf != "argon2id" {
            return Err(format!("Unsupported KDF: {}", self.kdf));
        }

        let salt = STANDARD.decode(&self.kdf_salt).map_err(|e| e.to_string())?;
        if salt.len() != KDF_SALT_LEN {
            return Err("Invalid salt length".to_string());
        }

        let argon2 = Argon2::new(
            argon2::Algorithm::Argon2id,
            argon2::Version::V0x13,
            argon2::Params::new(65536, 3, 1, Some(KEY_LEN)).map_err(|e| e.to_string())?,
        );

        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        argon2
            .hash_password_into(passphrase.as_bytes(), &salt, &mut *key)
            .map_err(|e| e.to_string())?;

        let cipher = Aes256Gcm::new((&*key).into());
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
            .decrypt(nonce, Payload { msg: ciphertext.as_ref(), aad: AAD })
            .map_err(|e| format!("Decryption failed: {}", e))?;

        if plaintext.len() > MAX_PAYLOAD {
            return Err("Decrypted data exceeds maximum size".to_string());
        }

        Ok(plaintext)
    }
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
        let data = vec![b'x'; MAX_PAYLOAD + 1];
        let passphrase = "pass";
        let result = EncryptedEnvelope::encrypt(&data, passphrase);
        assert!(result.is_err());
    }

    #[test]
    fn test_secret_string_zeroize() {
        let mut secret = SecretString::new("sensitive".to_string());
        assert_eq!(secret.expose_secret(), "sensitive");
        secret.zeroize();
        assert_eq!(secret.expose_secret(), "");
    }

    #[test]
    fn test_two_encryptions_different_salt_nonce_ciphertext() {
        let data = b"Same data, same passphrase";
        let passphrase = "test-passphrase-123";

        let env1 = EncryptedEnvelope::encrypt(data, passphrase).unwrap();
        let env2 = EncryptedEnvelope::encrypt(data, passphrase).unwrap();

        assert_ne!(env1.kdf_salt, env2.kdf_salt, "Salt should differ");
        assert_ne!(env1.nonce, env2.nonce, "Nonce should differ");
        assert_ne!(env1.ciphertext, env2.ciphertext, "Ciphertext should differ");

        let dec1 = env1.decrypt(passphrase).unwrap();
        let dec2 = env2.decrypt(passphrase).unwrap();
        assert_eq!(dec1, data);
        assert_eq!(dec2, data);
    }

    #[test]
    fn test_corrupted_ciphertext_fails() {
        let data = b"Secret data";
        let passphrase = "test-passphrase-123";
        let mut envelope = EncryptedEnvelope::encrypt(data, passphrase).unwrap();

        let mut ct = STANDARD.decode(&envelope.ciphertext).unwrap();
        ct[0] ^= 0xFF;
        envelope.ciphertext = STANDARD.encode(&ct);

        let result = envelope.decrypt(passphrase);
        assert!(result.is_err(), "Decryption should fail with corrupted ciphertext");
    }

    #[test]
    fn test_wrong_aad_fails() {
        let data = b"Secret data";
        let passphrase = "test-passphrase-123";
        let envelope = EncryptedEnvelope::encrypt(data, passphrase).unwrap();

        let ciphertext = STANDARD.decode(&envelope.ciphertext).unwrap();
        let nonce = STANDARD.decode(&envelope.nonce).unwrap();
        let salt = STANDARD.decode(&envelope.kdf_salt).unwrap();

        let argon2 = Argon2::new(
            argon2::Algorithm::Argon2id,
            argon2::Version::V0x13,
            argon2::Params::new(65536, 3, 1, Some(KEY_LEN)).unwrap(),
        );
        let mut key = [0u8; KEY_LEN];
        argon2.hash_password_into(passphrase.as_bytes(), &salt, &mut key).unwrap();

        let cipher = Aes256Gcm::new(&key.into());
        let nonce = Nonce::from_slice(&nonce);
        let result = cipher.decrypt(nonce, Payload { msg: ciphertext.as_ref(), aad: b"wrong-aad" });
        assert!(result.is_err(), "Decryption should fail with wrong AAD");
    }

    #[test]
    fn test_wrong_version_fails() {
        let data = b"Secret data";
        let passphrase = "test-passphrase-123";
        let mut envelope = EncryptedEnvelope::encrypt(data, passphrase).unwrap();
        envelope.v = 2;

        let result = envelope.decrypt(passphrase);
        assert!(result.is_err(), "Decryption should fail with wrong version");
        assert!(result.unwrap_err().contains("Unsupported envelope version"));
    }

    #[test]
    fn test_2mb_payload_works() {
        let data = vec![b'x'; 2_000_000];
        let passphrase = "test-passphrase-123";
        let envelope = EncryptedEnvelope::encrypt(&data, passphrase).unwrap();
        let decrypted = envelope.decrypt(passphrase).unwrap();
        assert_eq!(decrypted, data);
    }
}