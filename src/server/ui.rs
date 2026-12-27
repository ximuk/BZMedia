use crate::{error::AppError, server::AppState};
use axum::{
    body::Body,
    extract::State,
    http::{header, StatusCode, Uri},
    response::Response,
    routing::get,
    Router,
};
use std::{
    path::{Component, Path},
    sync::Arc,
};

#[allow(dead_code)]
const FALLBACK_HTML: &str = r#"<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8"><title>BZMedia</title></head>
<body style="font:15px system-ui;background:#0f1115;color:#e8ebf0;padding:40px">
<h1>BZMedia 服务已运行</h1>
<p>尚未找到前端构建产物 web/dist/index.html。请在 web/ 目录执行 <code>npm install && npm run build</code> 后刷新页面，或在 config.toml 中通过 <code>[server] web_dir</code> 指定前端目录。</p>
<p>BZMedia API 已挂载在 <code>/emby</code> 路径下，管理端位于 <code>/admin</code>。</p>
</body></html>"#;

/// 管理端独立静态资源路由（/admin/*），与观影前端互不干扰。
pub fn admin_assets() -> Router<Arc<AppState>> {
    Router::new().fallback(get(admin_files))
}

fn admin_root(state: &Arc<AppState>) -> &Path {
    if state.config.server.admin_dir.join("index.html").is_file() {
        &state.config.server.admin_dir
    } else {
        &state.config.server.web_dir
    }
}

pub async fn admin_index(State(state): State<Arc<AppState>>) -> Result<Response, AppError> {
    serve_from(admin_root(&state), "index.html", true).await
}

async fn admin_files(State(state): State<Arc<AppState>>, uri: Uri) -> Result<Response, AppError> {
    let rel = uri.path().trim_start_matches('/');
    if rel.is_empty() {
        return admin_index(State(state)).await;
    }
    serve_from(admin_root(&state), rel, false).await
}

/// 托管 Vue 构建产物；未构建时返回内置提示页。
pub async fn static_files(
    State(state): State<Arc<AppState>>,
    uri: Uri,
) -> Result<Response, AppError> {
    let rel = uri.path().trim_start_matches('/');
    if rel.is_empty() {
        return serve_from(&state.config.server.web_dir, "index.html", true).await;
    }
    serve_from(&state.config.server.web_dir, rel, false).await
}

async fn serve_from(root: &Path, rel: &str, fallback: bool) -> Result<Response, AppError> {
    if rel.contains('\\')
        || Path::new(rel)
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(AppError::BadRequest("非法路径".to_owned()));
    }
    let file = root.join(rel);
    if file.is_file() {
        let data = tokio::fs::read(&file)
            .await
            .map_err(|_| AppError::Internal("无法读取静态资源".to_owned()))?;
        return html_or_asset(&file, data);
    }
    if fallback || !Path::new(rel).extension().is_some() {
        let index = root.join("index.html");
        if index.is_file() {
            let data = tokio::fs::read(&index)
                .await
                .map_err(|_| AppError::Internal("无法读取前端入口".to_owned()))?;
            return html_or_asset(&index, data);
        }
    }
    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .body(Body::from("未找到静态资源"))
        .map_err(|e| AppError::Internal(e.to_string()))
}

fn html_or_asset(file: &Path, data: Vec<u8>) -> Result<Response, AppError> {
    // HTML 入口禁止缓存，避免前端更新后浏览器继续使用旧 JS；Vite 带哈希资源可长期缓存。
    let cache_control = if file.extension().and_then(|e| e.to_str()) == Some("html") {
        "no-cache"
    } else if file.to_string_lossy().contains("assets") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, crate::server::stream::mime_for(file))
        .header(header::CONTENT_LENGTH, data.len().to_string())
        .header(header::CACHE_CONTROL, cache_control)
        .body(Body::from(data))
        .map_err(|e| AppError::Internal(e.to_string()))
}
