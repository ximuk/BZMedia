//! 播放会话记录与播放历史查询。

use crate::{
    error::AppError,
    server::AppState,
    service::access::Auth,
    state::{now_ms, PlaybackRecord},
};
use serde::Deserialize;
use serde_json::{json, Value};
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

#[derive(Debug, Default, Deserialize)]
pub struct PlaybackQuery {
    #[serde(rename = "UserId", default)]
    pub user_id: Option<String>,
    #[serde(rename = "ItemId", default)]
    pub item_id: Option<String>,
    #[serde(rename = "Action", default)]
    pub action: Option<String>,
    #[serde(rename = "StartIndex", default)]
    pub start_index: Option<usize>,
    #[serde(rename = "Limit", default)]
    pub limit: Option<usize>,
}

pub fn record(
    auth: &Auth,
    state: &Arc<AppState>,
    action: &str,
    body: PlaybackBody,
) -> Result<(), AppError> {
    let Some(item_id) = body.item_id.filter(|s| !s.trim().is_empty()) else {
        return Ok(());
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
            item_id: item_id.clone(),
            item_name: item_name.clone(),
            action: action.to_owned(),
            position_ticks: body.position_ticks.unwrap_or(0),
            is_paused: body.is_paused.unwrap_or(action == "stopped"),
            at: now_ms(),
        })
        .map_err(AppError::Internal)?;
    let event = match action {
        "started" => Some("PLAYBACK_STARTED"),
        "stopped" => Some("PLAYBACK_STOPPED"),
        _ => None,
    };
    if let Some(event) = event {
        state.emit(
            event,
            json!({
                "itemId": item_id,
                "itemName": item_name,
                "userId": auth.user_id(),
                "userName": auth.user.name,
            }),
        );
    }
    Ok(())
}

pub fn history(
    auth: &Auth,
    state: &Arc<AppState>,
    query: PlaybackQuery,
) -> Result<Value, AppError> {
    if let Some(user_id) = query.user_id.as_deref() {
        if user_id != auth.user_id() {
            return Err(AppError::Forbidden("不能查询其他账号的播放记录".to_owned()));
        }
    }
    let start = query.start_index.unwrap_or(0);
    let limit = query.limit.unwrap_or(50).min(500);
    let (items, total) = state
        .runtime
        .playbacks(
            auth.user_id(),
            query.item_id.as_deref(),
            query.action.as_deref(),
            start,
            limit,
        )
        .map_err(AppError::Internal)?;
    Ok(json!({
        "Items": items,
        "TotalRecordCount": total,
        "StartingIndex": start,
    }))
}
