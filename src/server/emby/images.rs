use crate::{
    error::AppError,
    server::{auth::Auth, stream, AppState},
};
use axum::{
    extract::{Path, State},
    response::Response,
};
use std::sync::Arc;

pub async fn get_image(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path((id, image_type)): Path<(String, String)>,
) -> Result<Response, AppError> {
    let kind = image_type.to_ascii_lowercase();
    if !matches!(kind.as_str(), "primary" | "backdrop" | "thumb") {
        return Err(AppError::NotFound("不支持的图片类型".to_owned()));
    }
    let path = {
        let index = state
            .index
            .read()
            .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
        let indexed = index
            .get(&id)
            .ok_or_else(|| AppError::NotFound("封面不存在".to_owned()))?;
        if !auth.can_see_library(&indexed.item.library_id) {
            return Err(AppError::Forbidden("无权访问该媒体封面".to_owned()));
        }
        indexed
            .poster_path
            .clone()
            .ok_or_else(|| AppError::NotFound("封面不存在".to_owned()))?
    };
    stream::image_response(path).await
}
