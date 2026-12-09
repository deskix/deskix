use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("failed to read OS randomness: {0}")]
    Random(String),
    #[error("invalid hex encoding: {0}")]
    Hex(#[from] hex::FromHexError),
    #[error("invalid key length or curve point")]
    InvalidKey,
    #[error("signature verification failed")]
    InvalidSignature,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyPairHex {
    pub public_key: String,
    pub secret_key: String,
}

/// Generate a fresh Ed25519 keypair encoded as hex strings
pub fn generate_keypair() -> Result<KeyPairHex, CryptoError> {
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| CryptoError::Random(e.to_string()))?;

    let signing_key = SigningKey::from_bytes(&seed);
    let verifying_key = signing_key.verifying_key();

    Ok(KeyPairHex {
        public_key: hex::encode(verifying_key.to_bytes()),
        secret_key: hex::encode(signing_key.to_bytes()),
    })
}

/// Generate a cryptographically random 6-digit bind code (e.g. "482910")
pub fn generate_bind_code() -> Result<String, CryptoError> {
    let mut bytes = [0u8; 4];
    getrandom::fill(&mut bytes).map_err(|e| CryptoError::Random(e.to_string()))?;
    let val = u32::from_le_bytes(bytes) % 1_000_000;
    Ok(format!("{val:06}"))
}

/// Generate a random 32-byte hex nonce for WebSocket challenge-response auth
pub fn generate_nonce_hex() -> Result<String, CryptoError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| CryptoError::Random(e.to_string()))?;
    Ok(hex::encode(bytes))
}

pub fn sign_hex(secret_key_hex: &str, message: &[u8]) -> Result<String, CryptoError> {
    let bytes: [u8; 32] = hex::decode(secret_key_hex)?
        .try_into()
        .map_err(|_| CryptoError::InvalidKey)?;
    let signing_key = SigningKey::from_bytes(&bytes);
    let sig: Signature = signing_key.sign(message);
    Ok(hex::encode(sig.to_bytes()))
}

pub fn verify_hex(
    public_key_hex: &str,
    message: &[u8],
    signature_hex: &str,
) -> Result<(), CryptoError> {
    let pk_bytes: [u8; 32] = hex::decode(public_key_hex)?
        .try_into()
        .map_err(|_| CryptoError::InvalidKey)?;
    let verifying_key =
        VerifyingKey::from_bytes(&pk_bytes).map_err(|_| CryptoError::InvalidKey)?;

    let sig_bytes: [u8; 64] = hex::decode(signature_hex)?
        .try_into()
        .map_err(|_| CryptoError::InvalidSignature)?;
    let signature = Signature::from_bytes(&sig_bytes);

    verifying_key
        .verify(message, &signature)
        .map_err(|_| CryptoError::InvalidSignature)
}
