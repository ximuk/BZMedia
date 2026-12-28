pub mod model;
pub mod naming;
pub mod strm;
pub mod tech;

use crate::{config::Config, metadata::MetadataService, state::LibraryConfig};
use model::{IndexedItem, ItemKind, LibraryInfo, MediaItem};
use std::{
    cmp::Ordering,
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering as AtomicOrdering},
};

pub struct MediaLibrary {
    pub info: LibraryInfo,
    pub items: Vec<IndexedItem>,
}

/// 内存媒体索引：启动时构建，可通过 POST /emby/System/Scan 手动重建。
#[derive(Default)]
pub struct MediaIndex {
    pub libraries: Vec<MediaLibrary>,
    by_id: HashMap<String, (usize, usize)>,
}

impl MediaIndex {
    #[allow(dead_code)]
    pub fn scan(config: &Config, libraries: &[LibraryConfig]) -> Self {
        let metadata = MetadataService::from_config(config);
        Self::scan_with(config, libraries, &metadata, false)
    }

    /// 可指定元数据服务与是否强制忽略在线缓存的扫描入口。
    pub fn scan_with(
        config: &Config,
        libraries: &[LibraryConfig],
        metadata: &MetadataService,
        force: bool,
    ) -> Self {
        Self::scan_with_cancel(config, libraries, metadata, force, None)
    }

    /// 支持原子取消标志的扫描入口：标志置位后立即中止遍历。
    pub fn scan_with_cancel(
        config: &Config,
        libraries: &[LibraryConfig],
        metadata: &MetadataService,
        force: bool,
        cancel: Option<&AtomicBool>,
    ) -> Self {
        let mut result = Vec::with_capacity(libraries.len());
        let mut by_id = HashMap::new();

        for (lib_idx, lib) in libraries.iter().enumerate() {
            if cancel.is_some_and(|c| c.load(AtomicOrdering::SeqCst)) {
                break;
            }
            let lib_id = library_id(lib);
            let mut items = Vec::new();
            for root in &lib.paths {
                if cancel.is_some_and(|c| c.load(AtomicOrdering::SeqCst)) {
                    break;
                }
                let mut root_items = Vec::new();
                walk(
                    root,
                    root,
                    lib,
                    &config.scan.extensions,
                    metadata,
                    force,
                    &mut root_items,
                    cancel,
                );
                items.append(&mut root_items);
            }
            items.sort_by(|a, b| compare_items(&a.item, &b.item));

            for (item_idx, indexed) in items.iter().enumerate() {
                by_id.insert(indexed.item.id.clone(), (lib_idx, item_idx));
            }
            result.push(MediaLibrary {
                info: LibraryInfo {
                    id: lib_id,
                    name: lib.name.clone(),
                    kind: lib.kind,
                    item_count: items.len(),
                },
                items,
            });
        }

        Self {
            libraries: result,
            by_id,
        }
    }

    pub fn library_info(&self) -> Vec<LibraryInfo> {
        self.libraries.iter().map(|l| l.info.clone()).collect()
    }

    pub fn get_library(&self, id: &str) -> Option<&MediaLibrary> {
        self.libraries.iter().find(|l| l.info.id == id)
    }

    pub fn get(&self, id: &str) -> Option<&IndexedItem> {
        let (l, i) = self.by_id.get(id)?;
        self.libraries.get(*l)?.items.get(*i)
    }

    pub fn all_items(&self) -> impl Iterator<Item = &IndexedItem> {
        self.libraries.iter().flat_map(|l| l.items.iter())
    }

    /// 按 Emby 的 ParentId / SearchTerm / IncludeItemTypes 等条件筛选并分页。
    /// `allowed` 为当前账号可见的媒体库 ID；查询时先按账号过滤再筛选分页。
    #[allow(dead_code)]
    pub fn query(
        &self,
        parent_id: Option<&str>,
        search_term: Option<&str>,
        include_types: Option<&str>,
        allowed: &[String],
        start_index: usize,
        limit: usize,
    ) -> (Vec<MediaItem>, usize) {
        let mut items: Vec<MediaItem> = match parent_id {
            Some(id) => self
                .get_library(id)
                .map(|lib| lib.items.iter().map(|i| i.item.clone()).collect())
                .unwrap_or_default(),
            None => self.all_items().map(|i| i.item.clone()).collect(),
        };
        items.retain(|item| allowed.iter().any(|id| id == &item.library_id));

        if let Some(term) = search_term.map(str::trim).filter(|s| !s.is_empty()) {
            let needle = term.to_lowercase();
            items.retain(|item| {
                item.title.to_lowercase().contains(&needle)
                    || item.file_name.to_lowercase().contains(&needle)
                    || item
                        .series_name
                        .as_deref()
                        .is_some_and(|s| s.to_lowercase().contains(&needle))
            });
        }

        if let Some(types) = include_types {
            let wanted: Vec<&str> = types.split(',').map(str::trim).collect();
            items.retain(|item| {
                wanted.iter().any(|t| {
                    t.eq_ignore_ascii_case("movie") && item.kind == ItemKind::Movie
                        || t.eq_ignore_ascii_case("episode") && item.kind == ItemKind::Episode
                })
            });
        }

        let total = items.len();
        let page = items.into_iter().skip(start_index).take(limit).collect();
        (page, total)
    }
}

pub fn library_id(lib: &crate::state::LibraryConfig) -> String {
    let paths = lib
        .paths
        .iter()
        .map(|p| p.to_string_lossy())
        .collect::<Vec<_>>()
        .join("|");
    crate::id::stable_guid(&format!("bzmedia-lib:{}:{}", lib.name, paths))
}

fn compare_items(a: &MediaItem, b: &MediaItem) -> Ordering {
    a.title
        .to_lowercase()
        .cmp(&b.title.to_lowercase())
        .then(a.year.cmp(&b.year))
        .then(a.season.cmp(&b.season))
        .then(a.episode.cmp(&b.episode))
        .then(a.file_name.cmp(&b.file_name))
}

#[allow(clippy::too_many_arguments)]
fn walk(
    dir: &Path,
    lib_root: &Path,
    lib: &LibraryConfig,
    extensions: &[String],
    metadata: &MetadataService,
    force: bool,
    out: &mut Vec<IndexedItem>,
    cancel: Option<&AtomicBool>,
) {
    if cancel.is_some_and(|c| c.load(AtomicOrdering::SeqCst)) {
        return;
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            eprintln!("[warn] 无法读取目录 {}: {e}", dir.display());
            return;
        }
    };

    for entry in entries.flatten() {
        if cancel.is_some_and(|c| c.load(AtomicOrdering::SeqCst)) {
            return;
        }
        // 使用 file_type 而非 is_dir，避免跟随符号链接形成循环。
        let file_type = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => continue,
        };
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            walk(
                &path, lib_root, lib, extensions, metadata, force, out, cancel,
            );
        } else if file_type.is_file() {
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !extensions
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(ext))
            {
                continue;
            }
            if let Some(indexed) = build_item(&path, lib_root, lib, extensions, metadata, force) {
                out.push(indexed);
            }
        }
    }
}

fn build_item(
    path: &Path,
    root: &Path,
    lib: &LibraryConfig,
    extensions: &[String],
    metadata: &MetadataService,
    force: bool,
) -> Option<IndexedItem> {
    let file_name = path.file_name()?.to_str()?.to_owned();
    let stem = path.file_stem()?.to_str()?;
    let parent_hint = path.parent()?.file_name().and_then(|n| n.to_str());
    let series = find_series_dir(path, root);
    let parsed = naming::parse_with_series(
        stem,
        series.as_ref().map(|(_, info)| info),
        parent_hint,
        lib.kind,
    );

    let relative = path
        .strip_prefix(root)
        .ok()?
        .to_string_lossy()
        .replace('\\', "/");
    let lib_id = library_id(lib);
    let id_seed = if lib.paths.len() > 1 {
        format!("{lib_id}:{}:{relative}", root.to_string_lossy())
    } else {
        format!("{lib_id}:{relative}")
    };
    let id = crate::id::stable_guid(&format!("bzmedia-item:{id_seed}"));
    let container = path.extension()?.to_str()?.to_ascii_lowercase();
    // .strm 指针文件：仅索引目标有效且未越出本媒体库的条目。
    let size = if container == "strm" {
        match strm::resolve(path, &lib.paths, extensions) {
            Some(strm::StrmTarget::Local(target)) => {
                fs::metadata(&target).map(|m| m.len()).unwrap_or(0)
            }
            Some(strm::StrmTarget::Remote(_)) => fs::metadata(path).map(|m| m.len()).unwrap_or(0),
            None => return None,
        }
    } else {
        fs::metadata(path).ok()?.len()
    };
    // Emby 的 <stem>-mediainfo.json 记录了远程媒体的真实大小与时长。
    let tech = tech::read_sidecar(path);
    let size = tech.as_ref().and_then(|t| t.size).unwrap_or(size);
    let run_time_ticks = tech.as_ref().and_then(|t| t.run_time_ticks);
    let resolution = tech.and_then(|t| t.resolution);
    let mut poster_path = find_poster(
        path,
        extensions,
        series.as_ref().map(|(dir, _)| dir.as_path()),
    );
    let has_episode =
        lib.kind.parse_episodes() && parsed.season.is_some() && parsed.episode.is_some();
    let tmdb_id = series.as_ref().and_then(|(_, info)| info.tmdb_id);

    let series_name = has_episode.then(|| parsed.title.clone());
    let title = if has_episode {
        format!("S{:02}E{:02}", parsed.season?, parsed.episode?)
    } else {
        parsed.title
    };

    let mut item = MediaItem {
        id,
        library_id: lib_id,
        library_name: lib.name.clone(),
        kind: if has_episode {
            ItemKind::Episode
        } else {
            ItemKind::Movie
        },
        title,
        series_name,
        year: parsed.year,
        season: parsed.season,
        episode: parsed.episode,
        file_name,
        container,
        size,
        tmdb_id,
        run_time_ticks,
        resolution,
        has_poster: poster_path.is_some(),
        overview: None,
        metadata_source: None,
    };
    metadata.apply(&mut item, path, &mut poster_path, force);

    Some(IndexedItem {
        item,
        path: path.to_path_buf(),
        poster_path,
    })
}

fn find_series_dir(path: &Path, root: &Path) -> Option<(PathBuf, naming::SeriesInfo)> {
    let mut current = path.parent();
    while let Some(dir) = current {
        if dir == root {
            break;
        }
        if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
            if let Some(info) = naming::parse_series_dir(name) {
                return Some((dir.to_path_buf(), info));
            }
        }
        current = dir.parent();
    }
    None
}

fn find_poster(video: &Path, extensions: &[String], series_dir: Option<&Path>) -> Option<PathBuf> {
    let mut dirs = vec![video.parent()?];
    if let Some(dir) = series_dir {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    let stem = video.file_stem()?.to_str()?;
    const NAMES: &[&str] = &[
        "poster.jpg",
        "poster.png",
        "poster.webp",
        "folder.jpg",
        "folder.png",
        "folder.webp",
    ];
    for dir in dirs {
        for name in NAMES {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        for ext in extensions
            .iter()
            .filter(|e| matches!(e.as_str(), "jpg" | "jpeg" | "png" | "webp"))
        {
            let candidate = dir.join(format!("{stem}.{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}
