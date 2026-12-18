//! Authentication, RBAC extractor, and session endpoints.

use axum::extract::{FromRequestParts, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::Json;
use chrono::{Duration, Utc};
use red_union_auth::{hash_password, verify_password, AuthError, Principal, Role};
use red_union_security::{generate_session_token, hash_token};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::api::error::ApiError;
use crate::app::AppState;

/// Axum extractor that validates `Authorization: Bearer <token>` against SQLite sessions.
#[derive(Debug, Clone)]
pub struct AuthUser(pub Principal);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or(AuthError::Unauthorized)?;

        let token = header
            .strip_prefix("Bearer ")
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .ok_or(AuthError::Unauthorized)?;

        let digest = hash_token(token);
        let now_str = Utc::now().to_rfc3339();

        let row = sqlx::query(
            "SELECT u.id, u.username, u.role, s.expires_at
             FROM sessions s
             JOIN users u ON u.id = s.user_id
             WHERE s.token_hash = ?1 AND s.expires_at > ?2
             LIMIT 1",
        )
        .bind(&digest)
        .bind(&now_str)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AuthError::Unauthorized)?;

        let role_str: String = row.try_get("role")?;
        let role = Role::parse(&role_str)?;

        Ok(Self(Principal {
            user_id: row.try_get("id")?,
            username: row.try_get("username")?,
            role,
        }))
    }
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub user: Principal,
}

/// Ensures an initial admin account exists if `users` is empty.
pub async fn ensure_bootstrap_user(
    pool: &SqlitePool,
    username: &str,
    password: &str,
    role: Role,
) -> Result<(), ApiError> {
    let existing = sqlx::query("SELECT id FROM users WHERE username = ?1 LIMIT 1")
        .bind(username)
        .fetch_optional(pool)
        .await?;

    if existing.is_some() {
        return Ok(());
    }

    let hash = hash_password(password)?;
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO users (id, username, password_hash, role, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )
    .bind(id)
    .bind(username)
    .bind(hash)
    .bind(role.as_str())
    .bind(now)
    .execute(pool)
    .await?;

    Ok(())
}

/// `POST /api/v1/auth/login` (rate-limited).
pub async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, ApiError> {
    let now = Utc::now();
    state.auth_limiter.check(&req.username, now)?;

    let row = sqlx::query(
        "SELECT id, username, password_hash, role FROM users WHERE username = ?1 LIMIT 1",
    )
    .bind(&req.username)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AuthError::InvalidCredentials)?;

    let password_hash: String = row.try_get("password_hash")?;
    verify_password(&req.password, &password_hash)?;

    let user_id: String = row.try_get("id")?;
    let username: String = row.try_get("username")?;
    let role = Role::parse(&row.try_get::<String, _>("role")?)?;

    let (token, token_hash) = generate_session_token();
    let expires_at = (now + Duration::hours(12)).to_rfc3339();

    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, expires_at, created_at)
         VALUES (?1, ?2, ?3, ?4)",
    )
    .bind(token_hash)
    .bind(&user_id)
    .bind(expires_at)
    .bind(now.to_rfc3339())
    .execute(&state.db)
    .await?;

    let _ = red_union_audit::record_event(
        &state.db,
        &username,
        None,
        "auth.login",
        &serde_json::json!({"username": username}),
        "succeeded",
        None,
    )
    .await;

    Ok(Json(LoginResponse {
        token,
        user: Principal {
            user_id,
            username,
            role,
        },
    }))
}

/// `GET /api/v1/auth/me`
pub async fn me(AuthUser(principal): AuthUser) -> Json<Principal> {
    Json(principal)
}

#[derive(Debug, Serialize)]
pub struct SetupStatusResponse {
    pub needs_setup: bool,
}

#[derive(Debug, Deserialize)]
pub struct SetupInitRequest {
    pub username: String,
    pub password: String,
}

/// `GET /api/v1/setup/status` — Returns `needs_setup: true` when no users exist yet.
pub async fn setup_status(
    State(state): State<AppState>,
) -> Result<Json<SetupStatusResponse>, ApiError> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&state.db)
        .await?;
    Ok(Json(SetupStatusResponse {
        needs_setup: count == 0,
    }))
}

/// `POST /api/v1/setup/initialize` — Creates the initial Admin user once;
/// automatically disabled once any user exists.
pub async fn setup_initialize(
    State(state): State<AppState>,
    Json(req): Json<SetupInitRequest>,
) -> Result<Json<LoginResponse>, ApiError> {
    if req.username.trim().len() < 3 || req.password.len() < 8 {
        return Err(ApiError::BadRequest(
            "Username must be >= 3 chars and password >= 8 chars.".to_string(),
        ));
    }

    let hash = hash_password(&req.password)?;
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let username = req.username.trim().to_string();

    let mut tx = state.db.begin().await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&mut *tx)
        .await?;
    if count > 0 {
        return Err(ApiError::Forbidden(
            "Initial setup has already been completed.".to_string(),
        ));
    }

    sqlx::query(
        "INSERT INTO users (id, username, password_hash, role, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )
    .bind(id)
    .bind(&username)
    .bind(hash)
    .bind(Role::Admin.as_str())
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    login(
        State(state),
        Json(LoginRequest {
            username,
            password: req.password,
        }),
    )
    .await
}
