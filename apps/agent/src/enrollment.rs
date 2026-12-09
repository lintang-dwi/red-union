//! Outbound Agent enrollment against the Master Control Plane.

use anyhow::Context;
use ed25519_dalek::{SigningKey, VerifyingKey};
use red_union_protocol::{EnrollmentRequest, EnrollmentResponse, RUAP_PROTOCOL_VERSION};
use red_union_security::{decode_verifying_key, encode_verifying_key};
use uuid::Uuid;

/// Enrolled identity returned after consuming a single-use enrollment token.
#[derive(Debug, Clone)]
pub struct EnrolledIdentity {
    pub node_id: Uuid,
    pub master_verifying_key: VerifyingKey,
    pub heartbeat_interval_secs: u64,
}

/// Enrolls this Agent with the Control Plane over HTTPS using a single-use token.
pub async fn enroll_with_master(
    client: &reqwest::Client,
    master_url: &str,
    enrollment_token: &str,
    hostname: &str,
    os_name: &str,
    os_version: &str,
    signing_key: &SigningKey,
) -> anyhow::Result<EnrolledIdentity> {
    let req_body = EnrollmentRequest {
        protocol_version: RUAP_PROTOCOL_VERSION,
        enrollment_token: enrollment_token.to_string(),
        hostname: hostname.to_string(),
        os_name: os_name.to_string(),
        os_version: os_version.to_string(),
        agent_version: env!("CARGO_PKG_VERSION").to_string(),
        agent_public_key_b64: encode_verifying_key(&signing_key.verifying_key()),
        capabilities: vec![
            "package".into(),
            "php".into(),
            "webserver".into(),
            "database".into(),
        ],
    };

    let url = format!("{}/api/v1/agent/enroll", master_url.trim_end_matches('/'));
    let resp = client
        .post(&url)
        .json(&req_body)
        .send()
        .await
        .context("failed to reach Master enrollment endpoint")?
        .error_for_status()
        .context("Master rejected Agent enrollment")?;

    let payload: EnrollmentResponse = resp
        .json()
        .await
        .context("invalid EnrollmentResponse JSON")?;

    let master_verifying_key = decode_verifying_key(&payload.master_public_key_b64)
        .context("invalid Master Ed25519 public key")?;

    Ok(EnrolledIdentity {
        node_id: payload.node_id,
        master_verifying_key,
        heartbeat_interval_secs: payload.heartbeat_interval_secs,
    })
}
