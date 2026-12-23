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

        let deploy = ServerMessage::DeployCommand {
            generation_id: "gen-1".into(),
            store_path: "/nix/store/abc-nixos".into(),
            signature: "deadbeef".into(),
            reboot_required: false,
            cache_url: "http://10.0.2.2:8080/cache".into(),
        };
        let djson = serde_json::to_string(&deploy).unwrap();
        assert!(djson.contains(r#""type":"deploy_command""#));

        let ack: NodeMessage = serde_json::from_str(
            r#"{"type":"health_ack","generation_id":"gen-1","store_path":"/nix/store/abc"}"#,
        )
        .unwrap();
        assert!(matches!(ack, NodeMessage::HealthAck { .. }));
    }

    #[test]
    fn policy_matches_module_json_shape() {
        let policy = Policy {
            hostname: Some("nixvm".into()),
            apps: vec!["jq".into()],
            network: Some(NetworkPolicy {
                firewall: Some(FirewallPolicy {
                    enable: Some(true),
                    allowed_tcp_ports: vec![8080],
                    allowed_udp_ports: vec![],
                }),
            }),
            ssh: Some(SshPolicy {
                enable: Some(false),
                password_authentication: Some(false),
            }),
            stability: Some(StabilityPolicy {
                gc_older_than: Some("7d".into()),
                configuration_limit: Some(10),
            }),
            ..Default::default()
        };
        let json = serde_json::to_string(&policy).unwrap();
        assert!(json.contains(r#""allowedTCPPorts":[8080]"#));
        assert!(json.contains(r#""passwordAuthentication":false"#));
        assert!(json.contains(r#""gcOlderThan":"7d""#));
        assert!(json.contains(r#""configurationLimit":10"#));
    }

    #[test]
    fn secret_item_debug_redacts_value() {
        let item = SecretItem {
            name: "api_key".into(),
            value: "top-secret".into(),
        };
        let dbg = format!("{item:?}");
        assert!(dbg.contains("api_key"));
        assert!(dbg.contains("[REDACTED]"));
        assert!(!dbg.contains("top-secret"));
    }
}
