mod config;
mod error;
mod id;
mod media;
mod metadata;
mod metrics;
mod plugin;
mod server;
mod service;
mod state;

use crate::{config::Config, media::MediaIndex};
use std::sync::{atomic::AtomicBool, Arc, RwLock};

#[tokio::main]
async fn main() {
    let config_path = config::config_path_from_args();
    let mut config = match Config::load(&config_path) {
        Ok(config) => config,
        Err(err) => {
            eprintln!("[error] {err}");
            eprintln!("提示：请先复制 config.example.toml 为 config.toml");
            std::process::exit(1);
        }
    };

    let addr = format!("{}:{}", config.server.host, config.server.port);
    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("[error] 无法监听 {addr}: {err}");
            std::process::exit(1);
        }
    };

    let initial_libraries = config.libraries.clone();
    config.libraries.clear();
    let runtime = Arc::new(
        match state::RuntimeState::load(
            &config.server.data_dir,
            &config.auth,
            &initial_libraries,
            config.server.max_scan_history,
            config.server.max_playback_history,
        ) {
            Ok(runtime) => runtime,
            Err(err) => {
                eprintln!("[error] {err}");
                std::process::exit(1);
            }
        },
    );
    if let Err(err) = runtime.sync_auth_config(&mut config.auth) {
        eprintln!("[error] {err}");
        std::process::exit(1);
    }
    if let Some(extensions) = runtime.settings().scan_extensions {
        config.scan.extensions = extensions;
    }
    let libraries = runtime.libraries().unwrap_or_default();
    let transcode = Arc::new(service::transcode::TranscodeManager::new(
        &config.transcode,
        &config.server.data_dir,
    ));
    let host = plugin::host::PluginHost::new(config.server.data_dir.clone(), runtime.clone()).await;
    let state = Arc::new(server::AppState {
        config,
        index: RwLock::new(MediaIndex::default()),
        runtime,
        host,
        cancel_flag: Arc::new(AtomicBool::new(false)),
        bus: server::ws::channel(),
        transcode,
    });
    let metadata = state.metadata_service();
    println!("元数据来源：{}", metadata.providers().join(", "));
    let index = MediaIndex::scan_with(&state.scan_config(), &libraries, &metadata, false);
    let total: usize = index.all_items().count();
    *state.index.write().unwrap_or_else(|e| e.into_inner()) = index;
    println!("服务已启动：http://{addr}（兼容 API：http://{addr}/emby）");
    println!(
        "BZMedia 已索引 {} 个媒体库，共 {total} 个媒体文件",
        libraries.len()
    );

    crate::service::scheduler::start(state.clone());
    crate::service::watcher::start(state.clone());
    tokio::spawn(server::discovery::serve(state.clone()));
    if let Err(err) = axum::serve(listener, server::router(state))
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        eprintln!("[error] 服务异常退出：{err}");
        std::process::exit(1);
    }
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    println!("\n正在停止 BZMedia...");
}
