//! RUAP v1 protocol, signature, replay, and Agent credential tests.

use chrono::{Duration, Utc};
use red_union_protocol::{DispatchedJob, ProtocolError, SignedRuapMessage, RUAP_PROTOCOL_VERSION};
use red_union_security::{
    generate_enrollment_token, generate_keypair, hash_token, ReplayGuard, SecurityError,
};
use uuid::Uuid;

#[test]
fn ruap_rejects_tampered_expired_replayed_and_wrong_version_messages() {
    let (sk, vk) = generate_keypair();
    let guard = ReplayGuard::new(60);
    let now = Utc::now();

    let payload = DispatchedJob {
        job_id: Uuid::new_v4(),
        idempotency_key: "test-idem-1".into(),
        target_node_id: Uuid::new_v4(),
        operation: "webserver.test_config".into(),
        parameters: serde_json::json!({ "engine": "nginx" }),
        actor: "admin".into(),
        timeout_secs: 30,
        expires_at: now + Duration::minutes(5),
    };

    let signed = SignedRuapMessage::seal("control-plane", &sk, payload).expect("seal");
    signed
        .verify(&vk, &guard, now)
        .expect("valid first delivery");

    // Replay with same nonce must fail.
    assert!(matches!(
        signed.verify(&vk, &guard, now),
        Err(ProtocolError::Security(SecurityError::ReplayDetected))
    ));

    // Tampered payload must fail signature check.
    let mut tampered = signed.clone();
    tampered.envelope.nonce = Uuid::new_v4().to_string();
    assert!(matches!(
        tampered.verify(&vk, &guard, now),
        Err(ProtocolError::Security(SecurityError::SignatureMismatch))
    ));

    // Expired timestamp must fail.
    let mut expired = signed.clone();
    expired.envelope.nonce = Uuid::new_v4().to_string();
    expired.envelope.timestamp = now - Duration::seconds(300);
    assert!(matches!(
        expired.verify(&vk, &guard, now),
        Err(ProtocolError::Security(SecurityError::ExpiredTimestamp))
    ));

    // Unsupported protocol version must fail.
    let mut bad_ver = signed;
    bad_ver.envelope.protocol_version = RUAP_PROTOCOL_VERSION + 99;
    assert!(matches!(
        bad_ver.verify(&vk, &guard, now),
        Err(ProtocolError::UnsupportedVersion(_))
    ));
}

#[test]
fn enrollment_tokens_are_unique_and_hashed() {
    let (t1, d1) = generate_enrollment_token();
    let (t2, d2) = generate_enrollment_token();
    assert_ne!(t1, t2);
    assert_ne!(d1, d2);
    assert_eq!(hash_token(&t1), d1);
}
