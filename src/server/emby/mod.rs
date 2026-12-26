//! Emby 兼容适配层：/ 与 /emby 双挂载，只做参数解析与 DTO 映射。
//! 业务逻辑统一由 service 层提供；与 /api/v1 共享同一事实来源。

use crate::{
    error::AppError,
    server::{v1, AppState},
    service::{
        access::{parse_client_header, Auth},
        catalog as domain, library as libsvc, playback, system,
    },
    state::ActivityEvent,
};
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::Response,
    routing::{get, post, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(Debug, Default, Deserialize)]
pub struct AuthenticateBody {
    #[serde(alias = "Username", default)]
    pub username: Option<String>,
    #[serde(alias = "Pw", alias = "Password", default)]
    pub pw: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct UserBody {
    #[serde(alias = "Name", alias = "Username", default)]
    pub name: Option<String>,
    #[serde(alias = "Pw", alias = "Password", default)]
    pub pw: Option<String>,
    #[serde(alias = "IsAdministrator", default)]
    pub is_administrator: Option<bool>,
    #[serde(alias = "IsDisabled", default)]
    pub is_disabled: Option<bool>,
    #[serde(alias = "LibraryIds", default)]
    pub library_ids: Option<Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ItemsQuery {
    #[serde(rename = "ParentId", default)]
    pub parent_id: Option<String>,
    #[serde(rename = "SearchTerm", default)]
    pub search_term: Option<String>,
    #[serde(rename = "IncludeItemTypes", default)]
    pub include_item_types: Option<String>,
    #[serde(rename = "SortBy", default)]
    pub sort_by: Option<String>,
    #[serde(rename = "StartIndex", default)]
    pub start_index: Option<usize>,
    #[serde(rename = "Limit", default)]
    pub limit: Option<usize>,
}

fn check_library_ids(auth: &Auth, ids: &[String]) -> Result<Vec<String>, AppError> {
    let mut result = Vec::new();
    for id in ids {
        if !auth.can_see_library(id) {
            return Err(AppError::Forbidden(
                "不能分配未授权给自己的媒体库".to_owned(),
            ));
        }
        if !result.contains(id) {
            result.push(id.clone());
        }
    }
    Ok(result)
}

async fn info_public(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(system::info(&state, false, None))
}

async fn info(auth: Auth, State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(system::info(&state, true, Some(&auth)))
}

async fn scan(auth: Auth, State(state): State<Arc<AppState>>) -> Result<Json<Value>, AppError> {
    let result = libsvc::perform_scan(&auth, &state)?;
    let _ = state.runtime.push_event(ActivityEvent {
        id: crate::id::stable_guid(&format!("event:compat-scan:{}", crate::state::now_ms())),
        kind: "scan".to_owned(),
        at: crate::state::now_ms(),
        user_id: auth.user_id().to_owned(),
        user_name: auth.user.name.clone(),
        item_id: None,
        item_name: None,
        ok: true,
        message: format!(
            "扫描完成 · {} 个媒体条目",
            result["items"].as_u64().unwrap_or(0)
        ),
    });
    Ok(Json(result))
}

async fn scan_history(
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

async fn playback_history(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Query(query): Query<playback::PlaybackQuery>,
) -> Result<Json<Value>, AppError> {
    playback::history(&auth, &state, query).map(Json)
}

async fn dashboard(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    system::dashboard(&auth, &state).map(Json)
}

async fn directory_browse(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Query(query): Query<libsvc::DirectoryQuery>,
) -> Result<Json<Value>, AppError> {
    let _ = state;
    libsvc::browse(auth, Query(query)).await
}

async fn users_public(State(state): State<Arc<AppState>>) -> Result<Json<Value>, AppError> {
    let users = state.runtime.users().map_err(AppError::Internal)?;
    Ok(Json(Value::Array(
        users.iter().map(domain::user_json).collect(),
    )))
}

async fn users_all(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    let users = state.runtime.users().map_err(AppError::Internal)?;
    let visible: Vec<Value> = users
        .iter()
        .filter(|u| auth.user.is_administrator || u.id == auth.user_id())
        .map(domain::user_json)
        .collect();
    Ok(Json(Value::Array(visible)))
}

async fn user_by_id(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
) -> Result<Json<Value>, AppError> {
    if !auth.user.is_administrator && user_id != auth.user_id() {
        return Err(AppError::Forbidden("不能查看其他账号".to_owned()));
    }
    let user = state
        .runtime
        .find_user(&user_id)
        .map_err(AppError::Internal)?
        .ok_or_else(|| AppError::NotFound("用户不存在".to_owned()))?;
    Ok(Json(domain::user_json(&user)))
}

async fn authenticate(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<AuthenticateBody>,
) -> Result<Json<Value>, AppError> {
    let username = body.username.unwrap_or_default();
    let password = body.pw.unwrap_or_default();
    let user = state
        .runtime
        .find_user_by_name(username.trim())
        .map_err(AppError::Internal)?
        .filter(|u| !u.is_disabled)
        .ok_or_else(|| AppError::Unauthorized("用户名或密码错误".to_owned()))?;
    if !user.password.is_empty() && password != user.password {
        return Err(AppError::Unauthorized("用户名或密码错误".to_owned()));
    }
    let client = parse_client_header(
        headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok()),
    );
    Ok(Json(json!({
        "User": domain::user_json(&user),
        "AccessToken": user.access_token(&state.config.auth.api_key),
        "SessionInfo": {
            "Id": crate::id::stable_guid(&format!("session:{}:{}", client.client, client.device_id)),
            "UserId": user.id,
            "Client": client.client,
            "DeviceId": client.device_id,
            "IsActive": true,
        }
    })))
}

async fn create_user(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<UserBody>,
) -> Result<Json<Value>, AppError> {
    crate::service::access::ensure_admin(&auth)?;
    let name = body
        .name
        .ok_or_else(|| AppError::BadRequest("用户名不能为空".to_owned()))?;
    let library_ids = check_library_ids(&auth, body.library_ids.as_deref().unwrap_or(&[]))?;
    let user = state
        .runtime
        .add_user(
            &name,
            body.pw.as_deref().unwrap_or(""),
            body.is_administrator.unwrap_or(false),
            library_ids,
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(domain::user_json(&user)))
}

async fn update_user(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
    Json(body): Json<UserBody>,
) -> Result<Json<Value>, AppError> {
    crate::service::access::ensure_admin(&auth)?;
    let library_ids = match body.library_ids.as_deref() {
        Some(ids) => Some(check_library_ids(&auth, ids)?),
        None => None,
    };
    let user = state
        .runtime
        .update_user(
            &user_id,
            body.name.as_deref(),
            body.pw.as_deref(),
            body.is_disabled,
            body.is_administrator,
            library_ids,
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(domain::user_json(&user)))
}

async fn delete_user(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
) -> Result<StatusCode, AppError> {
    crate::service::access::ensure_admin(&auth)?;
    state
        .runtime
        .delete_user(&user_id)
        .map_err(AppError::BadRequest)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn logout() -> StatusCode {
    StatusCode::NO_CONTENT
}

async fn playing(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<playback::PlaybackBody>,
) -> Result<StatusCode, AppError> {
    playback::record(&auth, &state, "started", body)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn progress(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<playback::PlaybackBody>,
) -> Result<StatusCode, AppError> {
    playback::record(&auth, &state, "progress", body)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn stopped(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<playback::PlaybackBody>,
) -> Result<StatusCode, AppError> {
    playback::record(&auth, &state, "stopped", body)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn views_for(
    auth: Auth,
    state: Arc<AppState>,
    user_id: Option<String>,
) -> Result<Json<Value>, AppError> {
    if let Some(user_id) = user_id {
        if user_id != auth.user_id() {
            return Err(AppError::Forbidden(
                "不能访问其他账号的媒体库视图".to_owned(),
            ));
        }
    }
    let index = state
        .index
        .read()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    Ok(Json(domain::views_for(&index, &auth.user.library_ids)))
}

async fn media_folders(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    views_for(auth, state, None).await
}

async fn virtual_folders_query(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    views_for(auth, state, None).await
}

async fn views(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
) -> Result<Json<Value>, AppError> {
    views_for(auth, state, Some(user_id)).await
}

async fn query_items(
    auth: Auth,
    state: Arc<AppState>,
    user_id: Option<String>,
    Query(query): Query<ItemsQuery>,
) -> Result<Json<Value>, AppError> {
    if let Some(user_id) = user_id {
        if user_id != auth.user_id() {
            return Err(AppError::Forbidden("不能查询其他账号的媒体条目".to_owned()));
        }
    }
    let start = query.start_index.unwrap_or(0);
    let limit = query.limit.unwrap_or(100).min(1000);
    domain::query_items(
        &auth,
        &state,
        query.parent_id.as_deref(),
        query.search_term.as_deref(),
        query.include_item_types.as_deref(),
        query.sort_by.as_deref(),
        start,
        limit,
    )
    .map(Json)
}

async fn get_items(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Query(query): Query<ItemsQuery>,
) -> Result<Json<Value>, AppError> {
    query_items(auth, state, None, Query(query)).await
}

async fn get_user_items(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
    Query(query): Query<ItemsQuery>,
) -> Result<Json<Value>, AppError> {
    query_items(auth, state, Some(user_id), Query(query)).await
}

async fn item_by_id(auth: Auth, state: Arc<AppState>, id: &str) -> Result<Json<Value>, AppError> {
    domain::item_by_id(&auth, &state, id).map(Json)
}

async fn get_item(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    item_by_id(auth, state, &id).await
}

async fn get_user_item(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path((user_id, id)): Path<(String, String)>,
) -> Result<Json<Value>, AppError> {
    if user_id != auth.user_id() {
        return Err(AppError::Forbidden("不能查询其他账号的媒体条目".to_owned()));
    }
    item_by_id(auth, state, &id).await
}

async fn get_image(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path((id, image_type)): Path<(String, String)>,
) -> Result<Response, AppError> {
    v1::catalog::image(auth, State(state), Path((id, image_type))).await
}

async fn video_stream(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    v1::catalog::stream(auth, State(state), Path(id), headers).await
}

async fn stream_with_container(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path((id, _container)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    video_stream(auth, State(state), Path(id), headers).await
}

async fn download(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    video_stream(auth, State(state), Path(id), headers).await
}

/// Emby 核心子集路由，同时挂载在 / 与 /emby 下。
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/System/Info/Public", get(info_public))
        .route("/System/Info", get(info))
        .route("/System/Scan", post(scan))
        .route("/System/Scans", get(scan_history))
        .route("/System/PlaybackHistory", get(playback_history))
        .route("/System/Dashboard", get(dashboard))
        .route("/System/DirectoryBrowse", get(directory_browse))
        .route("/Users/Public", get(users_public))
        .route("/Users", get(users_all).post(create_user))
        .route(
            "/Users/{UserId}",
            get(user_by_id).put(update_user).delete(delete_user),
        )
        .route("/Users/AuthenticateByName", post(authenticate))
        .route("/Sessions/Logout", post(logout))
        .route("/Sessions/Playing", post(playing))
        .route("/Sessions/Playing/Progress", post(progress))
        .route("/Sessions/Playing/Stopped", post(stopped))
        .route("/Library/MediaFolders", get(media_folders))
        .route("/Library/Libraries", get(libsvc::list).post(libsvc::create))
        .route(
            "/Library/Libraries/{Id}",
            put(libsvc::update).delete(libsvc::delete),
        )
        .route("/Library/VirtualFolders/Query", get(virtual_folders_query))
        .route("/Users/{UserId}/Views", get(views))
        .route("/Items", get(get_items))
        .route("/Users/{UserId}/Items", get(get_user_items))
        .route("/Items/{Id}", get(get_item))
        .route("/Users/{UserId}/Items/{Id}", get(get_user_item))
        .route("/Items/{Id}/Images/{ImageType}", get(get_image))
        .route("/Videos/{Id}/stream", get(video_stream))
        .route(
            "/Videos/{Id}/stream.{Container}",
            get(stream_with_container),
        )
        .route("/Items/{Id}/Download", get(download))
}
