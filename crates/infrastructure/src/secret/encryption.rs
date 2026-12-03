use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::Argon2;
use db_pro_core::domain::error::DbError;
use rand::TryRng;

const NONCE_LEN: usize = 12;

pub fn derive_key(master_password: &str, salt: &[u8]) -> Result<[u8; 32], DbError> {
    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(master_password.as_bytes(), salt, &mut key)
        .map_err(|e| DbError::EncryptionFailed(format!("key derivation failed: {e}")))?;
    Ok(key)
}

pub fn encrypt(plaintext: &str, key: &[u8; 32]) -> Result<(Vec<u8>, [u8; NONCE_LEN]), DbError> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| DbError::EncryptionFailed(format!("invalid key: {e}")))?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rand::rngs::SysRng
        .try_fill_bytes(&mut nonce_bytes)
        .map_err(|error| DbError::EncryptionFailed(format!("nonce generation failed: {error}")))?;
    let nonce = Nonce::try_from(nonce_bytes.as_slice())
        .map_err(|e| DbError::EncryptionFailed(format!("invalid nonce: {e}")))?;
    let ciphertext = cipher
        .encrypt(&nonce, plaintext.as_bytes())
        .map_err(|e| DbError::EncryptionFailed(format!("encryption failed: {e}")))?;
    Ok((ciphertext, nonce_bytes))
}

pub fn decrypt(ciphertext: &[u8], nonce: &[u8; NONCE_LEN], key: &[u8; 32]) -> Result<String, DbError> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| DbError::EncryptionFailed(format!("invalid key: {e}")))?;
    let nonce =
        Nonce::try_from(nonce.as_slice()).map_err(|e| DbError::EncryptionFailed(format!("invalid nonce: {e}")))?;
    let plaintext = cipher
        .decrypt(&nonce, ciphertext)
        .map_err(|e| DbError::EncryptionFailed(format!("decryption failed: {e}")))?;
    String::from_utf8(plaintext).map_err(|e| DbError::EncryptionFailed(format!("invalid utf8: {e}")))
}

#[cfg(test)]
#[path = "tests/encryption_tests.rs"]
mod tests;
