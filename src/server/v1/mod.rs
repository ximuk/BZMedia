//! /api/v1 轻量接口：camelCase 风格，供 React 前端使用。
//! 所有业务计算复用 service 层，避免与兼容层产生双份实现。

pub mod admin;
pub mod auth;
pub mod catalog;
pub mod health;
pub mod notifications;
pub mod playback;
pub mod plugins;
pub mod transcode;

use crate::{
    media::model::{ItemKind, LibraryInfo, MediaItem},
    server::AppState,
    service::{access::Auth, catalog as domain},
    state::LibraryConfig,
};
use axum::{
    routing::{delete, get, patch, post, put},
    Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(Debug, Default, Deserialize)]
#[allow(non_snake_case, dead_code)]
pub struct PageQuery {
    #[serde(default, alias = "page")]
    pub page: Option<usize>,
    #[serde(default, alias = "pageSize")]
    pub page_size: Option<usize>,
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub sort: Option<String>,
    #[serde(default)]
    pub order: Option<String>,
    #[serde(default)]
    pub type_: Option<String>,
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub libraryId: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub itemId: Option<String>,
}

impl PageQuery {
    pub fn page(&self) -> usize {
        self.page.unwrap_or(1).max(1)
    }

    pub fn page_size(&self) -> usize {
        self.page_size.unwrap_or(48).clamp(1, 500)
    }

    pub fn offset(&self) -> usize {
        (self.page() - 1) * self.page_size()
    }
}

pub fn paged<T: serde::Serialize>(items: Vec<T>, total: usize, query: &PageQuery) -> Value {
    let items: Vec<Value> = items
        .into_iter()
        .map(|v| serde_json::to_value(v).unwrap_or(Value::Null))
        .collect();
    json!({
        "items": items,
        "total": total,
        "page": query.page(),
        "pageSize": query.page_size(),
    })
}

pub fn user_dto(user: &crate::state::LocalUser) -> Value {
    json!({
        "id": user.id,
        "name": user.name,
        "hasPassword": !user.password.is_empty(),
        "isAdministrator": user.is_administrator,
        "isDisabled": user.is_disabled,
        "libraryIds": user.library_ids,
        "createdAt": user.created_at,
    })
}

pub fn library_dto(lib: &LibraryConfig, count: usize) -> Value {
    let id = crate::media::library_id(lib);
    json!({
        "id": id,
        "name": lib.name,
        "kind": lib.kind,
        "collectionType": lib.kind.collection_type(),
        "path": lib.path,
        "paths": lib.paths,
        "itemCount": count,
    })
}

pub fn view_dto(info: &LibraryInfo, sid: &str) -> Value {
    json!({
        "id": info.id,
        "serverId": sid,
        "name": info.name,
        "kind": info.kind,
        "collectionType": info.kind.collection_type(),
        "isFolder": true,
        "childCount": info.item_count,
        "itemCount": info.item_count,
    })
}

pub fn item_dto(item: &MediaItem, api_key: &str, favorite: bool) -> Value {
    let mut obj = serde_json::Map::new();
    obj.insert("id".into(), json!(item.id));
    obj.insert("serverId".into(), json!(domain::server_id()));
    obj.insert(
        "type".into(),
        json!(match item.kind {
            ItemKind::Movie => "Movie",
            ItemKind::Episode => "Episode",
        }),
    );
    obj.insert("name".into(), json!(item.title));
    obj.insert("mediaType".into(), json!("Video"));
    obj.insert("isFolder".into(), json!(false));
    obj.insert("size".into(), json!(item.size));
    if let Some(tmdb_id) = item.tmdb_id {
        obj.insert("tmdbId".into(), json!(tmdb_id));
    }
    if let Some(ticks) = item.run_time_ticks {
        obj.insert("runTimeTicks".into(), json!(ticks));
    }
    if let Some(resolution) = &item.resolution {
        obj.insert("resolution".into(), json!(resolution));
    }
    obj.insert("container".into(), json!(item.container));
    obj.insert("libraryId".into(), json!(item.library_id));
    obj.insert("parentId".into(), json!(item.library_id));
    obj.insert("hasPrimaryImage".into(), json!(item.has_poster));
    if let Some(overview) = &item.overview {
        obj.insert("overview".into(), json!(overview));
    }
    if let Some(source) = &item.metadata_source {
        obj.insert("metadataSource".into(), json!(source));
    }
    obj.insert("isFavorite".into(), json!(favorite));
    obj.insert(
        "streamUrl".into(),
        json!(format!(
            "/api/v1/items/{}/stream?api_key={}",
            item.id, api_key
        )),
    );
    if item.has_poster {
        obj.insert("imageTags".into(), json!({ "Primary": "1" }));
        obj.insert("primaryImageTag".into(), json!("1"));
        obj.insert(
            "imageUrl".into(),
            json!(format!(
                "/api/v1/items/{}/images/primary?api_key={}",
                item.id, api_key
            )),
        );
    }
    if let Some(year) = item.year {
        obj.insert("productionYear".into(), json!(year));
    }
    match item.kind {
        ItemKind::Movie => {}
        ItemKind::Episode => {
            if let Some(series) = &item.series_name {
                obj.insert("seriesName".into(), json!(series));
            }
            if let Some(season) = item.season {
                obj.insert("parentIndexNumber".into(), json!(season));
            }
            if let Some(episode) = item.episode {
                obj.insert("indexNumber".into(), json!(episode));
            }
        }
    }
    Value::Object(obj)
}

pub fn item_value(auth: &Auth, state: &Arc<AppState>, item: &MediaItem) -> Value {
    let api_key = auth.user.access_token(&state.config.auth.api_key);
    let favorite = state
        .runtime
        .favorites(auth.user_id())
        .iter()
        .any(|f| f.item_id == item.id);
    item_dto(item, &api_key, favorite)
}

pub fn library_path(
    state: &Arc<AppState>,
    auth: &Auth,
    id: &str,
) -> Result<std::path::PathBuf, crate::error::AppError> {
    let index = state
        .index
        .read()
        .map_err(|_| crate::error::AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    let indexed = index
        .get(id)
        .ok_or_else(|| crate::error::AppError::NotFound("媒体条目不存在".to_owned()))?;
    if !auth.can_see_library(&indexed.item.library_id) {
        return Err(crate::error::AppError::Forbidden(
            "无权访问该媒体".to_owned(),
        ));
    }
    Ok(indexed.path.clone())
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .merge(transcode::routes())
        .route("/api/v1/auth/login", post(auth::login))
        .route("/api/v1/auth/logout", post(auth::logout))
        .route("/api/v1/auth/me", get(auth::me))
        .route("/api/v1/me/password", patch(auth::change_password))
        .route("/api/v1/admin/dashboard", get(admin::dashboard))
        .route("/api/v1/admin/health", get(admin::health_probe))
        .route("/api/v1/admin/activity", get(admin::activity))
        .route("/api/v1/admin/audit", get(admin::audit))
        .route("/api/v1/admin/jobs", get(admin::jobs))
        .route("/api/v1/admin/jobs/{jobId}", get(admin::job))
        .route("/api/v1/admin/jobs/{jobId}/cancel", post(admin::cancel_job))
        .route("/api/v1/admin/scheduled-tasks", get(admin::scheduled_tasks))
        .route(
            "/api/v1/admin/scheduled-tasks/{id}",
            get(admin::scheduled_task).put(admin::update_scheduled_task),
        )
        .route("/api/v1/admin/tasks/scan", post(admin::trigger_scan))
        .route(
            "/api/v1/admin/metadata/scrape",
            post(admin::scrape_metadata),
        )
        .route(
            "/api/v1/admin/settings",
            get(admin::get_settings).patch(admin::patch_settings),
        )
        .route(
            "/api/v1/admin/users",
            get(admin::list_users).post(admin::create_user),
        )
        .route(
            "/api/v1/admin/users/{userId}",
            get(admin::get_user)
                .patch(admin::patch_user)
                .delete(admin::delete_user),
        )
        .route(
            "/api/v1/admin/users/{userId}/libraries",
            put(admin::set_user_libraries),
        )
        .route(
            "/api/v1/admin/libraries",
            get(admin::list_libraries).post(admin::create_library),
        )
        .route(
            "/api/v1/admin/libraries/{libraryId}",
            patch(admin::patch_library).delete(admin::delete_library),
        )
        .route(
            "/api/v1/admin/libraries/{libraryId}/scan",
            post(admin::scan_library),
        )
        .route(
            "/api/v1/admin/directory-browse",
            get(admin::directory_browse),
        )
        // 插件管理
        .route("/api/v1/admin/plugins", get(plugins::list))
        .route("/api/v1/admin/plugins/installed", get(plugins::installed))
        .route(
            "/api/v1/admin/plugins/notification-providers",
            get(plugins::notification_providers),
        )
        .route("/api/v1/admin/plugins/install", post(plugins::install))
        .route(
            "/api/v1/admin/plugins/check-updates",
            post(plugins::check_updates),
        )
        .route("/api/v1/admin/plugins/{id}", delete(plugins::uninstall))
        .route(
            "/api/v1/admin/plugins/{id}/enabled",
            patch(plugins::set_enabled),
        )
        .route(
            "/api/v1/admin/plugins/{id}/config",
            put(plugins::set_config),
        )
        .route("/api/v1/admin/plugins/{id}/logs", get(plugins::logs))
        .route(
            "/api/v1/admin/plugins/{id}/check-health",
            post(plugins::check_health),
        )
        .route("/api/v1/admin/plugins/{id}/icon", get(plugins::icon))
        .route(
            "/api/v1/admin/plugin-store",
            get(plugins::get_store).put(plugins::put_store),
        )
        // 通知目标与投递记录
        .route(
            "/api/v1/admin/notifications/destinations",
            get(notifications::list_destinations).post(notifications::create_destination),
        )
        .route(
            "/api/v1/admin/notifications/destinations/{id}",
            patch(notifications::update_destination).delete(notifications::delete_destination),
        )
        .route(
            "/api/v1/admin/notifications/destinations/{id}/test",
            post(notifications::test_destination),
        )
        .route(
            "/api/v1/admin/notifications/destinations/{id}/rotate-secret",
            post(notifications::rotate_secret),
        )
        .route(
            "/api/v1/admin/notifications/deliveries",
            get(notifications::list_deliveries),
        )
        .route(
            "/api/v1/admin/notifications/deliveries/{id}/retry",
            post(notifications::retry_delivery),
        )
        .route("/api/v1/libraries", get(catalog::libraries))
        .route(
            "/api/v1/libraries/{libraryId}/items",
            get(catalog::library_items),
        )
        .route("/api/v1/home", get(catalog::home))
        .route("/api/v1/search", get(catalog::search))
        .route("/api/v1/favorites", get(catalog::favorites))
        .route(
            "/api/v1/collections/{collectionId}",
            get(catalog::collection),
        )
        .route("/api/v1/items/{itemId}", get(catalog::item))
        .route("/api/v1/items/{itemId}/similar", get(catalog::similar))
        .route(
            "/api/v1/items/{itemId}/images/{imageType}",
            get(catalog::image),
        )
        .route("/api/v1/items/{itemId}/stream", get(catalog::stream))
        .route("/api/v1/items/{itemId}/download", get(catalog::download))
        .route(
            "/api/v1/items/{itemId}/favorite",
            put(playback::favorite).delete(playback::unfavorite),
        )
        .route("/api/v1/items/{itemId}/progress", post(playback::progress))
        .route(
            "/api/v1/continue-watching",
            get(playback::continue_watching),
        )
        .route(
            "/api/v1/continue-watching/{itemId}",
            delete(playback::remove_continue_watching),
        )
        .route("/api/v1/watch-history", get(playback::watch_history))
}
