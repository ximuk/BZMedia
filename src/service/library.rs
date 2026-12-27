//! 媒体库目录管理、服务器目录浏览与扫描任务执行。

use crate::{
    config::{normalize_library, validate_library, LibraryKind},
    error::AppError,
    media::{library_id, MediaIndex},
    metadata::MetadataService,
    server::AppState,
    service::access::{ensure_admin, Auth},
    state::{LibraryConfig, ScanTask},
};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Component, Path as FsPath, PathBuf},
    sync::Arc,
};

#[derive(Debug, Deserialize)]
pub struct LibraryBody {
    #[serde(alias = "name", default)]
    pub name: Option<String>,
    #[serde(alias = "kind", default)]
    pub kind: Option<String>,
    #[serde(alias = "path", default)]
    pub path: Option<String>,
    #[serde(alias = "paths", default)]
    pub paths: Option<Vec<String>>,
}

fn parse_kind(kind: Option<&str>) -> Result<LibraryKind, AppError> {
    match kind.unwrap_or("movie").trim().to_ascii_lowercase().as_str() {
        "movie" | "movies" => Ok(LibraryKind::Movie),
        "tv" | "tvshows" | "show" => Ok(LibraryKind::Tv),
        "mixed" | "movies_and_tv" => Ok(LibraryKind::Mixed),
        "homevideo" | "homevideos" | "home_video" => Ok(LibraryKind::HomeVideo),
        _ => Err(AppError::BadRequest(
            "媒体库类型必须为 movie、tv、mixed 或 homevideo".to_owned(),
        )),
    }
}

pub fn resolve_dir(input: &str) -> Result<PathBuf, AppError> {
    let raw = input.trim();
    let candidate = if raw.is_empty() {
        std::env::current_dir().map_err(|e| AppError::Internal(format!("无法获取当前目录: {e}")))?
    } else {
        let p = FsPath::new(raw);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir()
                .map_err(|e| AppError::Internal(format!("无法获取当前目录: {e}")))?
                .join(p)
        }
    };
    let mut normalized = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::ParentDir => {
                normalized.pop();
            }
            Component::CurDir => {}
            other => normalized.push(other.as_os_str()),
        }
    }
    Ok(normalized)
}

fn parse_body(body: LibraryBody) -> Result<(String, LibraryKind, Vec<PathBuf>), AppError> {
    let name = body
        .name
        .ok_or_else(|| AppError::BadRequest("媒体库名称不能为空".to_owned()))?;
    let name = name.trim().to_owned();
    if name.is_empty() {
        return Err(AppError::BadRequest("媒体库名称不能为空".to_owned()));
    }
    let kind = parse_kind(body.kind.as_deref())?;
    let mut raw_paths = body.paths.unwrap_or_default();
    if let Some(path) = body.path {
        raw_paths.insert(0, path);
    }
    let mut paths = Vec::new();
    for raw in raw_paths {
        let resolved = resolve_dir(&raw)?;
        if !paths.contains(&resolved) {
            paths.push(resolved);
        }
    }
    if paths.is_empty() {
        return Err(AppError::BadRequest("媒体库目录不能为空".to_owned()));
    }
    for path in &paths {
        if !path.is_dir() {
            return Err(AppError::BadRequest(format!(
                "媒体库目录不存在或不是目录: {}",
                path.display()
            )));
        }
    }
    Ok((name, kind, paths))
}

fn library_json(lib: &LibraryConfig) -> Value {
    json!({
        "Id": library_id(lib),
        "Name": lib.name,
        "Kind": lib.kind,
        "CollectionType": lib.kind.collection_type(),
        "Path": lib.path,
        "Paths": lib.paths,
    })
}

pub fn refresh_index(state: &Arc<AppState>) -> Result<usize, AppError> {
    refresh_index_with(state, false).map(|(total, _)| total)
}

/// 重建索引并按当前配置刮削元数据，返回（条目总数，命中元数据的条目数）。
pub fn refresh_index_with(state: &Arc<AppState>, force: bool) -> Result<(usize, usize), AppError> {
    let libraries = state.runtime.libraries().map_err(AppError::Internal)?;
    let config = state.scan_config();
    let metadata = MetadataService::from_config(&config);
    let new_index = MediaIndex::scan_with(&config, &libraries, &metadata, force);
    let total = new_index.all_items().count();
    let metadata_items = new_index
        .all_items()
        .filter(|indexed| indexed.item.metadata_source.is_some())
        .count();
    let mut guard = state
        .index
        .write()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    *guard = new_index;
    Ok((total, metadata_items))
}

fn response(state: &Arc<AppState>, total: usize) -> Result<Json<Value>, AppError> {
    let libraries = state.runtime.libraries().map_err(AppError::Internal)?;
    let items: Vec<Value> = libraries.iter().map(library_json).collect();
    Ok(Json(json!({
        "ok": true,
        "Items": items,
        "TotalRecordCount": items.len(),
        "IndexedItems": total,
    })))
}

pub async fn list(auth: Auth, State(state): State<Arc<AppState>>) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    response(&state, 0)
}

pub async fn create(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<LibraryBody>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let (name, kind, paths) = parse_body(body)?;
    state
        .runtime
        .add_library(LibraryConfig {
            name,
            kind,
            path: paths[0].clone(),
            paths,
        })
        .map_err(AppError::BadRequest)?;
    let total = refresh_index(&state)?;
    response(&state, total)
}

pub async fn update(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<LibraryBody>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let (name, kind, paths) = parse_body(body)?;
    state
        .runtime
        .update_library(&id, &name, kind, &paths)
        .map_err(AppError::BadRequest)?;
    let total = refresh_index(&state)?;
    response(&state, total)
}

pub async fn delete(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    state
        .runtime
        .delete_library(&id)
        .map_err(AppError::BadRequest)?;
    let total = refresh_index(&state)?;
    response(&state, total)
}

/// 只读列举服务器子目录；跳过点开头目录，不暴露符号链接目标。
pub async fn browse(
    auth: Auth,
    Query(query): Query<DirectoryQuery>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let dir = resolve_dir(query.path.as_deref().unwrap_or(""))?;
    if !dir.is_dir() {
        return Err(AppError::BadRequest("目录不存在或不是文件夹".to_owned()));
    }
    let mut entries = Vec::new();
    for entry in
        fs::read_dir(&dir).map_err(|e| AppError::BadRequest(format!("无法读取目录: {e}")))?
    {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = entry.path();
        let meta = match entry.file_type() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if !meta.is_dir() {
            continue;
        }
        let name = match entry.file_name().into_string() {
            Ok(n) => n,
            Err(_) => continue,
        };
        if name.starts_with('.') {
            continue;
        }
        entries.push(json!({ "name": name, "path": path.to_string_lossy() }));
    }
    entries.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let parent = dir.parent().map(|p| p.to_string_lossy().into_owned());
    Ok(Json(json!({
        "path": dir.to_string_lossy(),
        "parent": parent,
        "directories": entries,
    })))
}

#[derive(Debug, Deserialize)]
pub struct DirectoryQuery {
    #[serde(default)]
    pub path: Option<String>,
}

/// 立即重建内存索引并记录当前账号的扫描任务。
pub fn perform_scan(auth: &Auth, state: &Arc<AppState>) -> Result<Value, AppError> {
    let allowed = &auth.user.library_ids;
    let (task_id, started_at) = state.runtime.begin_scan(auth.user_id(), allowed.len());
    let config = state.scan_config();
    let metadata = MetadataService::from_config(&config);
    let new_index = MediaIndex::scan_with(
        &config,
        &state.runtime.libraries().map_err(AppError::Internal)?,
        &metadata,
        false,
    );
    let count = new_index
        .all_items()
        .filter(|item| auth.can_see_library(&item.item.library_id))
        .count();
    let libraries = new_index
        .library_info()
        .into_iter()
        .filter(|info| allowed.iter().any(|id| id == &info.id))
        .count();
    {
        let mut guard = state
            .index
            .write()
            .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
        *guard = new_index;
    }
    let task = state
        .runtime
        .finish_scan(ScanTask {
            id: task_id,
            user_id: auth.user_id().to_owned(),
            started_at,
            finished_at: started_at,
            items: count,
            libraries,
            ok: true,
            message: "扫描完成".to_owned(),
        })
        .map_err(AppError::Internal)?;
    Ok(json!({ "ok": true, "items": count, "task": task }))
}

/// 兼容旧配置字段的校验接口，供启动阶段复用。
#[allow(dead_code)]
pub fn validate_existing(lib: &mut LibraryConfig) -> Result<(), String> {
    normalize_library(lib)?;
    validate_library(lib)
}
