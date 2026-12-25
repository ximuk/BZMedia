use crate::{
    error::AppError,
    server::{auth::Auth, emby::dto, AppState},
};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;

#[derive(Debug, Default, Deserialize)]
pub struct ItemsQuery {
    #[serde(rename = "ParentId")]
    pub parent_id: Option<String>,
    #[serde(rename = "SearchTerm")]
    pub search_term: Option<String>,
    #[serde(rename = "IncludeItemTypes")]
    pub include_item_types: Option<String>,
    #[serde(rename = "StartIndex")]
    pub start_index: Option<usize>,
    #[serde(rename = "Limit")]
    pub limit: Option<usize>,
}

fn ensure_library_access(auth: &Auth, library_id: &str) -> Result<(), AppError> {
    if auth.can_see_library(library_id) {
        Ok(())
    } else {
        Err(AppError::Forbidden("无权访问该媒体库".to_owned()))
    }
}

fn query_items(
    auth: &Auth,
    state: &Arc<AppState>,
    query: ItemsQuery,
) -> Result<Json<Value>, AppError> {
    if let Some(parent_id) = query.parent_id.as_deref() {
        ensure_library_access(auth, parent_id)?;
    }
    let start = query.start_index.unwrap_or(0);
    let limit = query.limit.unwrap_or(100).min(1000);
    let index = state
        .index
        .read()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    let (page, total) = index.query(
        query.parent_id.as_deref(),
        query.search_term.as_deref(),
        query.include_item_types.as_deref(),
        &auth.user.library_ids,
        start,
        limit,
    );
    let values: Vec<Value> = page.iter().map(dto::item_json).collect();
    Ok(Json(dto::items_result(values, total, start, limit)))
}

fn item_by_id(auth: &Auth, state: &Arc<AppState>, id: &str) -> Result<Json<Value>, AppError> {
    let index = state
        .index
        .read()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    if let Some(indexed) = index.get(id) {
        ensure_library_access(auth, &indexed.item.library_id)?;
        return Ok(Json(dto::item_json(&indexed.item)));
    }
    if let Some(lib) = index.get_library(id) {
        ensure_library_access(auth, &lib.info.id)?;
        return Ok(Json(dto::collection_folder_json(
            &lib.info,
            &dto::server_id(),
        )));
    }
    Err(AppError::NotFound("媒体条目不存在".to_owned()))
}

pub async fn get_items(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Query(query): Query<ItemsQuery>,
) -> Result<Json<Value>, AppError> {
    query_items(&auth, &state, query)
}

pub async fn get_user_items(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
    Query(query): Query<ItemsQuery>,
) -> Result<Json<Value>, AppError> {
    if user_id != auth.user_id() {
        return Err(AppError::Forbidden("不能查询其他账号的媒体条目".to_owned()));
    }
    query_items(&auth, &state, query)
}

pub async fn get_item(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    item_by_id(&auth, &state, &id)
}

pub async fn get_user_item(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path((user_id, id)): Path<(String, String)>,
) -> Result<Json<Value>, AppError> {
    if user_id != auth.user_id() {
        return Err(AppError::Forbidden("不能查询其他账号的媒体条目".to_owned()));
    }
    item_by_id(&auth, &state, &id)
}
