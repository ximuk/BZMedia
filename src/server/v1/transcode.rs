//! 转码状态、HLS 会话与外挂字幕接口（均需登录鉴权）。
use crate::{
    error::AppError,
    server::{stream, v1, AppState},
    service::{
        access::Auth,
        playback,
        transcode::{Profile, StartError},
    },
};
use axum::{
    body::{to_bytes, Body},
    extract::{Path, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use serde_json::{json, Value};
use std::sync::Arc;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/v1/transcode/status", get(status))
        .route("/api/v1/items/{itemId}/transcode", post(start))
        .route("/api/v1/transcode/{session}", delete(stop))
        .route("/api/v1/transcode/{session}/{file}", get(segment))
        .route("/api/v1/items/{itemId}/subtitles", get(subtitles))
        .route(
            "/api/v1/items/{itemId}/subtitles/{index}",
            get(subtitle_text),
        )
}

/// 转码不可用时返回 503 与明确中文提示。
fn unavailable(state: &Arc<AppState>) -> Response {
    let message = if state.config.transcode.enabled {
        "未检测到 ffmpeg，转码功能不可用，请使用直连播放"
    } else {
        "转码功能已在配置中禁用，请使用直连播放"
    };
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "TRANSCODE_UNAVAILABLE",
        message,
    )
}

fn error_response(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "error": { "code": code, "message": message } })),
    )
        .into_response()
}

/// 仅允许播放列表 index.m3u8 与分片 *.ts / *.m4s。
fn is_valid_hls_file(file: &str) -> bool {
    if file == "index.m3u8" {
        return true;
    }
    let Some((stem, ext)) = file.rsplit_once('.') else {
        return false;
    };
    let ext = ext.to_ascii_lowercase();
    if ext != "ts" && ext != "m4s" {
        return false;
    }
    !stem.is_empty()
        && !stem.contains("..")
        && stem
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

pub async fn status(_auth: Auth, State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(state.transcode.status(&state))
}

pub async fn start(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    request: Request,
) -> Result<Response, AppError> {
    if !state.transcode.available() {
        return Ok(unavailable(&state));
    }
    let source = v1::library_path(&state, &auth, &id)?;
    let body = to_bytes(request.into_body(), 64 * 1024)
        .await
        .map_err(|_| AppError::BadRequest("无法读取请求体".to_owned()))?;
    let profile = if body.is_empty() {
        Profile::Remux
    } else {
        let payload: Value = serde_json::from_slice(&body)
            .map_err(|_| AppError::BadRequest("请求体不是合法的 JSON".to_owned()))?;
        let name = payload
            .get("profile")
            .and_then(Value::as_str)
            .unwrap_or("remux");
        Profile::parse(name).ok_or_else(|| {
            AppError::BadRequest("不支持的转码档位，仅支持 remux / audio / h264".to_owned())
        })?
    };
    match state
        .transcode
        .start_session(state.clone(), &id, source, profile)
        .await
    {
        Ok(info) => Ok(Json(json!({
            "session_id": info.session_id,
            "playlist_url": info.playlist_url,
            "profile": info.profile,
        }))
        .into_response()),
        Err(StartError::Unavailable(msg)) => Ok(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "TRANSCODE_UNAVAILABLE",
            &msg,
        )),
        Err(StartError::LimitReached(max)) => Ok(error_response(
            StatusCode::CONFLICT,
            "TRANSCODE_LIMIT_REACHED",
            &format!("转码会话已达上限（{max}），请先停止已有会话"),
        )),
        Err(StartError::Failed(msg)) => Err(AppError::Internal(msg)),
    }
}

pub async fn stop(
    _auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(session): Path<String>,
) -> Result<Response, AppError> {
    if !state.transcode.available() {
        return Ok(unavailable(&state));
    }
    if !state.transcode.stop(&session, &state) {
        return Err(AppError::NotFound("转码会话不存在或已结束".to_owned()));
    }
    Ok(Json(json!({ "stopped": true, "session_id": session })).into_response())
}

pub async fn segment(
    _auth: Auth,
    State(state): State<Arc<AppState>>,
    Path((session, file)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    if !state.transcode.available() {
        return Ok(unavailable(&state));
    }
    if !is_valid_hls_file(&file) {
        return Err(AppError::BadRequest("非法的 HLS 文件名".to_owned()));
    }
    if state.transcode.session(&session, &state).is_none() {
        return Err(AppError::NotFound("转码会话不存在或已过期".to_owned()));
    }
    state.transcode.touch(&session);
    let dir = state
        .transcode
        .session_dir(&session)
        .ok_or_else(|| AppError::NotFound("转码会话不存在或已过期".to_owned()))?;
    let path = dir.join(&file);
    // 规范化后二次校验，杜绝通过会话文件访问目录外内容。
    let dir_canon = tokio::fs::canonicalize(&dir)
        .await
        .map_err(|_| AppError::NotFound("转码会话目录已清理".to_owned()))?;
    let file_canon = tokio::fs::canonicalize(&path)
        .await
        .map_err(|_| AppError::NotFound("HLS 文件尚不可用".to_owned()))?;
    if !file_canon.starts_with(&dir_canon) {
        return Err(AppError::Forbidden("禁止访问会话目录外文件".to_owned()));
    }
    if file == "index.m3u8" {
        let data = tokio::fs::read(&path)
            .await
            .map_err(|_| AppError::NotFound("播放列表尚不可用".to_owned()))?;
        return Response::builder()
            .status(StatusCode::OK)
            .header(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/vnd.apple.mpegurl; charset=utf-8"),
            )
            .header(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"))
            .body(Body::from(data))
            .map_err(|e| AppError::Internal(e.to_string()));
    }
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    let mut resp = stream::file_response(path, range).await?;
    if file.to_ascii_lowercase().ends_with(".m4s") {
        resp.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("video/iso.segment"),
        );
    }
    Ok(resp)
}

/// 扫描媒体同目录同文件名的外挂字幕。
pub async fn subtitles(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    let path = v1::library_path(&state, &auth, &id)?;
    Ok(Json(json!(playback::scan_subtitles(&path, &id))))
}

/// 按扫描索引返回字幕文本，srt 自动转换为 WebVTT。
pub async fn subtitle_text(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path((id, index)): Path<(String, String)>,
) -> Result<Response, AppError> {
    let index: usize = index
        .parse()
        .map_err(|_| AppError::BadRequest("字幕索引无效".to_owned()))?;
    let path = v1::library_path(&state, &auth, &id)?;
    let (content, mime) = playback::read_subtitle(&path, &id, index)?;
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, HeaderValue::from_static(mime))
        .header(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"))
        .body(Body::from(content))
        .map_err(|e| AppError::Internal(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hls_filename_whitelist() {
        assert!(is_valid_hls_file("index.m3u8"));
        assert!(is_valid_hls_file("segment_00001.ts"));
        assert!(is_valid_hls_file("seg-1.m4s"));
        assert!(!is_valid_hls_file("../index.m3u8"));
        assert!(!is_valid_hls_file("..\\secret.ts"));
        assert!(!is_valid_hls_file("evil.mp4"));
        assert!(!is_valid_hls_file("a/b.ts"));
    }

    #[test]
    fn routes_build_without_conflicts() {
        let _ = routes();
        let _ = crate::server::v1::routes();
    }
}
