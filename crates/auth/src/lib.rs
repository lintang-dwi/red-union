//! Authentication, Argon2 password hashing, RBAC, and rate limiting for Red Union.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use chrono::{DateTime, Duration, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// RBAC role assigned to a Control Plane user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Full administrative control including user/RBAC management and Agent revocation.
    Admin,
    /// Can run hosting operations (packages, PHP, web servers, databases) and inspect logs.
    Operator,
    /// Read-only access to fleet inventory, job history, and diagnostics.
    Viewer,
}

impl Role {
    /// Parses a role from its SQLite string representation.
    pub fn parse(value: &str) -> Result<Self, AuthError> {
        match value {
            "admin" => Ok(Self::Admin),
            "operator" => Ok(Self::Operator),
            "viewer" => Ok(Self::Viewer),
            other => Err(AuthError::InvalidRole(other.to_string())),
        }
    }

    /// Returns the stable SQLite string representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Operator => "operator",
            Self::Viewer => "viewer",
        }
    }
}

/// Fine-grained authorization permissions enforced on Control Plane endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    ReadFleet,
    ReadApplications,
    ManageApplicationConfig,
    DispatchHostingJob,
    ManageEnrollment,
    ManageUsersAndSecurity,
    ReadAuditLog,
}

impl Role {
    /// Checks whether this role grants `permission`.
    #[must_use]
    pub const fn allows(self, permission: Permission) -> bool {
        match (self, permission) {
            (Self::Admin, _) => true,
            (
                Self::Operator,
                Permission::ReadFleet
                | Permission::ReadApplications
                | Permission::ManageApplicationConfig
                | Permission::DispatchHostingJob
                | Permission::ReadAuditLog,
            ) => true,
            (Self::Operator, Permission::ManageEnrollment | Permission::ManageUsersAndSecurity) => {
                false
            }
            (Self::Viewer, Permission::ReadFleet | Permission::ReadApplications) => true,
            (Self::Viewer, _) => false,
        }
    }
}

/// Authenticated principal extracted from a validated session token.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Principal {
    pub user_id: String,
    pub username: String,
    pub role: Role,
}

impl Principal {
    /// Enforces a required permission, returning `AuthError::Forbidden` if denied.
    pub fn require(&self, permission: Permission) -> Result<(), AuthError> {
        if self.role.allows(permission) {
            Ok(())
        } else {
            Err(AuthError::Forbidden)
        }
    }
}

/// Errors returned by authentication, RBAC, or rate limiting.
#[derive(Debug, Error)]
pub enum AuthError {
    #[error("invalid credentials")]
    InvalidCredentials,

    #[error("authentication required")]
    Unauthorized,

    #[error("insufficient permissions")]
    Forbidden,

    #[error("too many requests; try again later")]
    RateLimited,

    #[error("invalid role: {0}")]
    InvalidRole(String),

    #[error("password hashing error: {0}")]
    Hashing(String),
}

/// Hashes a plaintext password using Argon2id with a fresh random salt.
pub fn hash_password(password: &str) -> Result<String, AuthError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AuthError::Hashing(e.to_string()))
}

/// Verifies a plaintext password against a stored Argon2 PHC hash.
pub fn verify_password(password: &str, phc_hash: &str) -> Result<(), AuthError> {
    let parsed = PasswordHash::new(phc_hash).map_err(|e| AuthError::Hashing(e.to_string()))?;
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .map_err(|_| AuthError::InvalidCredentials)
}

/// Issues a new bearer session token and its SHA-256 digest for SQLite storage.
#[must_use]
pub fn issue_session_token() -> (String, String) {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let token = format!("ru_ses_{}", hex_encode(&bytes));
    let digest = red_union_security::hash_token(&token);
    (token, digest)
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Sliding-window rate limiter for authentication and enrollment endpoints.
#[derive(Debug)]
pub struct RateLimiter {
    max_requests: usize,
    window: Duration,
    buckets: Mutex<HashMap<String, VecDeque<DateTime<Utc>>>>,
}

impl RateLimiter {
    /// Creates a rate limiter permitting `max_requests` within `window_secs` per key.
    #[must_use]
    pub fn new(max_requests: usize, window_secs: i64) -> Self {
        Self {
            max_requests: max_requests.max(1),
            window: Duration::seconds(window_secs.max(1)),
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Checks and records an attempt for `key` (e.g. client IP or username).
    pub fn check(&self, key: &str, now: DateTime<Utc>) -> Result<(), AuthError> {
        let mut buckets = self
            .buckets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let queue = buckets.entry(key.to_string()).or_default();
        let cutoff = now - self.window;

        while let Some(&oldest) = queue.front() {
            if oldest < cutoff {
                queue.pop_front();
            } else {
                break;
            }
        }

        if queue.len() >= self.max_requests {
            return Err(AuthError::RateLimited);
        }

        queue.push_back(now);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        hash_password, verify_password, AuthError, Permission, Principal, RateLimiter, Role,
    };
    use chrono::Utc;

    #[test]
    fn password_hash_and_verify_work() {
        let hash = hash_password("correct-horse-battery").expect("hash");
        verify_password("correct-horse-battery", &hash).expect("valid password");
        assert!(matches!(
            verify_password("wrong-password", &hash),
            Err(AuthError::InvalidCredentials)
        ));
    }

    #[test]
    fn rbac_enforces_role_boundaries() {
        let viewer = Principal {
            user_id: "1".into(),
            username: "viewer".into(),
            role: Role::Viewer,
        };
        assert!(viewer.require(Permission::ReadFleet).is_ok());
        assert!(viewer.require(Permission::ReadApplications).is_ok());
        assert!(matches!(
            viewer.require(Permission::ManageApplicationConfig),
            Err(AuthError::Forbidden)
        ));
        assert!(matches!(
            viewer.require(Permission::DispatchHostingJob),
            Err(AuthError::Forbidden)
        ));
        assert!(matches!(
            viewer.require(Permission::ManageEnrollment),
            Err(AuthError::Forbidden)
        ));

        let operator = Principal {
            user_id: "2".into(),
            username: "operator".into(),
            role: Role::Operator,
        };
        assert!(operator.require(Permission::DispatchHostingJob).is_ok());
        assert!(operator
            .require(Permission::ManageApplicationConfig)
            .is_ok());
        assert!(matches!(
            operator.require(Permission::ManageUsersAndSecurity),
            Err(AuthError::Forbidden)
        ));
    }

    #[test]
    fn rate_limiter_blocks_excess_requests() {
        let limiter = RateLimiter::new(2, 60);
        let now = Utc::now();
        limiter.check("10.0.0.1", now).expect("1st");
        limiter.check("10.0.0.1", now).expect("2nd");
        assert!(matches!(
            limiter.check("10.0.0.1", now),
            Err(AuthError::RateLimited)
        ));
    }
}
