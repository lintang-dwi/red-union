//! Website and domain inventory, provisioning, SSL, and health endpoints (Phase 2).

use axum::extract::{Path, State};
use axum::Json;
use chrono::Utc;
use red_union_audit::sanitize_json;
use red_union_auth::Permission;
use red_union_core::{JobSummary, NodeRole};
use red_union_job_engine::{enqueue_idempotent_job, EnqueueJobInput};
use red_union_operation_registry::{TypedOperation, WebServerEngine};
use red_union_provisioning::SiteIsolationSpec;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::api::auth::AuthUser;
use crate::api::error::ApiError;
use crate::app::AppState;
use crate::jobs::ExecutionTarget;
use crate::local_node::LocalNodeAdapter;

#[derive(Debug, Serialize)]
pub struct WebsiteRecord {
    pub id: Uuid,
    pub node_id: Uuid,
    pub domain: String,
    pub site_slug: String,
    pub linux_user: String,
    pub document_root: String,
    pub webserver: String,
    pub php_version: Option<String>,
    pub fpm_socket: Option<String>,
    pub ssl_enabled: bool,
    pub status: String,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct WebsitesListResponse {
    pub websites: Vec<WebsiteRecord>,
}

#[derive(Debug, Deserialize)]
pub struct CreateWebsiteRequest {
    pub node_id: Uuid,
    pub domain: String,
    pub site_slug: String,
    pub webserver: WebServerEngine,
    pub php_version: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct WebsiteActionResponse {
    pub website: WebsiteRecord,
    pub job: JobSummary,
}

#[derive(Debug, Deserialize)]
pub struct IssueSslRequest {
    pub email: String,
}

/// `GET /api/v1/websites` — Lists website inventory across Master and Agent nodes.
pub async fn list_websites(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
) -> Result<Json<WebsitesListResponse>, ApiError> {
    principal.require(Permission::ReadFleet)?;
    let rows = sqlx::query(
        "SELECT id, node_id, domain, site_slug, linux_user, document_root, webserver, php_version, fpm_socket, ssl_enabled, status, created_at
         FROM websites
         ORDER BY created_at DESC",
    )
    .fetch_all(&state.db)
    .await?;

    let mut websites = Vec::with_capacity(rows.len());
    for row in rows {
        let id = Uuid::parse_str(&row.try_get::<String, _>("id")?)
            .map_err(|_| ApiError::Internal("corrupt website id".into()))?;
        let node_id = Uuid::parse_str(&row.try_get::<String, _>("node_id")?)
            .map_err(|_| ApiError::Internal("corrupt node id".into()))?;
        let ssl_int: i64 = row.try_get("ssl_enabled")?;

        websites.push(WebsiteRecord {
            id,
            node_id,
            domain: row.try_get("domain")?,
            site_slug: row.try_get("site_slug")?,
            linux_user: row.try_get("linux_user")?,
            document_root: row.try_get("document_root")?,
            webserver: row.try_get("webserver")?,
            php_version: row.try_get("php_version")?,
            fpm_socket: row.try_get("fpm_socket")?,
            ssl_enabled: ssl_int != 0,
            status: row.try_get("status")?,
            created_at: row.try_get("created_at")?,
        });
    }

    Ok(Json(WebsitesListResponse { websites }))
}

/// `POST /api/v1/websites` — Creates isolated site metadata and dispatches `website.provision`.
pub async fn create_website(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<CreateWebsiteRequest>,
) -> Result<Json<WebsiteActionResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;

    let spec = SiteIsolationSpec::new(&req.domain, &req.site_slug, req.php_version.as_deref())
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;

    let node_role = fetch_node_role(&state, req.node_id).await?;
    let ws_str = match req.webserver {
        WebServerEngine::Nginx => "nginx",
        WebServerEngine::Apache => "apache",
    };

    let website_id = Uuid::new_v4();
    let now_str = Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO websites (id, node_id, domain, site_slug, linux_user, document_root, webserver, php_version, fpm_socket, ssl_enabled, status, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, 'provisioning', ?10)",
    )
    .bind(website_id.to_string())
    .bind(req.node_id.to_string())
    .bind(&spec.domain)
    .bind(&spec.site_slug)
    .bind(&spec.linux_user)
    .bind(&spec.document_root)
    .bind(ws_str)
    .bind(&spec.php_version)
    .bind(&spec.fpm_socket)
    .bind(&now_str)
    .execute(&state.db)
    .await?;

    let typed_op = TypedOperation::WebsiteProvision {
        domain: spec.domain.clone(),
        site_slug: spec.site_slug.clone(),
        webserver: req.webserver,
        php_version: spec.php_version.clone(),
    };
    let job = dispatch_site_job(
        &state,
        req.node_id,
        node_role,
        &principal.username,
        typed_op,
    )
    .await?;

    Ok(Json(WebsiteActionResponse {
        website: WebsiteRecord {
            id: website_id,
            node_id: req.node_id,
            domain: spec.domain,
            site_slug: spec.site_slug,
            linux_user: spec.linux_user,
            document_root: spec.document_root,
            webserver: ws_str.to_string(),
            php_version: spec.php_version,
            fpm_socket: spec.fpm_socket,
            ssl_enabled: false,
            status: "provisioning".to_string(),
            created_at: now_str,
        },
        job,
    }))
}

/// `POST /api/v1/websites/:id/ssl` — Dispatches `website.issue_ssl` and marks SSL enabled.
pub async fn issue_website_ssl(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
    Json(req): Json<IssueSslRequest>,
) -> Result<Json<JobSummary>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_website(&state, website_id).await?;
    let node_role = fetch_node_role(&state, site.node_id).await?;

    let webserver = if site.webserver == "apache" {
        WebServerEngine::Apache
    } else {
        WebServerEngine::Nginx
    };

    let typed_op = TypedOperation::WebsiteIssueSsl {
        domain: site.domain,
        email: req.email,
        webserver,
    };
    typed_op.validate()?;

    let job = dispatch_site_job(
        &state,
        site.node_id,
        node_role,
        &principal.username,
        typed_op,
    )
    .await?;
    sqlx::query("UPDATE websites SET ssl_enabled = 1 WHERE id = ?1")
        .bind(website_id.to_string())
        .execute(&state.db)
        .await?;

    Ok(Json(job))
}

/// `POST /api/v1/websites/:id/health` — Dispatches `website.health_check`.
pub async fn check_website_health(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(website_id): Path<Uuid>,
) -> Result<Json<JobSummary>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let site = fetch_website(&state, website_id).await?;
    let node_role = fetch_node_role(&state, site.node_id).await?;

    let typed_op = TypedOperation::WebsiteHealthCheck {
        domain: site.domain,
        site_slug: site.site_slug,
    };
    let job = dispatch_site_job(
        &state,
        site.node_id,
        node_role,
        &principal.username,
        typed_op,
    )
    .await?;
    Ok(Json(job))
}

async fn fetch_node_role(state: &AppState, node_id: Uuid) -> Result<NodeRole, ApiError> {
    let row = sqlx::query("SELECT role FROM nodes WHERE id = ?1 LIMIT 1")
        .bind(node_id.to_string())
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::NotFound("Target node not found.".to_string()))?;

    match row.try_get::<String, _>("role")?.as_str() {
        "master" => Ok(NodeRole::Master),
        "agent" => Ok(NodeRole::Agent),
        _ => Err(ApiError::Internal("corrupt node role".into())),
    }
}

async fn fetch_website(state: &AppState, website_id: Uuid) -> Result<WebsiteRecord, ApiError> {
    let row = sqlx::query(
        "SELECT id, node_id, domain, site_slug, linux_user, document_root, webserver, php_version, fpm_socket, ssl_enabled, status, created_at
         FROM websites WHERE id = ?1 LIMIT 1",
    )
    .bind(website_id.to_string())
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::NotFound("Website not found.".to_string()))?;

    let node_id = Uuid::parse_str(&row.try_get::<String, _>("node_id")?)
        .map_err(|_| ApiError::Internal("corrupt node id".into()))?;

    Ok(WebsiteRecord {
        id: website_id,
        node_id,
        domain: row.try_get("domain")?,
        site_slug: row.try_get("site_slug")?,
        linux_user: row.try_get("linux_user")?,
        document_root: row.try_get("document_root")?,
        webserver: row.try_get("webserver")?,
        php_version: row.try_get("php_version")?,
        fpm_socket: row.try_get("fpm_socket")?,
        ssl_enabled: row.try_get::<i64, _>("ssl_enabled")? != 0,
        status: row.try_get("status")?,
        created_at: row.try_get("created_at")?,
    })
}

async fn dispatch_site_job(
    state: &AppState,
    node_id: Uuid,
    node_role: NodeRole,
    actor: &str,
    typed_op: TypedOperation,
) -> Result<JobSummary, ApiError> {
    let params_val = serde_json::to_value(&typed_op)
        .map_err(|e| ApiError::Internal(format!("serialize op: {e}")))?;
    let sanitized = sanitize_json(&params_val);
    let sanitized_str = serde_json::to_string(&sanitized)
        .map_err(|e| ApiError::Internal(format!("json encode: {e}")))?;

    let (job, created) = enqueue_idempotent_job(
        &state.db,
        &state.job_bus,
        EnqueueJobInput {
            node_id,
            idempotency_key: &Uuid::new_v4().to_string(),
            operation: typed_op.operation_name(),
            sanitized_params_json: &sanitized_str,
            actor,
            timeout_secs: 180,
        },
    )
    .await?;

    red_union_audit::record_event(
        &state.db,
        actor,
        Some(node_id),
        typed_op.operation_name(),
        &sanitized,
        if created { "queued" } else { "deduplicated" },
        None,
    )
    .await?;

    if created && ExecutionTarget::for_node_role(node_role) == ExecutionTarget::MasterLocal {
        let db = state.db.clone();
        let bus = state.job_bus.clone();
        let runner = state.runner.clone();
        let manifests_dir = state.manifests_dir.clone();
        let os_info = state.os_info.clone();
        let job_id = job.id;

        tokio::spawn(async move {
            LocalNodeAdapter::execute_local_job(
                &db,
                &bus,
                &runner,
                &manifests_dir,
                &os_info,
                job_id,
                &typed_op,
            )
            .await;
        });
    }

    Ok(job)
}
