//! 元数据刮削层：以 MetadataProvider 抽象隔离本地文件与在线数据源。
//! 默认仅启用零依赖的本地 .nfo/.meta.json；TMDB 需显式配置且默认关闭。

pub mod local;
pub mod tmdb;

use crate::{
    config::Config,
    media::model::{ItemKind, MediaItem},
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 单次刮削结果；未填字段保留原有文件名解析值。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Metadata {
    pub title: Option<String>,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub overview: Option<String>,
    pub poster: Option<PathBuf>,
    pub source: String,
}

impl Metadata {
    pub fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.year.is_none()
            && self.season.is_none()
            && self.episode.is_none()
            && self.overview.is_none()
            && self.poster.is_none()
    }
}

/// 传给数据源的查询线索；不暴露宿主机路径的展示字段。
pub struct MetadataHint<'a> {
    pub title: &'a str,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub is_episode: bool,
    pub media_path: &'a Path,
    /// 为 true 时忽略在线缓存重新请求。
    pub force: bool,
}

pub trait MetadataProvider: Send + Sync {
    fn name(&self) -> &str;
    fn lookup(&self, hint: &MetadataHint<'_>) -> Option<Metadata>;
}

/// 按优先级依次尝试各数据源；本地命中即止，避免无谓联网。
pub struct MetadataService {
    providers: Vec<Box<dyn MetadataProvider>>,
}

impl MetadataService {
    pub fn from_config(config: &Config) -> Self {
        let mut providers: Vec<Box<dyn MetadataProvider>> = Vec::new();
        if config.metadata.local_nfo {
            providers.push(Box::new(local::LocalProvider));
        }
        if config.metadata.tmdb.enabled && !config.metadata.tmdb.api_key.trim().is_empty() {
            match tmdb::TmdbProvider::new(&config.metadata.tmdb, &config.server.data_dir) {
                Ok(provider) => providers.push(Box::new(provider)),
                Err(err) => eprintln!("[warn] TMDB 刮削器初始化失败：{err}"),
            }
        }
        Self { providers }
    }

    /// 追加一个运行期数据源（例如已启用的 metadata 插件）。
    pub fn add_provider(&mut self, provider: Box<dyn MetadataProvider>) {
        self.providers.push(provider);
    }

    pub fn providers(&self) -> Vec<String> {
        self.providers.iter().map(|p| p.name().to_owned()).collect()
    }

    /// 将命中的元数据合并到条目；返回是否至少有一个数据源命中。
    pub fn apply(
        &self,
        item: &mut MediaItem,
        media_path: &Path,
        poster_path: &mut Option<PathBuf>,
        force: bool,
    ) -> bool {
        let title = if item.kind == ItemKind::Episode {
            item.series_name
                .clone()
                .unwrap_or_else(|| item.title.clone())
        } else {
            item.title.clone()
        };
        let hint = MetadataHint {
            title: &title,
            year: item.year,
            season: item.season,
            episode: item.episode,
            is_episode: item.kind == ItemKind::Episode,
            media_path,
            force,
        };
        for provider in &self.providers {
            let Some(meta) = provider.lookup(&hint) else {
                continue;
            };
            if meta.is_empty() {
                continue;
            }
            if let Some(title) = meta.title.filter(|s| !s.trim().is_empty()) {
                if hint.is_episode {
                    item.series_name = Some(title);
                } else {
                    item.title = title;
                }
            }
            if meta.year.is_some() {
                item.year = meta.year;
            }
            if meta.season.is_some() {
                item.season = meta.season;
            }
            if meta.episode.is_some() {
                item.episode = meta.episode;
            }
            if let Some(overview) = meta.overview.filter(|s| !s.trim().is_empty()) {
                item.overview = Some(overview);
            }
            if let Some(poster) = meta.poster.filter(|p| p.is_file()) {
                *poster_path = Some(poster);
            }
            item.has_poster = poster_path.is_some();
            item.metadata_source = Some(provider.name().to_owned());
            return true;
        }
        false
    }
}
