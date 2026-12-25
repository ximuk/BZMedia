use crate::{
    error::AppError,
    server::{auth::Auth, emby::dto, AppState},
};
use axum::{
    extract::{Path, State},
    Json,
};
use serde_json::Value;
use std::sync::Arc;

fn read_views(state: &Arc<AppState>, auth: &Auth) -> Result<Json<Value>, AppError> {
    let index = state
        .index
        .read()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    Ok(Json(dto::views_for(&index, &auth.user.library_ids)))
}

pub async fn media_folders(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    read_views(&state, &auth)
}

pub async fn virtual_folders_query(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, AppError> {
    read_views(&state, &auth)
}

pub async fn views(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
) -> Result<Json<Value>, AppError> {
    // 路径中的 UserId 必须属于当前令牌对应的账号，避免跨账号读取视图。
    if user_id != auth.user_id() {
        return Err(AppError::Forbidden(
            "不能访问其他账号的媒体库视图".to_owned(),
        ));
    }
    read_views(&state, &auth)
}
