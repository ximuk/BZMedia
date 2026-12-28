//! HTTP 适配层：/api/v1 轻量接口、/emby 兼容层与静态前端托管。

pub mod discovery;
pub mod emby;
pub mod stream;
pub mod ui;
pub mod v1;
pub mod ws;

use crate::{plugin::host::PluginHost, state::RuntimeState};
use axum::{routing::get, Router};
use serde_json::Value;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, RwLock,
};

pub struct AppState {
    pub config: crate::config::Config,
    pub index: RwLock<crate::media::MediaIndex>,
    pub runtime: Arc<RuntimeState>,
    pub host: Arc<PluginHost>,
    /// 原子取消标志：cancel_job 置位后扫描/刮削立即中止。
    pub cancel_flag: Arc<AtomicBool>,
    /// WebSocket 实时事件总线。
    pub bus: ws::WsBus,
    /// 可选 ffmpeg 基础转码会话管理。
    pub transcode: Arc<crate::service::transcode::TranscodeManager>,
}

impl AppState {
    /// 组装内置元数据提供器与已启用的 metadata 插件。
    pub fn metadata_service(&self) -> crate::metadata::MetadataService {
        let mut service = crate::metadata::MetadataService::from_config(&self.scan_config());
        for provider in self.host.metadata_providers() {
            service.add_provider(provider);
        }
        service
    }

    /// 异步分发事件给所有已订阅并启用的通知目的地（失败静默降级并记审计）。
    pub fn emit(&self, event: &str, data: Value) {
        let _ = self.bus.send(ws::WsEvent {
            event: event.to_owned(),
            data: data.clone(),
        });
        self.host.dispatch_event(event, data, "BZMedia");
    }

    pub fn begin_cancellable(&self) {
        self.cancel_flag.store(false, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel_flag.load(Ordering::SeqCst)
    }

    /// 返回本次扫描应使用的扩展名：管理端运行期设置优先于 config.toml。
    pub fn scan_config(&self) -> crate::config::Config {
        let mut config = self.config.clone();
        let settings = self.runtime.settings();
        if let Some(extensions) = settings.scan_extensions {
            config.scan.extensions = extensions;
        }
        if let Some(enabled) = settings.metadata_local_nfo {
            config.metadata.local_nfo = enabled;
        }
        if let Some(enabled) = settings.metadata_tmdb_enabled {
            config.metadata.tmdb.enabled = enabled;
        }
        if let Some(key) = settings.metadata_tmdb_api_key {
            config.metadata.tmdb.api_key = key;
        }
        config
    }
}

pub fn router(state: Arc<AppState>) -> Router {
    let compat = emby::routes();
    Router::new()
        .merge(v1::routes())
        .merge(ws::routes())
        .merge(compat.clone())
        .nest("/emby", compat)
        .route("/health", get(v1::health::probe))
        .nest("/admin", ui::admin_assets())
        .fallback(ui::static_files)
        .with_state(state)
}
