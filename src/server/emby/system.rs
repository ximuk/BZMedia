use crate::{
    error::AppError,
    media::MediaIndex,
    server::{auth::Auth, emby::dto, AppState},
};
use axum::{extract::State, Json};
use serde_json::{json, Value};
use std::sync::Arc;

pub async fn info_public(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(system_info(&state, false, None))
}

pub async fn info(auth: Auth, State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(system_info(&state, true, Some(&auth)))
}

fn system_info(state: &Arc<AppState>, full: bool, auth: Option<&Auth>) -> Value {
    let cfg = &state.config;
    let address = if cfg.server.host == "0.0.0.0" {
        format!("http://127.0.0.1:{}", cfg.server.port)
    } else {
        format!("http://{}:{}", cfg.server.host, cfg.server.port)
    };
    let mut value = json!({
        "Id": dto::server_id(),
        "ServerName": "BZMedia",
        "ProductName": "BZMedia",
        "Version": "0.1.0.0",
        "LocalAddress": address,
        "WANAddress": "",
        "OperatingSystem": std::env::consts::OS,
        "HasPendingRestart": false,
        "IsShuttingDown": false,
        "WebSocketConnectionCount": 0,
    });
    if full {
        let auth = auth.expect("full system info requires auth");
        let index = state.index.read();
        let item_count = index
            .as_ref()
            .map(|i| {
                i.all_items()
                    .filter(|item| auth.can_see_library(&item.item.library_id))
                    .count()
            })
            .unwrap_or(0);
        value["SystemInfo"] = json!({
            "ItemCount": item_count,
            "MaxScanHistory": cfg.server.max_scan_history,
            "MaxPlaybackHistory": cfg.server.max_playback_history,
        });
    }
    value
}

/// BZMedia 扩展端点：重建当前账号可见媒体库的内存索引并记录扫描任务历史。
pub async fn scan(auth: Auth, State(state): State<Arc<AppState>>) -> Result<Json<Value>, AppError> {
    let allowed = &auth.user.library_ids;
    let (task_id, started_at) = state.runtime.begin_scan(auth.user_id(), allowed.len());
    let new_index = MediaIndex::scan(
        &state.config,
        &state.runtime.libraries().map_err(AppError::Internal)?,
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
    let result = {
        let mut guard = state
            .index
            .write()
            .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
        *guard = new_index;
        state.runtime.finish_scan(crate::state::ScanTask {
            id: task_id,
            user_id: auth.user_id().to_owned(),
            started_at,
            finished_at: started_at,
            items: count,
            libraries,
            ok: true,
            message: "扫描完成".to_owned(),
        })
    };
    match result {
        Ok(task) => Ok(Json(json!({
            "ok": true,
            "items": count,
            "task": task,
        }))),
        Err(err) => Err(AppError::Internal(err)),
    }
}

/// BZMedia 管理扩展：查询当前账号的扫描任务历史（按时间倒序）。
pub async fn scan_history(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    let limit = state.config.server.max_scan_history;
    let scans = state
        .runtime
        .scans(auth.user_id(), limit)
        .map_err(AppError::Internal)?;
    Ok(Json(
        json!({ "Items": scans, "TotalRecordCount": scans.len() }),
    ))
}

/// BZMedia 管理扩展：查询当前账号的播放记录。
pub async fn playback_history(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    axum::extract::Query(query): axum::extract::Query<PlaybackQuery>,
) -> Result<Json<Value>, AppError> {
    if let Some(user_id) = query.user_id.as_deref() {
        if user_id != auth.user_id() {
            return Err(AppError::Forbidden("不能查询其他账号的播放记录".to_owned()));
        }
    }
    let start = query.start_index.unwrap_or(0);
    let limit = query.limit.unwrap_or(50).min(500);
    let (items, total) = state
        .runtime
        .playbacks(
            auth.user_id(),
            query.item_id.as_deref(),
            query.action.as_deref(),
            start,
            limit,
        )
        .map_err(AppError::Internal)?;
    Ok(Json(json!({
        "Items": items,
        "TotalRecordCount": total,
        "StartingIndex": start,
    })))
}

#[derive(Debug, Default, serde::Deserialize)]
pub struct PlaybackQuery {
    #[serde(rename = "UserId")]
    pub user_id: Option<String>,
    #[serde(rename = "ItemId")]
    pub item_id: Option<String>,
    #[serde(rename = "Action")]
    pub action: Option<String>,
    #[serde(rename = "StartIndex")]
    pub start_index: Option<usize>,
    #[serde(rename = "Limit")]
    pub limit: Option<usize>,
}
