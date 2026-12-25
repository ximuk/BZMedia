//! BZMedia 管理端扩展：只读服务器目录浏览与管理仪表盘统计。
//! 仅管理员可调用；目录列举不暴露符号链接目标，不执行任何写操作。

use crate::{
    error::AppError,
    server::{auth::Auth, AppState},
    state::{now_ms, PlaybackRecord, ScanTask},
};
use axum::{
    extract::{Query, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

static STARTED_AT_MS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();

fn started_at_ms() -> u64 {
    *STARTED_AT_MS.get_or_init(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    })
}

fn ensure_admin(auth: &Auth) -> Result<(), AppError> {
    if auth.user.is_administrator {
        Ok(())
    } else {
        Err(AppError::Forbidden(
            "只有管理员可以浏览服务器目录与查看管理仪表盘".to_owned(),
        ))
    }
}

fn resolve_dir(input: &str) -> Result<PathBuf, AppError> {
    let raw = input.trim();
    let candidate = if raw.is_empty() {
        std::env::current_dir().map_err(|e| AppError::Internal(format!("无法获取当前目录: {e}")))?
    } else {
        let p = Path::new(raw);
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
            std::path::Component::ParentDir => {
                normalized.pop();
            }
            std::path::Component::CurDir => {}
            other => normalized.push(other.as_os_str()),
        }
    }
    if !normalized.is_dir() {
        return Err(AppError::BadRequest("目录不存在或不是文件夹".to_owned()));
    }
    Ok(normalized)
}

#[derive(Debug, Deserialize)]
pub struct DirectoryQuery {
    #[serde(default)]
    pub path: Option<String>,
}

/// 只读列举服务器上的目录与子文件夹。
pub async fn directory_browse(
    auth: Auth,
    Query(query): Query<DirectoryQuery>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let dir = resolve_dir(query.path.as_deref().unwrap_or(""))?;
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

fn activity(scans: &[ScanTask], playbacks: &[PlaybackRecord]) -> Vec<Value> {
    let mut items: Vec<(u64, Value)> = Vec::new();
    for s in scans.iter().take(10) {
        let at = s.finished_at;
        items.push((at, json!({ "kind": "scan", "at": at, "ok": s.ok, "text": format!("扫描完成 · {} 个媒体条目", s.items) })));
    }
    for p in playbacks.iter().take(10) {
        let action = match p.action.as_str() {
            "started" => "开始播放",
            "progress" => "播放进度",
            _ => "停止播放",
        };
        items.push((p.at, json!({ "kind": "playback", "at": p.at, "text": format!("{action} · {}", p.item_name) })));
    }
    items.sort_by_key(|a| std::cmp::Reverse(a.0));
    items.truncate(12);
    items.into_iter().map(|(_, v)| v).collect()
}

/// 管理员仪表盘：服务状态、可见统计、最近播放与活跃状况。
pub async fn dashboard(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let allowed = &auth.user.library_ids;
    let guard = state
        .index
        .read()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    let index = &*guard;
    let items = index
        .all_items()
        .filter(|item| auth.can_see_library(&item.item.library_id))
        .count();
    let movies = index
        .all_items()
        .filter(|item| {
            auth.can_see_library(&item.item.library_id)
                && item.item.kind == crate::media::model::ItemKind::Movie
        })
        .count();
    let episodes = items - movies;
    drop(guard);
    let scans = state
        .runtime
        .scans(auth.user_id(), state.config.server.max_scan_history)
        .map_err(AppError::Internal)?;
    let playbacks = state
        .runtime
        .playbacks(auth.user_id(), None, None, 0, 10)
        .map_err(AppError::Internal)?
        .0;
    let users = state.runtime.users().map_err(AppError::Internal)?;
    let now = now_ms();
    let uptime_ms = now.saturating_sub(started_at_ms());
    Ok(Json(json!({
        "server": {
            "name": "BZMedia",
            "version": env!("CARGO_PKG_VERSION"),
            "online": true,
            "uptime_ms": uptime_ms,
            "address": format!("http://{}:{}", state.config.server.host, state.config.server.port),
        },
        "stats": {
            "libraries": allowed.len(),
            "movies": movies,
            "episodes": episodes,
            "items": items,
            "users": users.len(),
            "max_scan_history": state.config.server.max_scan_history,
            "max_playback_history": state.config.server.max_playback_history,
        },
        "health": { "ok": true, "item_count": items },
        "resources": crate::metrics::json_value(),
        "now_playing": playbacks.iter().take(5).collect::<Vec<_>>(),
        "activity": activity(&scans, &playbacks),
    })))
}
