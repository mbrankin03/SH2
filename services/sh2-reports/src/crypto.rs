//! Cryptographic primitives for `sh2-reports` (`SH2-313`):
//! - `age` (`X25519` + `HKDF-SHA256` + `ChaCha20-Poly1305`) E2E sealed-box encryption/decryption.
//! - `HMAC-SHA-256(pepper, token)` revocable ingest token hashing with constant-time verification.

use std::io::{Read, Write};
use std::path::Path;

use age::secrecy::ExposeSecret;
// Keep existing `age1...` X25519 key compatibility for deployed `sh2-reports` instances.
#[allow(deprecated)]
use age::x25519::{Identity, Recipient};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use rand::rngs::OsRng;
use rand::RngCore;
use sha2::Sha256;
use subtle::ConstantTimeEq;
use thiserror::Error;
use zeroize::Zeroizing;

type HmacSha256 = Hmac<Sha256>;

/// Prefix used by all revocable playtest ingest tokens.
pub const INGEST_TOKEN_PREFIX: &str = "sh2_ingest_";

/// Cryptographic errors returned by key loading, encryption, or decryption.
#[derive(Debug, Error)]
pub enum CryptoError {
    /// Failed to read or parse an `age` X25519 identity.
    #[error("invalid age private key: {0}")]
    InvalidPrivateKey(String),
    /// Failed to parse an `age` X25519 recipient public key.
    #[error("invalid age public key: {0}")]
    InvalidPublicKey(String),
    /// Encryption failed.
    #[error("encryption error: {0}")]
    Encrypt(String),
    /// Decryption or AEAD authentication failed (tampered or wrong key).
    #[error("decryption/authentication error: {0}")]
    Decrypt(String),
}

/// Generated X25519 keypair for `age` sealed-box encryption.
pub struct GeneratedKeypair {
    /// Public recipient string (`age1...`) safe to embed in client builds.
    pub public_key: String,
    /// Private identity string (`AGE-SECRET-KEY-1...`), wiped on drop.
    pub private_key: Zeroizing<String>,
}

/// Generates a fresh `age` X25519 keypair from `OsRng`.
pub fn generate_keypair() -> GeneratedKeypair {
    #[allow(deprecated)]
    let identity = Identity::generate();
    let public_key = identity.to_public().to_string();
    let private_key = Zeroizing::new(identity.to_string().expose_secret().to_string());
    GeneratedKeypair {
        public_key,
        private_key,
    }
}

/// Loads an `age` X25519 private key from either an inline string or a key file.
pub fn load_identity(
    inline: Option<&Zeroizing<String>>,
    file_path: Option<&Path>,
) -> Result<Option<Identity>, CryptoError> {
    let raw = if let Some(s) = inline {
        s.clone()
    } else if let Some(path) = file_path {
        let contents = std::fs::read_to_string(path)
            .map_err(|e| CryptoError::InvalidPrivateKey(format!("{}: {e}", path.display())))?;
        Zeroizing::new(contents)
    } else {
        return Ok(None);
    };

    let key_line = raw
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .ok_or_else(|| CryptoError::InvalidPrivateKey("empty key file".to_string()))?;

    let identity: Identity = key_line
        .parse()
        .map_err(|e: &str| CryptoError::InvalidPrivateKey(e.to_string()))?;
    Ok(Some(identity))
}

/// Encrypts `plaintext` to an `age` X25519 `public_key` (`age1...`) using a fresh ephemeral key.
pub fn encrypt_age(public_key: &str, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
    #[allow(deprecated)]
    let recipient: Recipient = public_key
        .trim()
        .parse()
        .map_err(|e: &str| CryptoError::InvalidPublicKey(e.to_string()))?;
    let encryptor =
        age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))
            .map_err(|e| CryptoError::Encrypt(e.to_string()))?;

    let mut encrypted = Vec::with_capacity(plaintext.len() + 256);
    let mut writer = encryptor
        .wrap_output(&mut encrypted)
        .map_err(|e| CryptoError::Encrypt(e.to_string()))?;
    writer
        .write_all(plaintext)
        .map_err(|e| CryptoError::Encrypt(e.to_string()))?;
    writer
        .finish()
        .map_err(|e| CryptoError::Encrypt(e.to_string()))?;
    Ok(encrypted)
}

/// Decrypts an `age`-encrypted sealed-box blob with `identity`, verifying AEAD integrity.
pub fn decrypt_age(identity: &Identity, ciphertext: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let decryptor =
        age::Decryptor::new(ciphertext).map_err(|e| CryptoError::Decrypt(e.to_string()))?;
    let mut reader = decryptor
        .decrypt(std::iter::once(identity as &dyn age::Identity))
        .map_err(|e| CryptoError::Decrypt(e.to_string()))?;
    let mut plaintext = Vec::new();
    reader
        .read_to_end(&mut plaintext)
        .map_err(|e| CryptoError::Decrypt(e.to_string()))?;
    Ok(plaintext)
}

/// Generates a 256-bit cryptographically random revocable ingest token and its 8-char prefix.
pub fn generate_ingest_token() -> (String, String) {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let encoded = URL_SAFE_NO_PAD.encode(bytes);
    let prefix = encoded[..8].to_string();
    let full = format!("{INGEST_TOKEN_PREFIX}{encoded}");
    (full, prefix)
}

/// Computes `HMAC-SHA-256(pepper, token)` encoded as lowercase hex.
pub fn hash_token_hmac(pepper: &str, token: &str) -> String {
    let mut mac = HmacSha256::new_from_slice(pepper.as_bytes())
        .expect("HMAC-SHA256 accepts keys of any length");
    mac.update(token.as_bytes());
    let digest = mac.finalize().into_bytes();
    hex_encode(&digest)
}

/// Constant-time verification of a candidate token against a stored hex HMAC digest.
pub fn verify_token_hmac(pepper: &str, candidate_token: &str, stored_hex: &str) -> bool {
    let computed = hash_token_hmac(pepper, candidate_token);
    if computed.len() != stored_hex.len() {
        return false;
    }
    bool::from(computed.as_bytes().ct_eq(stored_hex.as_bytes()))
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}
