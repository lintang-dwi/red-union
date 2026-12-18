//! Structured, non-leaking HTTP error responses for `/api/v1`.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use red_union_audit::AuditError;
use red_union_auth::AuthError;
use red_union_database::DatabaseError;
use red_union_file_manager::FileError;
use red_union_job_engine::JobEngineError;
use red_union_operation_registry::RegistryError;
use red_union_package_manager::PackageError;
use serde::Serialize;

/// Safe public error payload returned by the Control Plane API.
#[derive(Debug, Serialize)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

#[derive(Debug, Serialize)]
pub struct ErrorDetail {
    pub code: &'static str,
    pub message: String,
}

/// Application error wrapper mapping internal failures to safe HTTP status codes.
#[derive(Debug)]
pub enum ApiError {
    Internal(String),
    BadRequest(String),
    Unauthorized(String),
    Forbidden(String),
    NotFound(String),
    Conflict(String),
    NodeUnavailable(String),
    ApplicationUnavailable(String),
    TooManyRequests(String),
}

impl From<DatabaseError> for ApiError {
    fn from(err: DatabaseError) -> Self {
        tracing::error!(error = %err, "database operation failed");
        Self::Internal("A persistence error occurred while processing the request.".to_string())
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        if let sqlx::Error::Database(ref db_err) = err {
            if db_err.message().contains("UNIQUE constraint failed") {
                return Self::Conflict("A conflicting record already exists.".to_string());
            }
        }
        tracing::error!(error = %err, "sqlx operation failed");
        Self::Internal("A persistence error occurred while processing the request.".to_string())
    }
}

impl From<AuditError> for ApiError {
    fn from(err: AuditError) -> Self {
        tracing::error!(error = %err, "audit operation failed");
        Self::Internal("Failed to record audit event.".to_string())
    }
}

impl From<AuthError> for ApiError {
    fn from(err: AuthError) -> Self {
        match err {
            AuthError::InvalidCredentials | AuthError::Unauthorized => {
                Self::Unauthorized("Authentication required or invalid credentials.".to_string())
            }
            AuthError::Forbidden => {
                Self::Forbidden("You do not have permission to perform this action.".to_string())
            }
            AuthError::RateLimited => {
                Self::TooManyRequests("Too many requests; please try again shortly.".to_string())
            }
            other => Self::BadRequest(other.to_string()),
        }
    }
}

impl From<RegistryError> for ApiError {
    fn from(err: RegistryError) -> Self {
        Self::BadRequest(err.to_string())
    }
}

impl From<PackageError> for ApiError {
    fn from(err: PackageError) -> Self {
        Self::BadRequest(err.to_string())
    }
}

impl From<FileError> for ApiError {
    fn from(err: FileError) -> Self {
        match err {
            FileError::InvalidPath(msg) => Self::BadRequest(msg),
            FileError::DisallowedPath => Self::Forbidden(
                "Path is outside the allowlisted file roots or contains forbidden traversal."
                    .to_string(),
            ),
            FileError::Protected(msg) => Self::Forbidden(msg),
            FileError::NotFound(msg) => Self::NotFound(msg),
            FileError::Conflict(msg) => Self::Conflict(msg),
            FileError::InvalidInput(msg) => Self::BadRequest(msg),
            FileError::Unsupported(msg) => Self::BadRequest(msg),
            FileError::LimitExceeded(msg) => Self::BadRequest(msg),
            FileError::Io(io_err) => {
                tracing::error!(error = %io_err, "file manager io error");
                Self::Internal(
                    "A filesystem error occurred while processing the request.".to_string(),
                )
            }
        }
    }
}

impl From<JobEngineError> for ApiError {
    fn from(err: JobEngineError) -> Self {
        match err {
            JobEngineError::Registry(r) => Self::BadRequest(r.to_string()),
            JobEngineError::File(f) => Self::from(f),
            JobEngineError::ManifestNotFound(id) => {
                Self::NotFound(format!("Manifest '{id}' not found."))
            }
            JobEngineError::JobNotFound(id) => Self::NotFound(format!("Job '{id}' not found.")),
            other => {
                tracing::error!(error = %other, "job engine error");
                Self::Internal("Job engine encountered an internal error.".to_string())
            }
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::Internal(msg) => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error", msg),
            Self::BadRequest(msg) => (StatusCode::BAD_REQUEST, "bad_request", msg),
            Self::Unauthorized(msg) => (StatusCode::UNAUTHORIZED, "unauthorized", msg),
            Self::Forbidden(msg) => (StatusCode::FORBIDDEN, "forbidden", msg),
            Self::NotFound(msg) => (StatusCode::NOT_FOUND, "not_found", msg),
            Self::Conflict(msg) => (StatusCode::CONFLICT, "conflict", msg),
            Self::NodeUnavailable(msg) => {
                (StatusCode::SERVICE_UNAVAILABLE, "node_unavailable", msg)
            }
            Self::ApplicationUnavailable(msg) => (
                StatusCode::SERVICE_UNAVAILABLE,
                "application_unavailable",
                msg,
            ),
            Self::TooManyRequests(msg) => (StatusCode::TOO_MANY_REQUESTS, "rate_limited", msg),
        };

        (
            status,
            Json(ErrorBody {
                error: ErrorDetail { code, message },
            }),
        )
            .into_response()
    }
}
