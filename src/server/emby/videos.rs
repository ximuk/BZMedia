use crate::{
    error::AppError,
    server::{auth::Auth, stream, AppState},
};
use axum::{
    extract::{Path, State},
    http::{header, HeaderMap},
    response::Response,
};
use std::{path::PathBuf, sync::Arc};

fn lookup(auth: &Auth, state: &Arc<AppState>, id: &str) -> Result<PathBuf, AppError> {
    let index = state
        .index
        .read()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    let indexed = index
        .get(id)
        .ok_or_else(|| AppError::NotFound("媒体条目不存在".to_owned()))?;
    if !auth.can_see_library(&indexed.item.library_id) {
        return Err(AppError::Forbidden("无权播放该媒体".to_owned()));
    }
    Ok(indexed.path.clone())
}

pub async fn video_stream(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let path = lookup(&auth, &state, &id)?;
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    stream::file_response(path, range).await
}

pub async fn stream_with_container(
    auth: Auth,
    state: State<Arc<AppState>>,
    Path((id, _container)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    video_stream(auth, state, Path(id), headers).await
}

pub async fn download(
    auth: Auth,
    state: State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    video_stream(auth, state, Path(id), headers).await
}
