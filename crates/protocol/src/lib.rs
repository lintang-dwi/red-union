//! RUAP (Red Union Agent Protocol) v1 definitions and signed envelopes.
//!
//! Every control message carries an explicit protocol version, timestamp,
//! unique nonce, and Ed25519 signature over canonical JSON bytes.

use chrono::{DateTime, Utc};
use ed25519_dalek::{SigningKey, VerifyingKey};
use red_union_core::JobState;
use red_union_security::{sign_payload, verify_payload, ReplayGuard, SecurityError};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

/// Current stable RUAP wire protocol version.
pub const RUAP_PROTOCOL_VERSION: u16 = 1;

/// Errors encountered when validating or unwrapping RUAP messages.
#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("unsupported protocol version {0} (expected {RUAP_PROTOCOL_VERSION})")]
    UnsupportedVersion(u16),

    #[error("security validation failed: {0}")]
    Security(#[from] SecurityError),
}

/// Canonical unsigned inner envelope signed by sender's Ed25519 key.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuapEnvelope<T> {
    pub protocol_version: u16,
    pub sender_id: String,
    pub timestamp: DateTime<Utc>,
    pub nonce: String,
    pub payload: T,
}

/// Signed RUAP wire message transmitted between Control Plane and Agent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedRuapMessage<T> {
    pub envelope: RuapEnvelope<T>,
    pub signature: String,
}

impl<T: Serialize> SignedRuapMessage<T> {
    /// Wraps and signs a payload with RUAP v1 metadata and a fresh UUID nonce.
    pub fn seal(
        sender_id: impl Into<String>,
        signing_key: &SigningKey,
        payload: T,
    ) -> Result<Self, ProtocolError> {
        let envelope = RuapEnvelope {
            protocol_version: RUAP_PROTOCOL_VERSION,
            sender_id: sender_id.into(),
            timestamp: Utc::now(),
            nonce: Uuid::new_v4().to_string(),
            payload,
        };
        let signature = sign_payload(signing_key, &envelope)?;
        Ok(Self {
            envelope,
            signature,
        })
    }

    /// Verifies protocol version, timestamp freshness, nonce uniqueness, and Ed25519 signature.
    pub fn verify(
        &self,
        verifying_key: &VerifyingKey,
        replay_guard: &ReplayGuard,
        now: DateTime<Utc>,
    ) -> Result<(), ProtocolError> {
        if self.envelope.protocol_version != RUAP_PROTOCOL_VERSION {
            return Err(ProtocolError::UnsupportedVersion(
                self.envelope.protocol_version,
            ));
        }
        replay_guard.check_and_record(&self.envelope.nonce, self.envelope.timestamp, now)?;
        verify_payload(verifying_key, &self.envelope, &self.signature)?;
        Ok(())
    }
}

/// Agent enrollment request using a single-use Master enrollment token.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrollmentRequest {
    pub protocol_version: u16,
    pub enrollment_token: String,
    pub hostname: String,
    pub os_name: String,
    pub os_version: String,
    pub agent_version: String,
    pub agent_public_key_b64: String,
    pub capabilities: Vec<String>,
}

/// Control Plane response issuing a distinct Agent node identity and Master public key.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrollmentResponse {
    pub protocol_version: u16,
    pub node_id: Uuid,
    pub master_public_key_b64: String,
    pub heartbeat_interval_secs: u64,
}

/// Periodic Agent heartbeat reporting resource snapshot and service statuses.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeartbeatPayload {
    pub node_id: Uuid,
    pub agent_version: String,
    pub cpu_usage_pct: f32,
    pub memory_used_mb: u64,
    pub memory_total_mb: u64,
    pub disk_used_gb: u64,
    pub disk_total_gb: u64,
    pub active_services: Vec<String>,
}

/// Signed job dispatched from Control Plane to an Agent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DispatchedJob {
    pub job_id: Uuid,
    pub idempotency_key: String,
    pub target_node_id: Uuid,
    pub operation: String,
    pub parameters: serde_json::Value,
    pub actor: String,
    pub timeout_secs: u64,
    pub expires_at: DateTime<Utc>,
}

/// Job execution outcome reported back to the Control Plane.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobReport {
    pub job_id: Uuid,
    pub idempotency_key: String,
    pub state: JobState,
    pub output_summary: Option<String>,
    pub result_data: Option<serde_json::Value>,
    pub error_summary: Option<String>,
    pub reported_at: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::{DispatchedJob, ProtocolError, SignedRuapMessage, RUAP_PROTOCOL_VERSION};
    use chrono::{Duration, Utc};
    use red_union_security::{generate_keypair, ReplayGuard, SecurityError};
    use uuid::Uuid;

    #[test]
    fn signed_ruap_message_verifies_and_rejects_replay_and_wrong_version() {
        let (sk, vk) = generate_keypair();
        let guard = ReplayGuard::new(60);
        let now = Utc::now();

        let job = DispatchedJob {
            job_id: Uuid::new_v4(),
            idempotency_key: "idem-1".to_string(),
            target_node_id: Uuid::new_v4(),
            operation: "webserver.test_config".to_string(),
            parameters: serde_json::json!({ "engine": "nginx" }),
            actor: "admin".to_string(),
            timeout_secs: 30,
            expires_at: now + Duration::minutes(5),
        };

        let msg = SignedRuapMessage::seal("control-plane", &sk, job).expect("seal");
        msg.verify(&vk, &guard, now).expect("valid message");

        // Replay must fail.
        assert!(matches!(
            msg.verify(&vk, &guard, now),
            Err(ProtocolError::Security(SecurityError::ReplayDetected))
        ));

        // Version mismatch must fail before replay/sig checks.
        let mut bad_ver = msg;
        bad_ver.envelope.protocol_version = RUAP_PROTOCOL_VERSION + 1;
        assert!(matches!(
            bad_ver.verify(&vk, &guard, now),
            Err(ProtocolError::UnsupportedVersion(_))
        ));
    }
}
