//! 收藏、播放进度与观看历史接口。

use crate::{
    error::AppError,
    server::{v1, AppState},
    service::{access::Auth, catalog as domain},
};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

fn find_item(
    auth: &Auth,
    state: &Arc<AppState>,
    id: &str,
) -> Result<crate::media::model::IndexedItem, AppError> {
    let index = state
        .index
        .read()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    let indexed = index
        .get(id)
        .ok_or_else(|| AppError::NotFound("媒体条目不存在".to_owned()))?;
    domain::ensure_library_access(auth, &indexed.item.library_id)?;
    Ok(indexed.clone())
}

#[derive(Debug, Default, Deserialize)]
pub struct FavoriteBody {
    #[serde(default, alias = "isFavorite")]
    pub is_favorite: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ProgressBody {
    #[serde(default, alias = "positionTicks")]
    pub position_ticks: Option<u64>,
    #[serde(default, alias = "isPaused")]
    pub is_paused: Option<bool>,
}

pub async fn favorite(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    body: Option<Json<FavoriteBody>>,
) -> Result<Json<Value>, AppError> {
    let indexed = find_item(&auth, &state, &id)?;
    let want = body.and_then(|Json(b)| b.is_favorite).unwrap_or(true);
    state
        .runtime
        .set_favorite(auth.user_id(), &indexed.item.id, want)
        .map_err(AppError::Internal)?;
    Ok(Json(json!({ "itemId": id, "isFavorite": want })))
}

pub async fn unfavorite(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    let indexed = find_item(&auth, &state, &id)?;
    state
        .runtime
        .set_favorite(auth.user_id(), &indexed.item.id, false)
        .map_err(AppError::Internal)?;
    Ok(Json(json!({ "itemId": id, "isFavorite": false })))
}

pub async fn progress(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<ProgressBody>,
) -> Result<Json<Value>, AppError> {
    let indexed = find_item(&auth, &state, &id)?;
    let entry = crate::state::PlaybackProgress {
        user_id: auth.user_id().to_owned(),
        item_id: indexed.item.id.clone(),
        position_ticks: body.position_ticks.unwrap_or(0),
        is_paused: body.is_paused.unwrap_or(false),
        updated_at: crate::state::now_ms(),
    };
    state
        .runtime
        .set_progress(entry.clone())
        .map_err(AppError::Internal)?;
    crate::service::playback::record(
        &auth,
        &state,
        "progress",
        crate::service::playback::PlaybackBody {
            item_id: Some(entry.item_id.clone()),
            position_ticks: Some(entry.position_ticks),
            is_paused: Some(entry.is_paused),
        },
    )?;
    Ok(Json(json!({
        "itemId": entry.item_id,
        "positionTicks": entry.position_ticks,
        "updatedAt": entry.updated_at,
    })))
}

pub async fn continue_watching(auth: Auth, State(state): State<Arc<AppState>>) -> Json<Value> {
    let mut entries = state.runtime.progress(auth.user_id());
    entries.sort_by_key(|e| std::cmp::Reverse(e.updated_at));
    let items: Vec<Value> = entries
        .iter()
        .filter_map(|p| {
            find_item(&auth, &state, &p.item_id).ok().map(|indexed| {
                let mut value = v1::item_value(&auth, &state, &indexed.item);
                value["positionTicks"] = json!(p.position_ticks);
                value["updatedAt"] = json!(p.updated_at);
                value
            })
        })
        .collect();
    let total = items.len();
    Json(v1::paged(items, total, &v1::PageQuery::default()))
}

pub async fn remove_continue_watching(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<axum::http::StatusCode, AppError> {
    state
        .runtime
        .remove_progress(auth.user_id(), &id)
        .map_err(AppError::Internal)?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

pub async fn watch_history(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Query(query): Query<v1::PageQuery>,
) -> Result<Json<Value>, AppError> {
    let (items, total) = state
        .runtime
        .playbacks(
            auth.user_id(),
            query.itemId.as_deref(),
            query.action.as_deref(),
            query.offset(),
            query.page_size(),
        )
        .map_err(AppError::Internal)?;
    Ok(Json(v1::paged(items, total, &query)))
}
