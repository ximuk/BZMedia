//! 播放会话记录与播放历史查询。

use crate::{
    error::AppError,
    server::AppState,
    service::access::Auth,
    state::{now_ms, PlaybackRecord},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{path::Path, sync::Arc};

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

/// 外挂字幕描述，供 /api/v1/items/{id}/subtitles 返回。
#[derive(Debug, Clone, Serialize)]
pub struct SubtitleTrack {
    pub index: usize,
    pub label: String,
    pub language: String,
    pub format: String,
    pub url: String,
}

const SUBTITLE_EXTS: &[&str] = &["srt", "vtt", "ass", "ssa"];

/// 扫描媒体同目录、同主文件名（stem）的外挂字幕，按格式优先级与文件名排序。
pub fn scan_subtitles(media_path: &Path, item_id: &str) -> Vec<SubtitleTrack> {
    let Some(dir) = media_path.parent() else {
        return Vec::new();
    };
    let Some(stem) = media_path.file_stem().and_then(|s| s.to_str()) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(String, String, std::path::PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some((file_stem, ext)) = name.rsplit_once('.') else {
            continue;
        };
        let ext = ext.to_ascii_lowercase();
        if !SUBTITLE_EXTS.contains(&ext.as_str()) || !file_stem.eq_ignore_ascii_case(stem) {
            continue;
        }
        found.push((name.to_owned(), ext, path));
    }
    found.sort_by(|a, b| {
        let rank = |ext: &str| SUBTITLE_EXTS.iter().position(|e| *e == ext).unwrap_or(99);
        rank(&a.1).cmp(&rank(&b.1)).then_with(|| a.0.cmp(&b.0))
    });
    found
        .into_iter()
        .enumerate()
        .map(|(index, (label, format, _))| SubtitleTrack {
            index,
            label,
            language: "und".to_owned(),
            format,
            url: format!("/api/v1/items/{item_id}/subtitles/{index}"),
        })
        .collect()
}

/// 仅按扫描列表中的索引读取字幕，返回正文与 Content-Type。
pub fn read_subtitle(
    media_path: &Path,
    item_id: &str,
    index: usize,
) -> Result<(String, &'static str), AppError> {
    let tracks = scan_subtitles(media_path, item_id);
    let track = tracks
        .get(index)
        .ok_or_else(|| AppError::NotFound("字幕索引不存在".to_owned()))?;
    let path = media_path
        .parent()
        .ok_or_else(|| AppError::NotFound("字幕文件不存在".to_owned()))?
        .join(&track.label);
    let bytes =
        std::fs::read(&path).map_err(|_| AppError::NotFound("字幕文件已不存在".to_owned()))?;
    let raw = String::from_utf8_lossy(&bytes);
    if track.format == "srt" {
        Ok((srt_to_vtt(&raw), "text/vtt; charset=utf-8"))
    } else if track.format == "vtt" {
        Ok((raw.into_owned(), "text/vtt; charset=utf-8"))
    } else {
        Ok((raw.into_owned(), "text/plain; charset=utf-8"))
    }
}

/// SRT 转 WebVTT：补 WEBVTT 头，并只把时间轴行的逗号改为点号。
pub fn srt_to_vtt(raw: &str) -> String {
    let raw = raw.trim_start_matches('\u{feff}');
    let mut out = String::from("WEBVTT\n\n");
    for line in raw.lines() {
        if line.contains("-->") {
            out.push_str(&line.replace(',', "."));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod subtitle_tests {
    use super::*;

    #[test]
    fn converts_srt_timestamps_to_webvtt() {
        let srt = "\u{feff}1\n00:00:01,000 --> 00:00:03,500\n你好，世界\n";
        let vtt = srt_to_vtt(srt);
        assert!(vtt.starts_with("WEBVTT\n\n"));
        assert!(vtt.contains("00:00:01.000 --> 00:00:03.500"));
        assert!(vtt.contains("你好，世界"));
    }
}
