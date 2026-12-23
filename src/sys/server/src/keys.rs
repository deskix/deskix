use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use deskix_lib::crypto::{KeyPairHex, generate_keypair, sign_hex};
use ed25519_dalek::{Signer, SigningKey};
use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub struct ServerKeys {
    pub org_signing: KeyPairHex,
    #[allow(dead_code)]
    pub cache_secret_path: PathBuf,
    pub cache_key_name: String,
    pub cache_pub: String,
    cache_signing_seed: [u8; 32],
    secrets_key: [u8; 32],
}

impl ServerKeys {
    pub fn load_or_create(data_dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(data_dir).map_err(|e| format!("create data dir: {e}"))?;
        set_mode(data_dir, 0o700);

        let org_signing = load_or_create_org_signing(data_dir)?;
        let (cache_secret_path, cache_key_name, cache_pub, cache_signing_seed) =
            load_or_create_cache_key(data_dir)?;
        let secrets_key = load_or_create_secrets_key(data_dir)?;

        Ok(Self {
            org_signing,
            cache_secret_path,
            cache_key_name,
            cache_pub,
            cache_signing_seed,
            secrets_key,
        })
    }

    pub fn sign_closure(&self, store_path: &str) -> Result<String, String> {
        let payload = format!("deskix-closure:v1:{store_path}");
        sign_hex(&self.org_signing.secret_key, payload.as_bytes()).map_err(|e| e.to_string())
    }

    pub fn sign_narinfo(
        &self,
        store_path: &str,
        nar_hash_nix32: &str,
        nar_size: u64,
        references: &[String],
    ) -> String {
        let mut sorted_refs: Vec<&str> = references.iter().map(String::as_str).collect();
        sorted_refs.sort_unstable();
        let fingerprint = format!(
            "1;{store_path};{nar_hash_nix32};{nar_size};{}",
            sorted_refs.join(",")
        );
        let signing_key = SigningKey::from_bytes(&self.cache_signing_seed);
        let sig = signing_key.sign(fingerprint.as_bytes());
        format!("{}:{}", self.cache_key_name, B64.encode(sig.to_bytes()))
    }

    pub fn encrypt_secret(&self, plaintext: &[u8]) -> Result<(String, String), String> {
        let mut nonce_bytes = [0u8; 12];
        getrandom::fill(&mut nonce_bytes).map_err(|e| format!("rng: {e}"))?;

        let unbound = UnboundKey::new(&CHACHA20_POLY1305, &self.secrets_key)
            .map_err(|_| "invalid secrets key".to_string())?;
        let key = LessSafeKey::new(unbound);
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);

        let mut in_out = plaintext.to_vec();
        key.seal_in_place_append_tag(nonce, Aad::empty(), &mut in_out)
            .map_err(|_| "secret encryption failed".to_string())?;

        Ok((hex::encode(nonce_bytes), hex::encode(in_out)))
    }

    pub fn decrypt_secret(&self, nonce_hex: &str, ciphertext_hex: &str) -> Result<Vec<u8>, String> {
        let nonce_bytes: [u8; 12] = hex::decode(nonce_hex)
            .map_err(|e| format!("bad nonce hex: {e}"))?
            .try_into()
            .map_err(|_| "bad nonce length".to_string())?;
        let mut in_out =
            hex::decode(ciphertext_hex).map_err(|e| format!("bad ciphertext hex: {e}"))?;

        let unbound = UnboundKey::new(&CHACHA20_POLY1305, &self.secrets_key)
            .map_err(|_| "invalid secrets key".to_string())?;
        let key = LessSafeKey::new(unbound);
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);

        let plain = key
            .open_in_place(nonce, Aad::empty(), &mut in_out)
            .map_err(|_| "secret decryption failed".to_string())?;
        Ok(plain.to_vec())
    }
}

fn load_or_create_org_signing(data_dir: &Path) -> Result<KeyPairHex, String> {
    let key_path = data_dir.join("signing.key");
    let pub_path = data_dir.join("signing.pub");

    if key_path.exists() {
        let raw = fs::read_to_string(&key_path).map_err(|e| format!("read signing.key: {e}"))?;
        let kp: KeyPairHex =
            serde_json::from_str(&raw).map_err(|e| format!("parse signing.key: {e}"))?;
        if !pub_path.exists() {
            let _ = fs::write(&pub_path, format!("{}\n", kp.public_key));
        }
        return Ok(kp);
    }

    let kp = generate_keypair().map_err(|e| format!("signing keygen: {e}"))?;
    let json = serde_json::to_string_pretty(&kp).map_err(|e| e.to_string())?;
    fs::write(&key_path, json).map_err(|e| format!("write signing.key: {e}"))?;
    set_mode(&key_path, 0o600);
    fs::write(&pub_path, format!("{}\n", kp.public_key))
        .map_err(|e| format!("write signing.pub: {e}"))?;
    Ok(kp)
}

fn load_or_create_cache_key(data_dir: &Path) -> Result<(PathBuf, String, String, [u8; 32]), String> {
    let key_path = data_dir.join("cache.key");
    let pub_path = data_dir.join("cache.pub");
    let default_name = std::env::var("DESKIX_CACHE_KEY_NAME").unwrap_or_else(|_| "deskix-1".into());

    if key_path.exists() {
        let raw = fs::read_to_string(&key_path).map_err(|e| format!("read cache.key: {e}"))?;
        let (key_name, b64) = raw
            .trim()
            .split_once(':')
            .ok_or_else(|| "invalid cache.key format (expected name:base64)".to_string())?;
        let keypair_bytes: [u8; 64] = B64
            .decode(b64.trim())
            .map_err(|e| format!("invalid cache.key base64: {e}"))?
            .try_into()
            .map_err(|_| "cache.key must decode to 64 bytes".to_string())?;
        let mut seed = [0u8; 32];
        seed.copy_from_slice(&keypair_bytes[..32]);
        let signing_key = SigningKey::from_bytes(&seed);
        let pub_bytes = signing_key.verifying_key().to_bytes();
        if pub_bytes != keypair_bytes[32..64] {
            return Err("cache.key public half does not match secret seed".into());
        }
        let pub_key = format!("{key_name}:{}", B64.encode(pub_bytes));
        if !pub_path.exists() {
            fs::write(&pub_path, format!("{pub_key}\n"))
                .map_err(|e| format!("write cache.pub: {e}"))?;
        }
        return Ok((key_path, key_name.to_string(), pub_key, seed));
    }

    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| format!("cache keygen: {e}"))?;
    let signing_key = SigningKey::from_bytes(&seed);
    let pub_bytes = signing_key.verifying_key().to_bytes();

    let mut keypair_bytes = [0u8; 64];
    keypair_bytes[..32].copy_from_slice(&seed);
    keypair_bytes[32..].copy_from_slice(&pub_bytes);

    let secret_str = format!("{default_name}:{}\n", B64.encode(keypair_bytes));
    let pub_key = format!("{default_name}:{}", B64.encode(pub_bytes));

    fs::write(&key_path, secret_str).map_err(|e| format!("write cache.key: {e}"))?;
    set_mode(&key_path, 0o600);
    fs::write(&pub_path, format!("{pub_key}\n")).map_err(|e| format!("write cache.pub: {e}"))?;

    Ok((key_path, default_name, pub_key, seed))
}

fn load_or_create_secrets_key(data_dir: &Path) -> Result<[u8; 32], String> {
    if let Ok(env_hex) = std::env::var("DESKIX_SECRETS_KEY") {
        let bytes: [u8; 32] = hex::decode(env_hex.trim())
            .map_err(|e| format!("invalid DESKIX_SECRETS_KEY hex: {e}"))?
            .try_into()
            .map_err(|_| "DESKIX_SECRETS_KEY must be 32 bytes (64 hex chars)".to_string())?;
        return Ok(bytes);
    }

    let key_path = data_dir.join("secrets.key");
    if key_path.exists() {
        let raw = fs::read_to_string(&key_path).map_err(|e| format!("read secrets.key: {e}"))?;
        let bytes: [u8; 32] = hex::decode(raw.trim())
            .map_err(|e| format!("invalid secrets.key hex: {e}"))?
            .try_into()
            .map_err(|_| "secrets.key must be 32 bytes".to_string())?;
        return Ok(bytes);
    }

    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("secrets keygen: {e}"))?;
    fs::write(&key_path, format!("{}\n", hex::encode(bytes)))
        .map_err(|e| format!("write secrets.key: {e}"))?;
    set_mode(&key_path, 0o600);
    Ok(bytes)
}

fn set_mode(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};

    #[test]
    fn secret_encrypt_decrypt_roundtrip() {
        let keys = ServerKeys {
            org_signing: generate_keypair().unwrap(),
            cache_secret_path: PathBuf::from("/dev/null"),
            cache_key_name: "deskix-1".into(),
            cache_pub: "deskix-1:test".into(),
            cache_signing_seed: [3u8; 32],
            secrets_key: [7u8; 32],
        };
        let (nonce, ct) = keys.encrypt_secret(b"super-secret-token").unwrap();
        let plain = keys.decrypt_secret(&nonce, &ct).unwrap();
        assert_eq!(plain, b"super-secret-token");
        assert!(keys.decrypt_secret(&nonce, "deadbeef").is_err());
    }

    #[test]
    fn cache_key_roundtrip_and_narinfo_sig() {
        let dir = std::env::temp_dir().join(format!("deskix-keys-test-{}", uuid::Uuid::new_v4()));
        let keys1 = ServerKeys::load_or_create(&dir).expect("create keys");
        let keys2 = ServerKeys::load_or_create(&dir).expect("reload keys");
        assert_eq!(keys1.cache_pub, keys2.cache_pub);
        assert_eq!(keys1.cache_key_name, keys2.cache_key_name);
        assert_eq!(keys1.cache_signing_seed, keys2.cache_signing_seed);

        let store_path = "/nix/store/00000000000000000000000000000000-test";
        let nar_hash = "sha256:0sg9f58l1jj88w6pdrfdpj5x9b1zrwszk84j81zvby36q9whhhqa";
        let nar_size = 1234;
        let refs = vec![
            "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-b".to_string(),
            "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-a".to_string(),
        ];

        let sig_entry = keys2.sign_narinfo(store_path, nar_hash, nar_size, &refs);
        let (name, sig_b64) = sig_entry.split_once(':').unwrap();
        assert_eq!(name, keys2.cache_key_name);

        let (_, pub_b64) = keys2.cache_pub.split_once(':').unwrap();
        let pub_bytes: [u8; 32] = B64.decode(pub_b64).unwrap().try_into().unwrap();
        let sig_bytes: [u8; 64] = B64.decode(sig_b64).unwrap().try_into().unwrap();
        let vk = VerifyingKey::from_bytes(&pub_bytes).unwrap();
        let sig = Signature::from_bytes(&sig_bytes);

        let expected_fp = format!(
            "1;{store_path};{nar_hash};{nar_size};{},{}",
            refs[1], refs[0]
        );
        vk.verify(expected_fp.as_bytes(), &sig)
            .expect("narinfo signature must verify against cache_pub");

        let _ = fs::remove_dir_all(&dir);
    }
}
