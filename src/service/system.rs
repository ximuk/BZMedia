//! 系统信息、仪表盘、运行资源与活动动态。

use crate::{
    error::AppError,
    server::AppState,
    service::{
        access::{ensure_admin, Auth},
        catalog,
    },
    state::{PlaybackRecord, ScanTask},
};
use serde_json::{json, Value};
use std::{
    sync::{Arc, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

static STARTED_AT_MS: OnceLock<u64> = OnceLock::new();

pub fn now_ms() -> u64 {
    crate::state::now_ms()
}

pub fn now_uptime_ms() -> u64 {
    now_ms().saturating_sub(started_at_ms())
}

pub fn started_at_ms() -> u64 {
    *STARTED_AT_MS.get_or_init(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    })
}

pub fn info(state: &Arc<AppState>, full: bool, auth: Option<&Auth>) -> Value {
    let cfg = &state.config;
    let address = if cfg.server.host == "0.0.0.0" {
        format!("http://127.0.0.1:{}", cfg.server.port)
    } else {
        format!("http://{}:{}", cfg.server.host, cfg.server.port)
    };
    let mut value = json!({
        "Id": catalog::server_id(),
        "ServerName": "BZMedia",
        "ProductName": "BZMedia",
        "Version": env!("CARGO_PKG_VERSION"),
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

fn activity(scans: &[ScanTask], playbacks: &[PlaybackRecord]) -> Vec<Value> {
    let mut items: Vec<(u64, Value)> = Vec::new();
    for s in scans.iter().take(10) {
        let at = s.finished_at;
        items.push((
            at,
            json!({
                "kind": "scan",
                "at": at,
                "ok": s.ok,
                "text": format!("扫描完成 · {} 个媒体条目", s.items),
            }),
        ));
    }
    for p in playbacks.iter().take(10) {
        let action = match p.action.as_str() {
            "started" => "开始播放",
            "progress" => "播放进度",
            _ => "停止播放",
        };
        items.push((
            p.at,
            json!({
                "kind": "playback",
                "at": p.at,
                "text": format!("{action} · {}", p.item_name),
            }),
        ));
    }
    items.sort_by_key(|a| std::cmp::Reverse(a.0));
    items.truncate(12);
    items.into_iter().map(|(_, v)| v).collect()
}

pub fn dashboard(auth: &Auth, state: &Arc<AppState>) -> Result<Value, AppError> {
    ensure_admin(auth)?;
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
    Ok(json!({
        "server": {
            "name": "BZMedia",
            "version": env!("CARGO_PKG_VERSION"),
            "online": true,
            "uptime_ms": now_ms().saturating_sub(started_at_ms()),
            "address": format!("http://{}:{}", state.config.server.host, state.config.server.port),
        },
        "stats": {
            "libraries": allowed.len(),
            "movies": movies,
            "episodes": items - movies,
            "items": items,
            "users": users.len(),
            "max_scan_history": state.config.server.max_scan_history,
            "max_playback_history": state.config.server.max_playback_history,
        },
        "health": { "ok": true, "item_count": items },
        "resources": crate::metrics::json_value(),
        "now_playing": playbacks.iter().take(5).collect::<Vec<_>>(),
        "activity": activity(&scans, &playbacks),
    }))
}
