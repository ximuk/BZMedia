use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Movie,
    Episode,
}

/// 媒体条目的内部视图；转换为 Emby DTO 时不暴露宿主机路径。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaItem {
    pub id: String,
    pub library_id: String,
    pub library_name: String,
    pub kind: ItemKind,
    pub title: String,
    pub series_name: Option<String>,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub file_name: String,
    pub container: String,
    pub size: u64,
    pub tmdb_id: Option<u32>,
    pub run_time_ticks: Option<u64>,
    pub resolution: Option<String>,
    pub has_poster: bool,
    /// 刮削得到的简介；未刮削时为 None。
    pub overview: Option<String>,
    /// 元数据来源（local / tmdb）；未刮削时为 None。
    pub metadata_source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryInfo {
    pub id: String,
    pub name: String,
    pub kind: crate::config::LibraryKind,
    pub item_count: usize,
}

/// 索引内部条目，携带实际文件路径供流式播放使用。
#[derive(Debug, Clone)]
pub struct IndexedItem {
    pub item: MediaItem,
    pub path: PathBuf,
    pub poster_path: Option<PathBuf>,
}
