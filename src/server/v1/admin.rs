use crate::{
    error::AppError,
    server::{v1, AppState},
    service::{
        access::{ensure_admin, Auth},
        library as libsvc, system,
    },
    state::{ActivityEvent, JobRecord, PlaybackRecord, RuntimeSettings, ScanTask},
};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

fn activity_item(
    scans: &[ScanTask],
    playbacks: &[PlaybackRecord],
    events: &[ActivityEvent],
) -> Vec<Value> {
    let mut items: Vec<(u64, Value)> = Vec::new();
    for s in scans.iter().take(10) {
        items.push((
            s.finished_at,
            json!({
                "kind": "scan",
                "at": s.finished_at,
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
    for e in events.iter().take(20) {
        items.push((
            e.at,
            json!({
                "kind": e.kind,
                "at": e.at,
                "ok": e.ok,
                "text": e.message,
            }),
        ));
    }
    items.sort_by_key(|a| std::cmp::Reverse(a.0));
    items.truncate(20);
    items.into_iter().map(|(_, v)| v).collect()
}

pub async fn dashboard(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    Ok(Json(system::dashboard(&auth, &state)?))
}

pub async fn health_probe(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let items = state
        .index
        .read()
        .map(|i| i.all_items().count())
        .unwrap_or(0);
    let data_ok = state.config.server.data_dir.is_dir()
        && state.config.server.data_dir.join("state.json").is_file();
    let resources = crate::metrics::json_value();
    Ok(Json(json!({
        "ok": data_ok,
        "dataDir": state.config.server.data_dir.to_string_lossy(),
        "stateReadable": data_ok,
        "indexedItems": items,
        "uptimeMs": system::now_ms().saturating_sub(system::started_at_ms()),
        "resources": resources,
    })))
}

pub async fn activity(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Query(query): Query<v1::PageQuery>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let scans = state
        .runtime
        .scans(auth.user_id(), 20)
        .map_err(AppError::Internal)?;
    let playbacks = state
        .runtime
        .playbacks(auth.user_id(), None, None, 0, 20)
        .map_err(AppError::Internal)?
        .0;
    let events = state
        .runtime
        .events(
            auth.user_id(),
            query.status.as_deref(),
            query.offset(),
            query.page_size(),
        )
        .map_err(AppError::Internal)?
        .0;
    let items = activity_item(&scans, &playbacks, &events);
    let total = items.len();
    Ok(Json(v1::paged(items, total, &query)))
}

pub async fn audit(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Query(query): Query<v1::PageQuery>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let (items, total) = state
        .runtime
        .events(auth.user_id(), None, query.offset(), query.page_size())
        .map_err(AppError::Internal)?;
    Ok(Json(json!({
        "items": items,
        "total": total,
        "page": query.page(),
        "pageSize": query.page_size(),
    })))
}

pub async fn jobs(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Query(query): Query<v1::PageQuery>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let (items, total) =
        state
            .runtime
            .jobs(query.status.as_deref(), query.offset(), query.page_size());
    Ok(Json(v1::paged(items, total, &query)))
}

pub async fn job(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(job_id): Path<String>,
) -> Result<Json<JobRecord>, AppError> {
    ensure_admin(&auth)?;
    state
        .runtime
        .job(&job_id)
        .map(Json)
        .ok_or_else(|| AppError::NotFound("作业不存在".to_owned()))
}

pub async fn cancel_job(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(job_id): Path<String>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let job = state
        .runtime
        .cancel_job(&job_id)
        .ok_or_else(|| AppError::NotFound("作业不存在".to_owned()))?;
    Ok(Json(
        json!({ "job": job, "cancelled": job.status == "cancelled" }),
    ))
}

pub async fn scheduled_tasks(auth: Auth) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    Ok(Json(json!({
        "items": [
            { "id": "startup-scan", "name": "启动时扫描媒体库", "enabled": true, "schedule": "startup" },
            { "id": "manual-scan", "name": "手动扫描媒体库", "enabled": true, "schedule": "manual" },
        ],
        "total": 2,
    })))
}

pub async fn trigger_scan(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let libraries = state.runtime.libraries().map_err(AppError::Internal)?;
    let job = state.runtime.create_job(
        "scan",
        libraries.iter().map(crate::media::library_id).collect(),
        libraries.len(),
    );
    let result = libsvc::perform_scan(&auth, &state);
    match result {
        Ok(value) => {
            state.runtime.finish_job(
                &job.id,
                value["items"].as_u64().unwrap_or(0) as usize,
                "completed",
                "扫描完成",
            );
            Ok(Json(value))
        }
        Err(e) => {
            state.runtime.finish_job(&job.id, 0, "failed", &e.message());
            Err(e)
        }
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct SettingsBody {
    #[serde(default, alias = "serverName")]
    pub server_name: Option<String>,
    #[serde(default, alias = "scanExtensions")]
    pub scan_extensions: Option<Vec<String>>,
    #[serde(default, alias = "metadataLocalNfo", alias = "metadata_local_nfo")]
    pub metadata_local_nfo: Option<bool>,
    #[serde(
        default,
        alias = "metadataTmdbEnabled",
        alias = "metadata_tmdb_enabled"
    )]
    pub metadata_tmdb_enabled: Option<bool>,
    #[serde(default, alias = "metadataTmdbApiKey", alias = "metadata_tmdb_api_key")]
    pub metadata_tmdb_api_key: Option<String>,
}

pub async fn get_settings(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let settings = state.runtime.settings();
    let extensions = settings
        .scan_extensions
        .unwrap_or_else(|| state.config.scan.extensions.clone());
    let local_nfo = settings
        .metadata_local_nfo
        .unwrap_or(state.config.metadata.local_nfo);
    let effective = state.scan_config();
    let tmdb_enabled = effective.metadata.tmdb.enabled;
    let tmdb_configured = !effective.metadata.tmdb.api_key.trim().is_empty();
    let mut providers = Vec::new();
    if local_nfo {
        providers.push("local");
    }
    if tmdb_enabled && tmdb_configured {
        providers.push("tmdb");
    }
    Ok(Json(json!({
        "serverName": settings.server_name.unwrap_or_else(|| "BZMedia".to_owned()),
        "host": state.config.server.host,
        "port": state.config.server.port,
        "dataDir": state.config.server.data_dir.to_string_lossy(),
        "scanExtensions": extensions,
        "maxScanHistory": state.config.server.max_scan_history,
        "maxPlaybackHistory": state.config.server.max_playback_history,
        "metadataLocalNfo": local_nfo,
        "metadataTmdbEnabled": tmdb_enabled,
        "metadataTmdbConfigured": tmdb_configured,
        "metadataTmdbLanguage": state.config.metadata.tmdb.language,
        "metadataProviders": providers,
    })))
}

pub async fn patch_settings(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<SettingsBody>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let has_key = !state.scan_config().metadata.tmdb.api_key.trim().is_empty()
        || body
            .metadata_tmdb_api_key
            .as_deref()
            .is_some_and(|key| !key.trim().is_empty());
    if body.metadata_tmdb_enabled == Some(true) && !has_key {
        return Err(AppError::BadRequest(
            "TMDB 已启用但缺少 api_key，请在页面填写 TMDB API Key，或在 config.toml / BZMEDIA_METADATA_TMDB_API_KEY 中配置"
                .to_owned(),
        ));
    }
    state
        .runtime
        .update_settings(RuntimeSettings {
            server_name: body.server_name,
            scan_extensions: body.scan_extensions,
            metadata_local_nfo: body.metadata_local_nfo,
            metadata_tmdb_enabled: body.metadata_tmdb_enabled,
            metadata_tmdb_api_key: body.metadata_tmdb_api_key,
        })
        .map_err(AppError::BadRequest)?;
    get_settings(auth, State(state)).await
}

#[derive(Debug, Default, Deserialize)]
pub struct ScrapeBody {
    #[serde(default, alias = "libraryId")]
    pub library_id: Option<String>,
    #[serde(default)]
    pub force: bool,
}

/// 手动触发元数据刮削；复用扫描链路并重炒内存索引。
pub async fn scrape_metadata(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<ScrapeBody>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let libraries = state.runtime.libraries().map_err(AppError::Internal)?;
    let target_ids = match body.library_id.as_deref() {
        Some(id) => {
            if !libraries
                .iter()
                .any(|lib| crate::media::library_id(lib) == id)
            {
                return Err(AppError::NotFound("媒体库不存在".to_owned()));
            }
            vec![id.to_owned()]
        }
        None => libraries.iter().map(crate::media::library_id).collect(),
    };
    let job = state
        .runtime
        .create_job("metadata-scrape", target_ids, libraries.len());
    let config = state.scan_config();
    let mut providers = Vec::new();
    if config.metadata.local_nfo {
        providers.push("local");
    }
    if config.metadata.tmdb.enabled && !config.metadata.tmdb.api_key.trim().is_empty() {
        providers.push("tmdb");
    }
    match libsvc::refresh_index_with(&state, body.force) {
        Ok((items, metadata_items)) => {
            state
                .runtime
                .finish_job(&job.id, metadata_items, "completed", "元数据刮削完成");
            Ok(Json(json!({
                "ok": true,
                "items": items,
                "metadataItems": metadata_items,
                "providers": providers,
                "job": job,
            })))
        }
        Err(err) => {
            state
                .runtime
                .finish_job(&job.id, 0, "failed", &err.message());
            Err(err)
        }
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct UserBody {
    #[serde(alias = "name", alias = "username", default)]
    pub name: Option<String>,
    #[serde(alias = "password", alias = "pw", default)]
    pub password: Option<String>,
    #[serde(alias = "isAdministrator", default)]
    pub is_administrator: Option<bool>,
    #[serde(alias = "isDisabled", default)]
    pub is_disabled: Option<bool>,
    #[serde(alias = "libraryIds", default)]
    pub library_ids: Option<Vec<String>>,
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

pub async fn list_users(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let users = state.runtime.users().map_err(AppError::Internal)?;
    let items: Vec<Value> = users.iter().map(v1::user_dto).collect();
    let total = items.len();
    Ok(Json(v1::paged(items, total, &v1::PageQuery::default())))
}

pub async fn get_user(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let user = state
        .runtime
        .find_user(&user_id)
        .map_err(AppError::Internal)?
        .ok_or_else(|| AppError::NotFound("用户不存在".to_owned()))?;
    Ok(Json(v1::user_dto(&user)))
}

pub async fn create_user(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<UserBody>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let name = body
        .name
        .ok_or_else(|| AppError::BadRequest("用户名不能为空".to_owned()))?;
    let library_ids = check_library_ids(&auth, body.library_ids.as_deref().unwrap_or(&[]))?;
    let user = state
        .runtime
        .add_user(
            &name,
            body.password.as_deref().unwrap_or(""),
            body.is_administrator.unwrap_or(false),
            library_ids,
        )
        .map_err(AppError::BadRequest)?;
    let _ = state.runtime.push_event(ActivityEvent {
        id: crate::id::stable_guid(&format!(
            "event:user-add:{}:{}",
            user.id,
            crate::state::now_ms()
        )),
        kind: "user".to_owned(),
        at: crate::state::now_ms(),
        user_id: auth.user_id().to_owned(),
        user_name: auth.user.name.clone(),
        item_id: Some(user.id.clone()),
        item_name: Some(user.name.clone()),
        ok: true,
        message: format!("新增账号 {}", user.name),
    });
    Ok(Json(v1::user_dto(&user)))
}

pub async fn patch_user(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
    Json(body): Json<UserBody>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let library_ids = match body.library_ids.as_deref() {
        Some(ids) => Some(check_library_ids(&auth, ids)?),
        None => None,
    };
    let user = state
        .runtime
        .update_user(
            &user_id,
            body.name.as_deref(),
            body.password.as_deref(),
            body.is_disabled,
            body.is_administrator,
            library_ids,
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(v1::user_dto(&user)))
}

pub async fn delete_user(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
) -> Result<axum::http::StatusCode, AppError> {
    ensure_admin(&auth)?;
    state
        .runtime
        .delete_user(&user_id)
        .map_err(AppError::BadRequest)?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

pub async fn set_user_libraries(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
    Json(body): Json<UserBody>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let ids = check_library_ids(&auth, body.library_ids.as_deref().unwrap_or(&[]))?;
    let user = state
        .runtime
        .update_user(&user_id, None, None, None, None, Some(ids))
        .map_err(AppError::BadRequest)?;
    Ok(Json(v1::user_dto(&user)))
}

pub async fn list_libraries(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let libraries = state.runtime.libraries().map_err(AppError::Internal)?;
    let index = state
        .index
        .read()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    let items: Vec<Value> = libraries
        .iter()
        .map(|lib| {
            let count = index
                .get_library(&crate::media::library_id(lib))
                .map(|l| l.items.len())
                .unwrap_or(0);
            v1::library_dto(lib, count)
        })
        .collect();
    drop(index);
    let total = items.len();
    Ok(Json(v1::paged(items, total, &v1::PageQuery::default())))
}

pub async fn create_library(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<libsvc::LibraryBody>,
) -> Result<Json<Value>, AppError> {
    let _ = libsvc::create(auth.clone(), State(state.clone()), Json(body)).await?;
    list_libraries(auth, State(state)).await
}

pub async fn patch_library(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<libsvc::LibraryBody>,
) -> Result<Json<Value>, AppError> {
    let _ = libsvc::update(auth.clone(), State(state.clone()), Path(id), Json(body)).await?;
    list_libraries(auth, State(state)).await
}

pub async fn delete_library(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    let _ = libsvc::delete(auth.clone(), State(state.clone()), Path(id)).await?;
    list_libraries(auth, State(state)).await
}

pub async fn scan_library(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let libraries = state.runtime.libraries().map_err(AppError::Internal)?;
    if !libraries.iter().any(|l| crate::media::library_id(l) == id) {
        return Err(AppError::NotFound("媒体库不存在".to_owned()));
    }
    let job = state.runtime.create_job("scan-library", vec![id], 1);
    let result = libsvc::perform_scan(&auth, &state);
    match result {
        Ok(value) => {
            state.runtime.finish_job(
                &job.id,
                value["items"].as_u64().unwrap_or(0) as usize,
                "completed",
                "扫描完成",
            );
            Ok(Json(value))
        }
        Err(e) => {
            state.runtime.finish_job(&job.id, 0, "failed", &e.message());
            Err(e)
        }
    }
}

pub async fn directory_browse(
    auth: Auth,
    State(_state): State<Arc<AppState>>,
    Query(query): Query<libsvc::DirectoryQuery>,
) -> Result<Json<Value>, AppError> {
    libsvc::browse(auth, Query(query)).await
}
