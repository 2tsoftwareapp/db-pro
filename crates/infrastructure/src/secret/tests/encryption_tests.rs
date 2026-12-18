//! Tests for `../encryption.rs` (moved out of the source file).
use super::*;

const TEST_SALT: &[u8] = b"deterministic-salt";

#[test]
fn derive_key_is_deterministic_for_same_password_and_salt() {
    let first = derive_key("test-password", TEST_SALT).expect("key derivation");
    let second = derive_key("test-password", TEST_SALT).expect("key derivation");

    assert_eq!(first, second);
}

#[test]
fn encrypt_and_decrypt_round_trip() {
    let key = derive_key("test-password", TEST_SALT).expect("key derivation");
    let (ciphertext, nonce) = encrypt("secret value", &key).expect("encryption");

    assert_eq!(decrypt(&ciphertext, &nonce, &key).expect("decryption"), "secret value");
}

#[test]
fn wrong_key_cannot_decrypt_ciphertext() {
    let key = derive_key("test-password", TEST_SALT).expect("key derivation");
    let wrong_key = derive_key("different-password", TEST_SALT).expect("key derivation");
    let (ciphertext, nonce) = encrypt("secret value", &key).expect("encryption");

    assert!(decrypt(&ciphertext, &nonce, &wrong_key).is_err());
}

#[test]
fn corrupt_ciphertext_is_rejected() {
    let key = derive_key("test-password", TEST_SALT).expect("key derivation");
    let (mut ciphertext, nonce) = encrypt("secret value", &key).expect("encryption");
    ciphertext[0] ^= 0xff;

    assert!(decrypt(&ciphertext, &nonce, &key).is_err());
}

#[test]
fn random_master_keys_and_salts_isolate_encrypted_records() {
    let password = super::super::fallback::hex_encode(&random_bytes::<32>().unwrap());
    let other = super::super::fallback::hex_encode(&random_bytes::<32>().unwrap());
    let salt = random_bytes::<16>().unwrap();
    let next_salt = random_bytes::<16>().unwrap();
    assert_ne!(salt, next_salt);
    let key = derive_key(&password, &salt).unwrap();
    let next_key = derive_key(&password, &next_salt).unwrap();
    let wrong_key = derive_key(&other, &salt).unwrap();
    assert!(key != next_key && key != wrong_key);
    let (first, nonce) = encrypt("fixture", &key).unwrap();
    let (second, _) = encrypt("fixture", &next_key).unwrap();
    assert_ne!(first, second);
    assert!(decrypt(&first, &nonce, &wrong_key).is_err());
    assert!(decrypt(&first, &nonce, &next_key).is_err());
    assert_eq!(decrypt(&first, &nonce, &key).unwrap(), "fixture");
}
