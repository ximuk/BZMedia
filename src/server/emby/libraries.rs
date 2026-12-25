//! BZMedia 管理扩展：媒体库目录的增删改与持久化。
//! 仅管理员可调用；修改后同步重建内存索引，并回收已删除库的账号授权。

use crate::{
    config::LibraryKind,
    error::AppError,
    media::{library_id, MediaIndex},
    server::{auth::Auth, AppState},
    state::LibraryConfig,
};
use axum::{
    extract::{Path, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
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

fn ensure_admin(auth: &Auth) -> Result<(), AppError> {
    if auth.user.is_administrator {
        Ok(())
    } else {
        Err(AppError::Forbidden("只有管理员可以管理媒体库".to_owned()))
    }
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

/// 将用户填写的相对路径基于当前工作目录展开，并规范化 `.` / `..`。
fn resolve_path(input: &str) -> Result<PathBuf, AppError> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err(AppError::BadRequest("媒体库目录不能为空".to_owned()));
    }
    let candidate = FsPath::new(raw);
    let absolute = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| AppError::Internal(format!("无法获取当前目录: {e}")))?
            .join(candidate)
    };
    let mut result = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::ParentDir => {
                result.pop();
            }
            Component::CurDir => {}
            other => result.push(other.as_os_str()),
        }
    }
    Ok(result)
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
        let resolved = resolve_path(&raw)?;
        if !paths.contains(&resolved) {
            paths.push(resolved);
        }
    }
    if paths.is_empty() {
        return Err(AppError::BadRequest("媒体库目录不能为空".to_owned()));
    }
    Ok((name, kind, paths))
}

fn library_json(lib: &LibraryConfig) -> Value {
    let id = library_id(lib);
    json!({
        "Id": id,
        "Name": lib.name,
        "Kind": lib.kind,
        "CollectionType": lib.kind.collection_type(),
        "Path": lib.path,
        "Paths": lib.paths,
    })
}

fn refresh_index(state: &Arc<AppState>) -> Result<usize, AppError> {
    let libraries = state.runtime.libraries().map_err(AppError::Internal)?;
    let new_index = MediaIndex::scan(&state.config, &libraries);
    let total = new_index.all_items().count();
    let mut guard = state
        .index
        .write()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    *guard = new_index;
    Ok(total)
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

/// 列出全部已配置媒体库（仅管理员；界面编辑需要目录路径）。
pub async fn list(auth: Auth, State(state): State<Arc<AppState>>) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    response(&state, 0)
}

/// 新增媒体库目录并立即扫描。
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

/// 编辑媒体库名称、类型或目录并立即重建索引。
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

/// 删除媒体库配置，同步移除索引与账号授权。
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
