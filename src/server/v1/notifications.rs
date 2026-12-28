//! 通知目标与投递记录 REST 接口（管理员鉴权，camelCase）。

use crate::{
    error::AppError,
    plugin::{
        builtin::BUILTIN_WEBHOOK,
        manifest::{is_valid_event, EVENTS},
        state::{DeliveryRecord, NotificationDestination},
    },
    server::AppState,
    service::access::{ensure_admin, Auth},
};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

const MAX_PAGE_SIZE: usize = 200;

#[derive(Debug, Default, Deserialize)]
pub struct DestinationBody {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub secret: Option<String>,
    #[serde(default)]
    pub events: Option<Vec<String>>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

fn validate_url(url: Option<&str>) -> Result<Option<String>, AppError> {
    match url.map(str::trim).filter(|s| !s.is_empty()) {
        Some(url) => {
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return Err(AppError::BadRequest(
                    "通知地址必须为 http(s) URL".to_owned(),
                ));
            }
            Ok(Some(url.to_owned()))
        }
        None => Ok(None),
    }
}

fn validate_events(events: &[String]) -> Result<Vec<String>, AppError> {
    let mut cleaned = Vec::new();
    for event in events {
        let event = event.trim().to_owned();
        if event != "*" && !is_valid_event(&event) {
            return Err(AppError::BadRequest(format!(
                "不支持的通知事件：{event}；可选：{}",
                EVENTS.join(", ")
            )));
        }
        if !cleaned.contains(&event) {
            cleaned.push(event);
        }
    }
    Ok(cleaned)
}

fn validate_provider(state: &Arc<AppState>, provider: &str) -> Result<(), AppError> {
    if provider == BUILTIN_WEBHOOK {
        return Ok(());
    }
    let providers = state.host.notification_providers();
    let found = providers
        .get("items")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items
                .iter()
                .any(|item| item.get("id").and_then(Value::as_str) == Some(provider))
        });
    if found {
        Ok(())
    } else {
        Err(AppError::BadRequest(format!(
            "通知提供器不存在：{provider}"
        )))
    }
}

pub async fn list_destinations(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let items = state.runtime.notification_state().destinations;
    let total = items.len();
    Ok(Json(json!({ "items": items, "total": total })))
}

pub async fn create_destination(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<DestinationBody>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let name = body.name.unwrap_or_default().trim().to_owned();
    if name.is_empty() {
        return Err(AppError::BadRequest("通知目标名称不能为空".to_owned()));
    }
    let provider = body.provider.unwrap_or_else(|| BUILTIN_WEBHOOK.to_owned());
    validate_provider(&state, &provider)?;
    let url = validate_url(body.url.as_deref())?;
    if provider == BUILTIN_WEBHOOK && url.is_none() {
        return Err(AppError::BadRequest("内置 Webhook 必须填写 url".to_owned()));
    }
    let events = body.events.unwrap_or_default();
    if events.is_empty() {
        return Err(AppError::BadRequest("请至少选择一个通知事件".to_owned()));
    }
    let events = validate_events(&events)?;
    let destination = NotificationDestination {
        id: crate::id::stable_guid(&format!("dest:{}:{}", name, crate::state::now_ms())),
        name,
        provider,
        url,
        secret: body
            .secret
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty()),
        events,
        enabled: body.enabled.unwrap_or(true),
        created_at: crate::plugin::host::iso_now(),
        last_status: None,
    };
    let mut notifications = state.runtime.notification_state();
    notifications.destinations.push(destination.clone());
    state
        .runtime
        .save_destinations(notifications.destinations)
        .map_err(AppError::BadRequest)?;
    state.runtime.audit(
        "notification",
        format!("创建通知目标：{}", destination.name),
        true,
    );
    Ok(Json(json!({ "destination": destination })))
}

pub async fn update_destination(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<DestinationBody>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let mut notifications = state.runtime.notification_state();
    let pos = notifications
        .destinations
        .iter()
        .position(|d| d.id == id)
        .ok_or_else(|| AppError::NotFound("通知目标不存在".to_owned()))?;
    if let Some(name) = body.name {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return Err(AppError::BadRequest("通知目标名称不能为空".to_owned()));
        }
        notifications.destinations[pos].name = name;
    }
    if let Some(provider) = body.provider {
        validate_provider(&state, &provider)?;
        notifications.destinations[pos].provider = provider;
    }
    if let Some(url) = body.url {
        notifications.destinations[pos].url = validate_url(Some(&url))?;
    }
    if notifications.destinations[pos].provider == BUILTIN_WEBHOOK
        && notifications.destinations[pos].url.is_none()
    {
        return Err(AppError::BadRequest("内置 Webhook 必须填写 url".to_owned()));
    }
    if let Some(secret) = body.secret {
        notifications.destinations[pos].secret =
            Some(secret.trim().to_owned()).filter(|s| !s.is_empty());
    }
    if let Some(events) = body.events {
        if events.is_empty() {
            return Err(AppError::BadRequest("请至少选择一个通知事件".to_owned()));
        }
        notifications.destinations[pos].events = validate_events(&events)?;
    }
    if let Some(enabled) = body.enabled {
        notifications.destinations[pos].enabled = enabled;
    }
    let updated = notifications.destinations[pos].clone();
    state
        .runtime
        .save_destinations(notifications.destinations)
        .map_err(AppError::BadRequest)?;
    state.runtime.audit(
        "notification",
        format!("更新通知目标：{}", updated.name),
        true,
    );
    Ok(Json(json!({ "destination": updated })))
}

pub async fn delete_destination(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let mut notifications = state.runtime.notification_state();
    let len = notifications.destinations.len();
    notifications.destinations.retain(|d| d.id != id);
    if notifications.destinations.len() == len {
        return Err(AppError::NotFound("通知目标不存在".to_owned()));
    }
    state
        .runtime
        .save_destinations(notifications.destinations)
        .map_err(AppError::BadRequest)?;
    state
        .runtime
        .audit("notification", format!("删除通知目标：{id}"), true);
    Ok(Json(json!({ "ok": true })))
}

pub async fn test_destination(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let (ok, message, delivery) = state
        .host
        .test_destination(&id)
        .await
        .map_err(|_| AppError::NotFound("通知目标不存在".to_owned()))?;
    Ok(Json(
        json!({ "ok": ok, "message": message, "delivery": delivery }),
    ))
}

pub async fn rotate_secret(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let mut notifications = state.runtime.notification_state();
    let destination = notifications
        .destinations
        .iter_mut()
        .find(|d| d.id == id)
        .ok_or_else(|| AppError::NotFound("通知目标不存在".to_owned()))?;
    let secret = crate::id::stable_guid(&format!(
        "secret:{}:{}:{}",
        id,
        destination.name,
        crate::state::now_ms()
    ))
    .replace('-', "");
    destination.secret = Some(secret.clone());
    let name = destination.name.clone();
    state
        .runtime
        .save_destinations(notifications.destinations)
        .map_err(AppError::BadRequest)?;
    state
        .runtime
        .audit("notification", format!("轮换通知目标密钥：{name}"), true);
    Ok(Json(json!({ "secret": secret })))
}

#[derive(Debug, Default, Deserialize)]
pub struct DeliveryQuery {
    #[serde(default)]
    pub page: Option<usize>,
    #[serde(default, alias = "pageSize")]
    pub page_size: Option<usize>,
}

pub async fn list_deliveries(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Query(query): Query<DeliveryQuery>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(48).clamp(1, MAX_PAGE_SIZE);
    let items = state.runtime.notification_state().deliveries;
    let total = items.len();
    let start = (page - 1) * page_size;
    let paged: Vec<DeliveryRecord> = items.into_iter().skip(start).take(page_size).collect();
    Ok(Json(json!({
        "items": paged,
        "total": total,
        "page": page,
        "pageSize": page_size,
    })))
}

pub async fn retry_delivery(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let delivery = state
        .host
        .retry_delivery(&id)
        .await
        .map_err(AppError::BadRequest)?;
    Ok(Json(json!({ "delivery": delivery })))
}
