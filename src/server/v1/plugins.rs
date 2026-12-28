//! 插件管理 REST 接口（管理员鉴权，camelCase）。

use crate::{
    error::AppError,
    plugin::{manifest::is_valid_id, store::plugin_dir, store::StoreConfig},
    server::AppState,
    service::access::{ensure_admin, Auth},
};
use axum::{
    extract::{Path, Query, State},
    http::{header::CONTENT_TYPE, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(Debug, Default, Deserialize)]
pub struct PluginQuery {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub page: Option<usize>,
    #[serde(default, alias = "pageSize")]
    pub page_size: Option<usize>,
}

pub async fn list(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Query(query): Query<PluginQuery>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(48).clamp(1, 200);
    Ok(Json(state.host.list_plugins(
        query.q.as_deref(),
        page,
        page_size,
    )))
}

pub async fn installed(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    Ok(Json(state.host.installed_plugins()))
}

pub async fn notification_providers(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    Ok(Json(state.host.notification_providers()))
}

pub async fn get_store(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let cfg = state.runtime.store_config();
    Ok(Json(json!({ "url": cfg.url, "enabled": cfg.enabled })))
}

#[derive(Debug, Default, Deserialize)]
pub struct StoreBody {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

pub async fn put_store(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<StoreBody>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let mut cfg = state.runtime.store_config();
    if let Some(url) = body.url {
        let url = url.trim().to_owned();
        if !url.is_empty() && !url.starts_with("http://") && !url.starts_with("https://") {
            return Err(AppError::BadRequest(
                "商店地址必须为 http(s) URL 或本地文件路径".to_owned(),
            ));
        }
        cfg.url = url;
    }
    if let Some(enabled) = body.enabled {
        cfg.enabled = enabled;
    }
    if cfg.enabled && cfg.url.is_empty() {
        return Err(AppError::BadRequest(
            "启用商店前必须配置 index.json 地址".to_owned(),
        ));
    }
    state
        .runtime
        .save_store_config(cfg.clone())
        .map_err(AppError::BadRequest)?;
    state
        .runtime
        .audit("plugin", format!("更新插件商店来源：{}", cfg.url), true);
    Ok(Json(json!({ "url": cfg.url, "enabled": cfg.enabled })))
}

#[derive(Debug, Default, Deserialize)]
pub struct InstallBody {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
}

pub async fn install(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<InstallBody>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let plugin = state
        .host
        .install(
            body.path.as_deref(),
            body.id.as_deref(),
            body.url.as_deref(),
            body.sha256.as_deref(),
        )
        .await
        .map_err(AppError::BadRequest)?;
    Ok(Json(json!({ "plugin": plugin })))
}

pub async fn uninstall(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    state
        .host
        .uninstall(&id)
        .await
        .map_err(AppError::BadRequest)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Debug, Default, Deserialize)]
pub struct EnabledBody {
    #[serde(default)]
    pub enabled: bool,
}

pub async fn set_enabled(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<EnabledBody>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    state
        .host
        .set_enabled(&id, body.enabled)
        .await
        .map_err(AppError::BadRequest)?;
    let plugin = state
        .host
        .plugin_dto_by_id(&id)
        .ok_or_else(|| AppError::NotFound("插件不存在".to_owned()))?;
    Ok(Json(json!({ "plugin": plugin })))
}

#[derive(Debug, Default, Deserialize)]
pub struct ConfigBody {
    #[serde(default)]
    pub config: serde_json::Map<String, Value>,
}

pub async fn set_config(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<ConfigBody>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    state
        .host
        .set_config(&id, body.config)
        .map_err(AppError::BadRequest)?;
    let plugin = state
        .host
        .plugin_dto_by_id(&id)
        .ok_or_else(|| AppError::NotFound("插件不存在".to_owned()))?;
    Ok(Json(json!({ "plugin": plugin })))
}

#[derive(Debug, Default, Deserialize)]
pub struct LogsQuery {
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn logs(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(query): Query<LogsQuery>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let limit = query.limit.unwrap_or(100).clamp(1, 200);
    let (lines, total) = state.host.logs(&id, limit);
    Ok(Json(json!({ "lines": lines, "total": total })))
}

pub async fn check_health(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let (ok, message, latency_ms) = state
        .host
        .check_health(&id)
        .await
        .map_err(AppError::BadRequest)?;
    Ok(Json(
        json!({ "ok": ok, "message": message, "latencyMs": latency_ms }),
    ))
}

pub async fn check_updates(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    Ok(Json(state.host.check_updates()))
}

/// 返回已安装插件的可选图标（assets/icon.png），供 PluginDto.iconUrl 使用。
pub async fn icon(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Response, AppError> {
    ensure_admin(&auth)?;
    if !is_valid_id(&id) {
        return Err(AppError::BadRequest("插件 id 不合法".to_owned()));
    }
    let path = plugin_dir(&state.config.server.data_dir, &id).join("assets/icon.png");
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|_| AppError::NotFound("插件图标不存在".to_owned()))?;
    Ok((StatusCode::OK, [(CONTENT_TYPE, "image/png")], bytes).into_response())
}

/// 仅用于测试 StoreConfig 反序列化兼容性。
#[allow(dead_code)]
fn _store_default() -> StoreConfig {
    StoreConfig::default()
}
