//! Cryptographic identity, Ed25519 message signing, replay protection,
//! single-use enrollment tokens, and filesystem containment for Red Union.

use std::collections::{HashMap, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use chrono::{DateTime, Duration, Utc};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::Serialize;
use sha2::{Digest, Sha256};
use thiserror::Error;

/// Errors raised by security, signing, or path validation primitives.
#[derive(Debug, Error)]
pub enum SecurityError {
    #[error("canonical serialization failed: {0}")]
    Serialization(String),

    #[error("invalid key material: {0}")]
    InvalidKey(String),

    #[error("invalid signature encoding: {0}")]
    InvalidSignature(String),

    #[error("signature verification failed")]
    SignatureMismatch,

    #[error("message timestamp is expired or too far in the future")]
    ExpiredTimestamp,

    #[error("replayed message nonce detected")]
    ReplayDetected,

    #[error("path traversal or disallowed path: {0}")]
    DisallowedPath(String),
}

/// Generates a fresh Ed25519 signing keypair.
#[must_use]
pub fn generate_keypair() -> (SigningKey, VerifyingKey) {
    let signing = SigningKey::generate(&mut OsRng);
    let verifying = signing.verifying_key();
    (signing, verifying)
}

/// Encodes an Ed25519 verifying key as base64.
#[must_use]
pub fn encode_verifying_key(key: &VerifyingKey) -> String {
    BASE64.encode(key.as_bytes())
}

/// Decodes a base64-encoded Ed25519 verifying key.
pub fn decode_verifying_key(encoded: &str) -> Result<VerifyingKey, SecurityError> {
    let raw = BASE64
        .decode(encoded)
        .map_err(|e| SecurityError::InvalidKey(e.to_string()))?;
    let bytes: [u8; 32] = raw
        .try_into()
        .map_err(|_| SecurityError::InvalidKey("expected 32-byte Ed25519 public key".into()))?;
    VerifyingKey::from_bytes(&bytes).map_err(|e| SecurityError::InvalidKey(e.to_string()))
}

/// Produces deterministic canonical JSON bytes for signing.
/// Serde struct fields are serialized in declaration order; callers must avoid
/// non-deterministic map types inside signed payloads.
pub fn canonical_bytes<T: Serialize>(value: &T) -> Result<Vec<u8>, SecurityError> {
    serde_json::to_vec(value).map_err(|e| SecurityError::Serialization(e.to_string()))
}

/// Signs canonical bytes with Ed25519 and returns a base64 signature.
pub fn sign_payload<T: Serialize>(
    signing_key: &SigningKey,
    payload: &T,
) -> Result<String, SecurityError> {
    let bytes = canonical_bytes(payload)?;
    let sig = signing_key.sign(&bytes);
    Ok(BASE64.encode(sig.to_bytes()))
}

/// Verifies a base64-encoded Ed25519 signature over canonical payload bytes.
pub fn verify_payload<T: Serialize>(
    verifying_key: &VerifyingKey,
    payload: &T,
    signature_b64: &str,
) -> Result<(), SecurityError> {
    let raw = BASE64
        .decode(signature_b64)
        .map_err(|e| SecurityError::InvalidSignature(e.to_string()))?;
    let bytes: [u8; 64] = raw
        .try_into()
        .map_err(|_| SecurityError::InvalidSignature("expected 64-byte signature".into()))?;
    let sig = Signature::from_bytes(&bytes);
    let msg = canonical_bytes(payload)?;
    verifying_key
        .verify(&msg, &sig)
        .map_err(|_| SecurityError::SignatureMismatch)
}

/// Bounded in-memory anti-replay cache enforcing timestamp skew and nonce uniqueness.
#[derive(Debug)]
pub struct ReplayGuard {
    max_skew: Duration,
    seen: Mutex<ReplayState>,
}

#[derive(Debug, Default)]
struct ReplayState {
    nonces: HashMap<String, DateTime<Utc>>,
    order: VecDeque<(String, DateTime<Utc>)>,
}

impl ReplayGuard {
    /// Creates a new guard allowing `max_skew_secs` clock skew / message lifetime.
    #[must_use]
    pub fn new(max_skew_secs: i64) -> Self {
        Self {
            max_skew: Duration::seconds(max_skew_secs.max(1)),
            seen: Mutex::new(ReplayState::default()),
        }
    }

    /// Validates timestamp freshness and records the nonce; rejects duplicates.
    pub fn check_and_record(
        &self,
        nonce: &str,
        timestamp: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<(), SecurityError> {
        let delta = (now - timestamp).num_seconds().abs();
        if delta > self.max_skew.num_seconds() {
            return Err(SecurityError::ExpiredTimestamp);
        }

        let mut guard = self
            .seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let cutoff = now - self.max_skew;
        while let Some((old_nonce, ts)) = guard.order.front() {
            if *ts < cutoff {
                let key = old_nonce.clone();
                guard.order.pop_front();
                guard.nonces.remove(&key);
            } else {
                break;
            }
        }

        if guard.nonces.contains_key(nonce) {
            return Err(SecurityError::ReplayDetected);
        }

        guard.nonces.insert(nonce.to_string(), timestamp);
        guard.order.push_back((nonce.to_string(), timestamp));
        Ok(())
    }
}

/// Generates a high-entropy token with `prefix` and its SHA-256 hex digest.
/// Only the digest should be stored in SQLite; the raw token is shown once.
fn generate_prefixed_token(prefix: &str) -> (String, String) {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let token = format!("{prefix}{}", hex::encode(bytes));
    let digest = hash_token(&token);
    (token, digest)
}

/// Generates a high-entropy single-use enrollment token and its SHA-256 hex digest.
/// Only the digest should be stored in SQLite; the raw token is shown once.
#[must_use]
pub fn generate_enrollment_token() -> (String, String) {
    generate_prefixed_token("ru_enr_")
}

/// Generates a high-entropy bearer session token and its SHA-256 hex digest.
/// Only the digest should be stored in SQLite; the raw token is shown once.
#[must_use]
pub fn generate_session_token() -> (String, String) {
    generate_prefixed_token("ru_ses_")
}

/// Computes SHA-256 hex digest of an enrollment or session token.
#[must_use]
pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

/// Validates that `candidate` is an absolute path under one of `allowed_roots`
/// without `..` traversal components.
pub fn validate_contained_path(
    candidate: &Path,
    allowed_roots: &[&Path],
) -> Result<PathBuf, SecurityError> {
    if !candidate.is_absolute() {
        return Err(SecurityError::DisallowedPath(
            "path must be absolute".to_string(),
        ));
    }

    for comp in candidate.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(SecurityError::DisallowedPath(
                "parent directory traversal ('..') is forbidden".to_string(),
            ));
        }
    }

    // Canonicalize existing path or nearest existing parent to defeat symlink escapes
    // and ensure consistent path prefixes across platforms.
    let normalized = if candidate.exists() {
        candidate
            .canonicalize()
            .map_err(|e| SecurityError::DisallowedPath(e.to_string()))?
    } else if let (Some(parent), Some(name)) = (candidate.parent(), candidate.file_name()) {
        if parent.exists() {
            parent
                .canonicalize()
                .map_err(|e| SecurityError::DisallowedPath(e.to_string()))?
                .join(name)
        } else {
            candidate.to_path_buf()
        }
    } else {
        candidate.to_path_buf()
    };

    let allowed = allowed_roots.iter().any(|root| {
        let root_norm = if root.exists() {
            root.canonicalize()
                .unwrap_or_else(|_| (*root).to_path_buf())
        } else {
            (*root).to_path_buf()
        };
        normalized.starts_with(&root_norm)
    });

    if !allowed {
        return Err(SecurityError::DisallowedPath(format!(
            "path {} is outside allowlisted roots",
            candidate.display()
        )));
    }

    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::{
        decode_verifying_key, encode_verifying_key, generate_enrollment_token, generate_keypair,
        hash_token, sign_payload, validate_contained_path, verify_payload, ReplayGuard,
        SecurityError,
    };
    use chrono::{Duration, Utc};
    use serde::Serialize;
    use std::path::Path;

    #[derive(Serialize)]
    struct SampleMsg {
        id: u64,
        action: &'static str,
    }

    #[test]
    fn ed25519_sign_and_verify_roundtrip() {
        let (sk, vk) = generate_keypair();
        let encoded = encode_verifying_key(&vk);
        let decoded = decode_verifying_key(&encoded).expect("decode key");

        let msg = SampleMsg {
            id: 42,
            action: "nginx.reload",
        };
        let sig = sign_payload(&sk, &msg).expect("sign");
        verify_payload(&decoded, &msg, &sig).expect("verify");

        let tampered = SampleMsg {
            id: 43,
            action: "nginx.reload",
        };
        assert!(matches!(
            verify_payload(&decoded, &tampered, &sig),
            Err(SecurityError::SignatureMismatch)
        ));
    }

    #[test]
    fn replay_guard_rejects_duplicates_and_expired_timestamps() {
        let guard = ReplayGuard::new(60);
        let now = Utc::now();

        guard
            .check_and_record("nonce-1", now, now)
            .expect("first ok");
        assert!(matches!(
            guard.check_and_record("nonce-1", now, now),
            Err(SecurityError::ReplayDetected)
        ));
        assert!(matches!(
            guard.check_and_record("nonce-2", now - Duration::seconds(120), now),
            Err(SecurityError::ExpiredTimestamp)
        ));
    }

    #[test]
    fn enrollment_token_hashes_deterministically() {
        let (token, digest) = generate_enrollment_token();
        assert!(token.starts_with("ru_enr_"));
        assert_eq!(hash_token(&token), digest);
    }

    #[test]
    fn path_containment_rejects_traversal_and_outside_roots() {
        let root = std::env::temp_dir();
        let bad_rel = Path::new("etc/nginx");
        assert!(validate_contained_path(bad_rel, &[root.as_path()]).is_err());

        let bad_trav = root.join("..").join("etc");
        assert!(validate_contained_path(&bad_trav, &[root.as_path()]).is_err());

        let good = root.join("red-union-valid-path");
        assert!(validate_contained_path(&good, &[root.as_path()]).is_ok());
    }
}
