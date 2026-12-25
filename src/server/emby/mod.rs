pub mod admin;
pub mod dto;
pub mod images;
pub mod items;
pub mod libraries;
pub mod library;
pub mod sessions;
pub mod system;
pub mod users;
pub mod videos;

use crate::server::AppState;
use axum::{
    routing::{get, post},
    Router,
};
use std::sync::Arc;

/// Emby 核心子集路由，同时挂载在 / 与 /emby 下。
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/System/Info/Public", get(system::info_public))
        .route("/System/Info", get(system::info))
        .route("/System/Scan", post(system::scan))
        .route("/System/Scans", get(system::scan_history))
        .route("/System/PlaybackHistory", get(system::playback_history))
        .route("/System/Dashboard", get(admin::dashboard))
        .route("/System/DirectoryBrowse", get(admin::directory_browse))
        .route("/Users/Public", get(users::public))
        .route("/Users", get(users::all).post(users::create))
        .route(
            "/Users/{UserId}",
            get(users::by_id).put(users::update).delete(users::delete),
        )
        .route("/Users/AuthenticateByName", post(users::authenticate))
        .route("/Sessions/Logout", post(sessions::logout))
        .route("/Sessions/Playing", post(sessions::playing))
        .route("/Sessions/Playing/Progress", post(sessions::progress))
        .route("/Sessions/Playing/Stopped", post(sessions::stopped))
        .route("/Library/MediaFolders", get(library::media_folders))
        .route(
            "/Library/Libraries",
            get(libraries::list).post(libraries::create),
        )
        .route(
            "/Library/Libraries/{Id}",
            axum::routing::put(libraries::update).delete(libraries::delete),
        )
        .route(
            "/Library/VirtualFolders/Query",
            get(library::virtual_folders_query),
        )
        .route("/Users/{UserId}/Views", get(library::views))
        .route("/Items", get(items::get_items))
        .route("/Users/{UserId}/Items", get(items::get_user_items))
        .route("/Items/{Id}", get(items::get_item))
        .route("/Users/{UserId}/Items/{Id}", get(items::get_user_item))
        .route("/Items/{Id}/Images/{ImageType}", get(images::get_image))
        .route("/Videos/{Id}/stream", get(videos::video_stream))
        .route(
            "/Videos/{Id}/stream.{Container}",
            get(videos::stream_with_container),
        )
        .route("/Items/{Id}/Download", get(videos::download))
}
