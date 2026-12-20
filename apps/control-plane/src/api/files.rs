//! Confined File Manager API (aaPanel-style "Files" backend).
//!
//! Live read and upload endpoints execute inline on the Master node or
//! dispatch through signed RUAP jobs on enrolled online Worker Agents. Mutating
//! endpoints run through typed `operation-registry` operations on both Master
//! (`local_node`) and remote Agents.

use std::path::Path;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use axum::Json;
use base64::Engine as _;
use chrono::Utc;
use red_union_audit::{record_event, sanitize_json};
use red_union_auth::Permission;
use red_union_core::NodeRole;
use red_union_file_manager::{
    self as fm, ContentSearchResult, DirListing, DirSize, FileError, FilePreview, FileRoots,
    NameSearchResult, RecycleItem, MAX_UPLOAD_BYTES,
};
use red_union_job_engine::{enqueue_idempotent_job, EnqueueJobInput};
use red_union_operation_registry::TypedOperation;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::api::auth::AuthUser;
use crate::api::error::ApiError;
use crate::api::nodes::{resolve_target_node, NodeTarget};
use crate::api::op_runner::{run_typed_operation_sync, OperationResponse};
use crate::app::AppState;

const DEFAULT_PER_PAGE: usize = 100;
const MAX_DOWNLOAD_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Deserialize)]
pub struct NodeQuery {
    pub node_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct FileListQuery {
    pub path: Option<String>,
    pub page: Option<usize>,
    pub per_page: Option<usize>,
    pub node_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct FilePathQuery {
    pub path: String,
    pub node_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub path: Option<String>,
    pub q: String,
    pub mode: Option<String>,
    pub include_subdirs: Option<bool>,
    pub limit: Option<usize>,
    pub node_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct WriteRequest {
    pub node_id: Option<Uuid>,
    pub path: String,
    pub content: String,
    pub overwrite: Option<bool>,
    pub create_parents: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct MkdirRequest {
    pub node_id: Option<Uuid>,
    pub path: String,
}

#[derive(Debug, Deserialize)]
pub struct TwoPathRequest {
    pub node_id: Option<Uuid>,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Deserialize)]
pub struct DeleteRequest {
    pub node_id: Option<Uuid>,
    pub path: Option<String>,
    pub paths: Option<Vec<String>>,
    pub recycle: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct ChmodRequest {
    pub node_id: Option<Uuid>,
    pub path: String,
    pub mode: String,
    pub recursive: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct ProtectRequest {
    pub node_id: Option<Uuid>,
    pub path: String,
    pub protected: bool,
}

#[derive(Debug, Deserialize)]
pub struct UploadRequest {
    pub node_id: Option<Uuid>,
    pub directory: String,
    pub filename: String,
    pub content_base64: String,
    pub overwrite: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct RemoteDownloadRequest {
    pub node_id: Option<Uuid>,
    pub url: String,
    pub directory: String,
    pub filename: String,
}

#[derive(Debug, Deserialize)]
pub struct CompressRequest {
    pub node_id: Option<Uuid>,
    pub paths: Vec<String>,
    pub target: String,
    pub format: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ExtractRequest {
    pub node_id: Option<Uuid>,
    pub archive: String,
    pub destination: String,
}

#[derive(Debug, Deserialize)]
pub struct RecycleRestoreRequest {
    pub node_id: Option<Uuid>,
    pub id: String,
}

#[derive(Debug, Deserialize)]
pub struct EmptyRecycleRequest {
    pub node_id: Option<Uuid>,
    pub root: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FileRootsResponse {
    pub roots: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct UploadResponse {
    pub path: String,
    pub filename: String,
    pub size: usize,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct DeleteFilesResponse {
    pub results: Vec<OperationResponse>,
}

#[derive(Debug, Serialize)]
pub struct RecycleBinResponse {
    pub items: Vec<RecycleItem>,
}

#[derive(Debug, Serialize)]
pub struct FileFavoriteRecord {
    pub id: Uuid,
    pub path: String,
    pub name: String,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct FileFavoritesResponse {
    pub favorites: Vec<FileFavoriteRecord>,
}

#[derive(Debug, Serialize)]
pub struct FileFavoriteResponse {
    pub favorite: FileFavoriteRecord,
}

#[derive(Debug, Serialize)]
pub struct DeleteFavoriteResponse {
    pub deleted: bool,
}

#[derive(Debug, Deserialize)]
pub struct FavoriteRequest {
    pub path: String,
}

/// `GET /api/v1/files/roots` — Lists configured file roots for the selected node.
pub async fn list_file_roots(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Query(query): Query<NodeQuery>,
) -> Result<Json<FileRootsResponse>, ApiError> {
    principal.require(Permission::ReadApplications)?;
    let target = resolve_target_node(&state.db, query.node_id).await?;
    if matches!(target.role, NodeRole::Master) {
        return Ok(Json(FileRootsResponse {
            roots: state.file_roots.display_roots(),
        }));
    }
    let resp: FileRootsResponse = run_agent_file_query(
        &state,
        &target,
        &principal.username,
        TypedOperation::FileRoots,
        15,
    )
    .await?;
    Ok(Json(resp))
}

/// `GET /api/v1/files` — Lists a directory inside the allowed roots.
pub async fn list_files(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Query(query): Query<FileListQuery>,
) -> Result<Json<DirListing>, ApiError> {
    principal.require(Permission::ReadApplications)?;
    let target = resolve_target_node(&state.db, query.node_id).await?;
    let page = query.page.unwrap_or(1);
    let per_page = query.per_page.unwrap_or(DEFAULT_PER_PAGE);
    if matches!(target.role, NodeRole::Master) {
        let default_path = default_root_path(&state.file_roots)?;
        let path = query.path.unwrap_or(default_path);
        let listing = fm::list_directory(&state.file_roots, Path::new(&path), page, per_page)?;
        return Ok(Json(listing));
    }
    let listing: DirListing = run_agent_file_query(
        &state,
        &target,
        &principal.username,
        TypedOperation::FileList {
            path: query.path,
            page,
            per_page,
        },
        15,
    )
    .await?;
    Ok(Json(listing))
}

/// `GET /api/v1/files/size` — Computes recursive file/directory size.
pub async fn file_size(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Query(query): Query<FilePathQuery>,
) -> Result<Json<DirSize>, ApiError> {
    principal.require(Permission::ReadApplications)?;
    let target = resolve_target_node(&state.db, query.node_id).await?;
    if matches!(target.role, NodeRole::Master) {
        let size = fm::calculate_directory_size(&state.file_roots, Path::new(&query.path))?;
        return Ok(Json(size));
    }
    let size: DirSize = run_agent_file_query(
        &state,
        &target,
        &principal.username,
        TypedOperation::FileDirSize { path: query.path },
        30,
    )
    .await?;
    Ok(Json(size))
}

/// `GET /api/v1/files/content` — Bounded text preview of a file.
pub async fn file_content(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Query(query): Query<FilePathQuery>,
) -> Result<Json<FilePreview>, ApiError> {
    principal.require(Permission::ManageApplicationConfig)?;
    let target = resolve_target_node(&state.db, query.node_id).await?;
    if matches!(target.role, NodeRole::Master) {
        let preview = fm::read_file(
            &state.file_roots,
            Path::new(&query.path),
            fm::MAX_TEXT_PREVIEW_BYTES,
        )?;
        return Ok(Json(preview));
    }
    let preview: FilePreview = run_agent_file_query(
        &state,
        &target,
        &principal.username,
        TypedOperation::FileRead { path: query.path },
        15,
    )
    .await?;
    Ok(Json(preview))
}

#[derive(Debug, Deserialize)]
struct DownloadPayload {
    bytes_base64: String,
}

/// `GET /api/v1/files/download` — Downloads raw bytes from a file.
pub async fn file_download(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Query(query): Query<FilePathQuery>,
) -> Result<Response, ApiError> {
    principal.require(Permission::ManageApplicationConfig)?;
    let target = resolve_target_node(&state.db, query.node_id).await?;
    let bytes = if matches!(target.role, NodeRole::Master) {
        fm::read_bytes(
            &state.file_roots,
            Path::new(&query.path),
            MAX_DOWNLOAD_BYTES,
        )?
    } else {
        let payload: DownloadPayload = run_agent_file_query(
            &state,
            &target,
            &principal.username,
            TypedOperation::FileDownload {
                path: query.path.clone(),
            },
            30,
        )
        .await?;
        base64::engine::general_purpose::STANDARD
            .decode(payload.bytes_base64.as_bytes())
            .map_err(|_| ApiError::Internal("invalid base64 payload from agent".into()))?
    };

    let file_name = Path::new(&query.path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "download".to_string());
    let safe_name: String = file_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let safe_name = if safe_name.is_empty() {
        "download".to_string()
    } else {
        safe_name
    };

    let mut response = Response::new(Body::from(bytes));
    *response.status_mut() = StatusCode::OK;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    let disposition = format!("attachment; filename=\"{safe_name}\"");
    let value = HeaderValue::from_str(&disposition)
        .map_err(|_| ApiError::Internal("invalid download header".to_string()))?;
    response
        .headers_mut()
        .insert(header::CONTENT_DISPOSITION, value);
    Ok(response)
}

/// `GET /api/v1/files/search` — Search file contents or entry names.
pub async fn file_search(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Query(query): Query<SearchQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let mode = query.mode.as_deref().unwrap_or("content");
    match mode {
        "content" => principal.require(Permission::ManageApplicationConfig)?,
        "name" => principal.require(Permission::ReadApplications)?,
        _ => {
            return Err(ApiError::BadRequest(
                "mode must be 'content' or 'name'".to_string(),
            ))
        }
    }
    let target = resolve_target_node(&state.db, query.node_id).await?;
    let include_subdirs = query.include_subdirs.unwrap_or(false);
    let limit = query.limit.unwrap_or(100);
    if !matches!(target.role, NodeRole::Master) {
        let value: serde_json::Value = run_agent_file_query(
            &state,
            &target,
            &principal.username,
            TypedOperation::FileSearch {
                path: query.path,
                query: query.q,
                mode: mode.to_string(),
                include_subdirs,
                limit,
            },
            30,
        )
        .await?;
        return Ok(Json(value));
    }
    let default_path = default_root_path(&state.file_roots)?;
    let base = query.path.unwrap_or(default_path);

    let value = match mode {
        "name" => {
            let result: NameSearchResult = fm::search_file_names(
                &state.file_roots,
                Path::new(&base),
                &query.q,
                include_subdirs,
                limit,
            )?;
            serde_json::to_value(result)
        }
        _ => {
            let result: ContentSearchResult = fm::search_file_contents(
                &state.file_roots,
                Path::new(&base),
                &query.q,
                include_subdirs,
                limit,
            )?;
            serde_json::to_value(result)
        }
    }
    .map_err(|e| ApiError::Internal(format!("serialize search result: {e}")))?;

    Ok(Json(value))
}

/// `POST /api/v1/files/write` — Creates or overwrites a text file.
pub async fn write_file(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<WriteRequest>,
) -> Result<Json<OperationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let op = TypedOperation::FileWrite {
        path: req.path,
        content: req.content,
        overwrite: req.overwrite.unwrap_or(false),
        create_parents: req.create_parents.unwrap_or(false),
    };
    let response = run_file_op(&state, &principal.username, req.node_id, op, 60).await?;
    Ok(Json(response))
}

/// `POST /api/v1/files/mkdir` — Creates a directory.
pub async fn make_directory(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<MkdirRequest>,
) -> Result<Json<OperationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let op = TypedOperation::FileMkdir { path: req.path };
    let response = run_file_op(&state, &principal.username, req.node_id, op, 60).await?;
    Ok(Json(response))
}

/// `POST /api/v1/files/rename` — Renames a file or directory.
pub async fn rename_file(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<TwoPathRequest>,
) -> Result<Json<OperationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let op = TypedOperation::FileRename {
        from: req.from,
        to: req.to,
    };
    let response = run_file_op(&state, &principal.username, req.node_id, op, 60).await?;
    Ok(Json(response))
}

/// `POST /api/v1/files/copy` — Copies a file or directory.
pub async fn copy_file(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<TwoPathRequest>,
) -> Result<Json<OperationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let op = TypedOperation::FileCopy {
        from: req.from,
        to: req.to,
    };
    let response = run_file_op(&state, &principal.username, req.node_id, op, 300).await?;
    Ok(Json(response))
}

/// `POST /api/v1/files/move` — Moves a file or directory.
pub async fn move_file(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<TwoPathRequest>,
) -> Result<Json<OperationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let op = TypedOperation::FileMove {
        from: req.from,
        to: req.to,
    };
    let response = run_file_op(&state, &principal.username, req.node_id, op, 60).await?;
    Ok(Json(response))
}

/// `POST /api/v1/files/delete` — Deletes one or more paths (recycle bin by default).
pub async fn delete_files(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<DeleteRequest>,
) -> Result<Json<DeleteFilesResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;

    let mut paths: Vec<String> = Vec::new();
    if let Some(list) = req.paths {
        paths.extend(list);
    }
    if let Some(single) = req.path {
        paths.push(single);
    }
    if paths.is_empty() {
        return Err(ApiError::BadRequest(
            "Provide 'path' or a non-empty 'paths' array.".to_string(),
        ));
    }

    let recycle = req.recycle.unwrap_or(true);
    let mut results = Vec::with_capacity(paths.len());
    for path in paths {
        let op = TypedOperation::FileDelete { path, recycle };
        let response = run_file_op(&state, &principal.username, req.node_id, op, 120).await?;
        results.push(response);
    }
    Ok(Json(DeleteFilesResponse { results }))
}

/// `POST /api/v1/files/chmod` — Changes POSIX permissions.
pub async fn chmod_file(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<ChmodRequest>,
) -> Result<Json<OperationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let recursive = req.recursive.unwrap_or(false);
    let op = TypedOperation::FileChmod {
        path: req.path,
        mode: req.mode,
        recursive,
    };
    let timeout = if recursive { 300 } else { 60 };
    let response = run_file_op(&state, &principal.username, req.node_id, op, timeout).await?;
    Ok(Json(response))
}

/// `POST /api/v1/files/protect` — Toggles the read-only protected flag.
pub async fn protect_file(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<ProtectRequest>,
) -> Result<Json<OperationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let op = TypedOperation::FileProtect {
        path: req.path,
        protected: req.protected,
    };
    let response = run_file_op(&state, &principal.username, req.node_id, op, 60).await?;
    Ok(Json(response))
}

/// `POST /api/v1/files/upload` — Base64 upload on Master or enrolled Worker Agent.
pub async fn upload_file(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<UploadRequest>,
) -> Result<Json<UploadResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let target_node = resolve_target_node(&state.db, req.node_id).await?;

    let bytes = base64::engine::general_purpose::STANDARD
        .decode(req.content_base64.as_bytes())
        .map_err(|_| ApiError::BadRequest("content_base64 is not valid base64.".to_string()))?;
    if bytes.len() > MAX_UPLOAD_BYTES {
        return Err(ApiError::BadRequest(format!(
            "Upload exceeds the {MAX_UPLOAD_BYTES} byte limit."
        )));
    }

    if !matches!(target_node.role, NodeRole::Master) {
        let overwrite = req.overwrite.unwrap_or(false);
        let op = TypedOperation::FileUpload {
            directory: req.directory.clone(),
            filename: req.filename.clone(),
            content_base64: req.content_base64,
            overwrite,
        };
        #[derive(Deserialize)]
        struct AgentUploadPayload {
            path: String,
            filename: String,
            size: usize,
            message: String,
        }
        let payload: AgentUploadPayload =
            run_agent_file_query(&state, &target_node, &principal.username, op, 60).await?;
        let sanitized = serde_json::json!({
            "directory": req.directory,
            "filename": req.filename,
            "size": payload.size,
        });
        record_event(
            &state.db,
            &principal.username,
            Some(target_node.id),
            "file.upload",
            &sanitized,
            "succeeded",
            None,
        )
        .await?;
        return Ok(Json(UploadResponse {
            path: payload.path,
            filename: payload.filename,
            size: payload.size,
            message: payload.message,
        }));
    }

    let target_path =
        fm::split_confined_target(&state.file_roots, Path::new(&req.directory), &req.filename)?;
    let message = fm::write_bytes(
        &state.file_roots,
        &target_path,
        &bytes,
        req.overwrite.unwrap_or(false),
        false,
    )?;

    let sanitized = serde_json::json!({
        "directory": req.directory,
        "filename": req.filename,
        "size": bytes.len(),
    });
    record_event(
        &state.db,
        &principal.username,
        Some(target_node.id),
        "file.upload",
        &sanitized,
        "succeeded",
        None,
    )
    .await?;

    Ok(Json(UploadResponse {
        path: fm::display_path(&target_path),
        filename: req.filename,
        size: bytes.len(),
        message,
    }))
}

/// `POST /api/v1/files/remote-download` — Queues `file.remote_download` via curl.
pub async fn remote_download(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<RemoteDownloadRequest>,
) -> Result<Json<OperationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let op = TypedOperation::FileRemoteDownload {
        url: req.url,
        directory: req.directory,
        filename: req.filename,
    };
    let response = run_file_op(&state, &principal.username, req.node_id, op, 310).await?;
    Ok(Json(response))
}

/// `POST /api/v1/files/compress` — Creates a `.tar` or `.tar.gz` archive.
pub async fn compress_files(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<CompressRequest>,
) -> Result<Json<OperationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let op = TypedOperation::FileCompress {
        paths: req.paths,
        target: req.target,
        format: req.format.unwrap_or_else(|| "tar.gz".to_string()),
    };
    let response = run_file_op(&state, &principal.username, req.node_id, op, 300).await?;
    Ok(Json(response))
}

/// `POST /api/v1/files/extract` — Extracts a `.tar` or `.tar.gz` archive.
pub async fn extract_files(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<ExtractRequest>,
) -> Result<Json<OperationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let op = TypedOperation::FileExtract {
        archive: req.archive,
        destination: req.destination,
    };
    let response = run_file_op(&state, &principal.username, req.node_id, op, 300).await?;
    Ok(Json(response))
}

/// `GET /api/v1/files/recycle-bin` — Lists recycle bin entries.
pub async fn list_recycle_bin(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Query(query): Query<NodeQuery>,
) -> Result<Json<RecycleBinResponse>, ApiError> {
    principal.require(Permission::ReadApplications)?;
    let target = resolve_target_node(&state.db, query.node_id).await?;
    if matches!(target.role, NodeRole::Master) {
        let items = fm::list_recycle_bin(&state.file_roots)?;
        return Ok(Json(RecycleBinResponse { items }));
    }
    let items: RecycleBinPayload = run_agent_file_query(
        &state,
        &target,
        &principal.username,
        TypedOperation::FileRecycleList,
        15,
    )
    .await?;
    Ok(Json(RecycleBinResponse { items: items.items }))
}

#[derive(Debug, Deserialize)]
struct RecycleBinPayload {
    items: Vec<RecycleItem>,
}

/// `POST /api/v1/files/recycle-bin/restore` — Restores a recycle bin entry.
pub async fn restore_recycle_item(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<RecycleRestoreRequest>,
) -> Result<Json<OperationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let op = TypedOperation::FileRestore { recycle_id: req.id };
    let response = run_file_op(&state, &principal.username, req.node_id, op, 120).await?;
    Ok(Json(response))
}

/// `DELETE /api/v1/files/recycle-bin/{id}` — Permanently deletes one recycle bin entry.
pub async fn purge_recycle_item(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    AxumPath(recycle_id): AxumPath<String>,
    Query(query): Query<NodeQuery>,
) -> Result<Json<OperationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let op = TypedOperation::FilePurge { recycle_id };
    let response = run_file_op(&state, &principal.username, query.node_id, op, 120).await?;
    Ok(Json(response))
}

/// `POST /api/v1/files/recycle-bin/empty` — Empties one root or all recycle bins.
pub async fn empty_recycle_bin(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<EmptyRecycleRequest>,
) -> Result<Json<OperationResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let op = TypedOperation::FileEmptyRecycle { root: req.root };
    let response = run_file_op(&state, &principal.username, req.node_id, op, 120).await?;
    Ok(Json(response))
}

/// `GET /api/v1/files/favorites` — Lists file-manager favorites.
pub async fn list_favorites(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
) -> Result<Json<FileFavoritesResponse>, ApiError> {
    principal.require(Permission::ReadApplications)?;
    let rows = sqlx::query(
        "SELECT id, path, name, created_at FROM file_favorites ORDER BY created_at DESC",
    )
    .fetch_all(&state.db)
    .await?;
    let mut favorites = Vec::with_capacity(rows.len());
    for row in rows {
        let id = Uuid::parse_str(&row.try_get::<String, _>("id")?)
            .map_err(|_| ApiError::Internal("corrupt favorite id".into()))?;
        favorites.push(FileFavoriteRecord {
            id,
            path: row.try_get("path")?,
            name: row.try_get("name")?,
            created_at: row.try_get("created_at")?,
        });
    }
    Ok(Json(FileFavoritesResponse { favorites }))
}

/// `POST /api/v1/files/favorites` — Adds an allowlisted path to favorites.
pub async fn add_favorite(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Json(req): Json<FavoriteRequest>,
) -> Result<Json<FileFavoriteResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let confined = state.file_roots.confine(Path::new(&req.path))?;
    if !confined.exists() {
        return Err(ApiError::NotFound(format!(
            "Path '{}' does not exist.",
            fm::display_path(&confined)
        )));
    }
    let path = fm::display_path(&confined);
    let name = confined
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.clone());
    let id = Uuid::new_v4();
    let created_at = Utc::now().to_rfc3339();

    sqlx::query("INSERT INTO file_favorites (id, path, name, created_at) VALUES (?1, ?2, ?3, ?4)")
        .bind(id.to_string())
        .bind(&path)
        .bind(&name)
        .bind(&created_at)
        .execute(&state.db)
        .await?;

    record_event(
        &state.db,
        &principal.username,
        None,
        "file.favorite.add",
        &serde_json::json!({ "path": path }),
        "succeeded",
        None,
    )
    .await?;

    Ok(Json(FileFavoriteResponse {
        favorite: FileFavoriteRecord {
            id,
            path,
            name,
            created_at,
        },
    }))
}

/// `DELETE /api/v1/files/favorites/{id}` — Removes a favorite entry.
pub async fn delete_favorite(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    AxumPath(favorite_id): AxumPath<Uuid>,
) -> Result<Json<DeleteFavoriteResponse>, ApiError> {
    principal.require(Permission::DispatchHostingJob)?;
    let result = sqlx::query("DELETE FROM file_favorites WHERE id = ?1")
        .bind(favorite_id.to_string())
        .execute(&state.db)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound("Favorite not found.".to_string()));
    }
    record_event(
        &state.db,
        &principal.username,
        None,
        "file.favorite.remove",
        &serde_json::json!({ "id": favorite_id.to_string() }),
        "succeeded",
        None,
    )
    .await?;
    Ok(Json(DeleteFavoriteResponse { deleted: true }))
}

fn default_root_path(roots: &FileRoots) -> Result<String, ApiError> {
    roots
        .display_roots()
        .into_iter()
        .next()
        .ok_or_else(|| ApiError::BadRequest("No file roots are configured.".to_string()))
}

async fn ensure_agent_online_and_enrolled(
    state: &AppState,
    target: &NodeTarget,
) -> Result<(), ApiError> {
    if target.status != "online" {
        return Err(ApiError::ApplicationUnavailable(format!(
            "Worker '{}' is currently '{}'; live file operations require an online Agent.",
            target.hostname, target.status
        )));
    }
    let has_cred: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM agent_credentials WHERE node_id = ?1 AND revoked_at IS NULL LIMIT 1",
    )
    .bind(target.id.to_string())
    .fetch_optional(&state.db)
    .await?;
    if has_cred.is_none() {
        return Err(ApiError::ApplicationUnavailable(format!(
            "Worker '{}' has no active RUAP enrollment; enroll the Agent before browsing files.",
            target.hostname
        )));
    }
    Ok(())
}

async fn run_agent_file_query<T: DeserializeOwned>(
    state: &AppState,
    target: &NodeTarget,
    actor: &str,
    op: TypedOperation,
    timeout_secs: i64,
) -> Result<T, ApiError> {
    op.validate()?;
    ensure_agent_online_and_enrolled(state, target).await?;

    let op_name = op.operation_name();
    let raw = op
        .params_value()
        .map_err(|e| ApiError::Internal(format!("serialize operation params: {e}")))?;
    let is_upload = op_name == "file.upload";
    let stored_params = if is_upload {
        serde_json::json!({ "ephemeral": true })
    } else {
        sanitize_json(&raw)
    };
    let stored_str = serde_json::to_string(&stored_params)
        .map_err(|e| ApiError::Internal(format!("encode operation params: {e}")))?;

    let mut rx = state.job_bus.subscribe();
    let idempotency_key = Uuid::new_v4().to_string();
    let (job, _created) = enqueue_idempotent_job(
        &state.db,
        &state.job_bus,
        EnqueueJobInput {
            node_id: target.id,
            idempotency_key: &idempotency_key,
            operation: op_name,
            sanitized_params_json: &stored_str,
            actor,
            timeout_secs,
        },
    )
    .await?;

    if is_upload {
        state.ephemeral_job_params.write().await.insert(
            (job.id, target.id),
            (raw, Utc::now() + chrono::Duration::minutes(5)),
        );
    }

    let deadline =
        tokio::time::Instant::now() + Duration::from_secs(timeout_secs.clamp(5, 30) as u64);
    loop {
        let row =
            sqlx::query("SELECT state, result_json, error_summary FROM jobs WHERE id = ?1 LIMIT 1")
                .bind(job.id.to_string())
                .fetch_optional(&state.db)
                .await?
                .ok_or_else(|| ApiError::Internal("queued agent file job disappeared".into()))?;
        let job_state: String = row.try_get("state")?;
        if job_state == "succeeded" {
            let result_json: Option<String> = row.try_get("result_json")?;
            let raw_json = result_json
                .ok_or_else(|| ApiError::Internal("agent job returned no payload".into()))?;
            let parsed = serde_json::from_str::<T>(&raw_json)
                .map_err(|e| ApiError::Internal(format!("invalid agent file payload: {e}")))?;
            return Ok(parsed);
        }
        if job_state == "failed" || job_state == "cancelled" {
            let summary: Option<String> = row.try_get("error_summary")?;
            return Err(map_agent_file_error(
                summary.as_deref().unwrap_or("agent file operation failed"),
            ));
        }

        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(ApiError::ApplicationUnavailable(format!(
                "Timed out waiting for Worker '{}' to respond to '{op_name}'.",
                target.hostname
            )));
        }

        match tokio::time::timeout(remaining.min(Duration::from_millis(500)), rx.recv()).await {
            Ok(Ok(ev)) if ev.job_id == job.id && ev.state.is_terminal() => continue,
            _ => continue,
        }
    }
}

fn map_agent_file_error(message: &str) -> ApiError {
    let lower = message.to_ascii_lowercase();
    if lower.contains("outside allowed roots") || lower.contains("forbidden traversal") {
        ApiError::from(FileError::DisallowedPath)
    } else if lower.contains("protected (read-only)") {
        ApiError::Forbidden(message.to_string())
    } else if lower.contains("not found:") {
        ApiError::NotFound(message.to_string())
    } else if lower.contains("conflict:") {
        ApiError::Conflict(message.to_string())
    } else {
        ApiError::BadRequest(message.to_string())
    }
}

async fn run_file_op(
    state: &AppState,
    actor: &str,
    node_id: Option<Uuid>,
    op: TypedOperation,
    timeout_secs: i64,
) -> Result<OperationResponse, ApiError> {
    let target = resolve_target_node(&state.db, node_id).await?;
    run_typed_operation_sync(state, &target, actor, op, timeout_secs).await
}
