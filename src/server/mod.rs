//! HTTP 适配层：/api/v1 轻量接口、/emby 兼容层与静态前端托管。

pub mod emby;
pub mod stream;
pub mod ui;
pub mod v1;

use crate::state::RuntimeState;
use axum::{routing::get, Router};
use std::sync::{Arc, RwLock};

pub struct AppState {
    pub config: crate::config::Config,
    pub index: RwLock<crate::media::MediaIndex>,
    pub runtime: RuntimeState,
}

pub fn router(state: Arc<AppState>) -> Router {
    let compat = emby::routes();
    Router::new()
        .merge(v1::routes())
        .merge(compat.clone())
        .nest("/emby", compat)
        .route("/health", get(v1::health::probe))
        .nest("/admin", ui::admin_assets())
        .fallback(ui::static_files)
        .with_state(state)
}
