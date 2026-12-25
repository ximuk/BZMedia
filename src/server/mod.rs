pub mod auth;
pub mod emby;
pub mod stream;
pub mod ui;

use crate::{config::Config, media::MediaIndex, state::RuntimeState};
use axum::{routing::get, Json, Router};
use serde_json::json;
use std::sync::{Arc, RwLock};

/// 所有处理器共享的应用状态。
pub struct AppState {
    pub config: Config,
    pub index: RwLock<MediaIndex>,
    pub runtime: RuntimeState,
}

pub fn router(state: Arc<AppState>) -> Router {
    let emby = emby::routes();
    Router::new()
        .merge(emby.clone())
        .nest("/emby", emby)
        .route("/health", get(health))
        .route("/admin", get(ui::admin_index))
        .route("/admin/", get(ui::admin_index))
        .nest("/admin", ui::admin_assets())
        .fallback(ui::static_files)
        .with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok" }))
}
