use crate::{
    error::AppError,
    server::{auth::Auth, AppState},
    state::{now_ms, PlaybackRecord},
};
use axum::{extract::State, http::StatusCode, Json};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Debug, Default, Deserialize)]
pub struct PlaybackBody {
    #[serde(alias = "ItemId", default)]
    pub item_id: Option<String>,
    #[serde(alias = "PositionTicks", default)]
    pub position_ticks: Option<u64>,
    #[serde(alias = "IsPaused", default)]
    pub is_paused: Option<bool>,
}

pub async fn logout() -> StatusCode {
    StatusCode::NO_CONTENT
}

async fn record(
    auth: &Auth,
    state: &Arc<AppState>,
    action: &str,
    body: PlaybackBody,
) -> Result<StatusCode, AppError> {
    let Some(item_id) = body.item_id.filter(|s| !s.trim().is_empty()) else {
        return Ok(StatusCode::NO_CONTENT);
    };
    let item_name = {
        let index = state
            .index
            .read()
            .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
        let indexed = index
            .get(&item_id)
            .ok_or_else(|| AppError::NotFound("媒体条目不存在".to_owned()))?;
        if !auth.can_see_library(&indexed.item.library_id) {
            return Err(AppError::Forbidden("无权上报该媒体播放状态".to_owned()));
        }
        indexed.item.title.clone()
    };
    state
        .runtime
        .record_playback(PlaybackRecord {
            id: crate::id::stable_guid(&format!(
                "play:{}:{}:{}",
                auth.user_id(),
                item_id,
                now_ms()
            )),
            user_id: auth.user_id().to_owned(),
            user_name: auth.user.name.clone(),
            item_id,
            item_name,
            action: action.to_owned(),
            position_ticks: body.position_ticks.unwrap_or(0),
            is_paused: body.is_paused.unwrap_or(action == "stopped"),
            at: now_ms(),
        })
        .map_err(AppError::Internal)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn playing(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<PlaybackBody>,
) -> Result<StatusCode, AppError> {
    record(&auth, &state, "started", body).await
}

pub async fn progress(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<PlaybackBody>,
) -> Result<StatusCode, AppError> {
    record(&auth, &state, "progress", body).await
}

pub async fn stopped(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<PlaybackBody>,
) -> Result<StatusCode, AppError> {
    record(&auth, &state, "stopped", body).await
}
