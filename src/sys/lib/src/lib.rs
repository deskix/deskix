pub mod crypto;
pub mod protocol;

pub use protocol::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::{
        generate_bind_code, generate_keypair, generate_nonce_hex, sign_hex, verify_hex,
    };

    #[test]
    fn keypair_sign_and_verify_roundtrip() {
        let kp = generate_keypair().expect("keygen should succeed");
        let nonce = generate_nonce_hex().expect("nonce should succeed");

        let sig = sign_hex(&kp.secret_key, nonce.as_bytes()).expect("signing should succeed");
        verify_hex(&kp.public_key, nonce.as_bytes(), &sig).expect("valid signature should pass");

        // Tampering with the message must fail
        assert!(verify_hex(&kp.public_key, b"wrong-nonce", &sig).is_err());
    }

    #[test]
    fn bind_code_is_six_digits() {
        let code = generate_bind_code().expect("bind code should succeed");
        assert_eq!(code.len(), 6);
        assert!(code.chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn protocol_message_roundtrip() {
        let msg = ServerMessage::AuthChallenge {
            nonce: "abc123".to_string(),
        };
        let json = serde_json::to_string(&msg).unwrap();
        assert!(json.contains(r#""type":"auth_challenge""#));
    }
}
