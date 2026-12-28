pub mod model;
pub mod naming;
pub mod strm;
pub mod tech;

use crate::{config::Config, metadata::MetadataService, state::LibraryConfig};
use model::{IndexedItem, ItemKind, LibraryInfo, MediaItem};
use rusqlite::{params, OptionalExtension};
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
        if !force {
            let sig = Self::signature(config, libraries);
            if let Some(cached) = Self::load_from_db(&config.server.data_dir, &sig) {
                return cached;
            }
        }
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

        let index = Self {
            libraries: result,
            by_id,
        };
        let sig = Self::signature(config, libraries);
        if let Err(err) = index.save_to_db(&config.server.data_dir, &sig) {
            eprintln!("[BZMedia] 媒体索引持久化失败: {err}");
        }
        index
    }

    /// 计算索引缓存签名：扫描扩展名、元数据配置或媒体库列表变化即失效。
    pub fn signature(config: &Config, libraries: &[LibraryConfig]) -> String {
        format!(
            "v1|{:?}|{:?}|{:?}|{:?}",
            config.scan.extensions, config.metadata.local_nfo, config.metadata.tmdb, libraries
        )
    }

    /// 从 SQLite 加载媒体索引缓存，避免每次启动全量遍历磁盘。
    pub fn load_from_db(dir: &Path, signature: &str) -> Option<Self> {
        crate::state::with_db_at(dir, |conn| {
            let stored: Option<String> = conn
                .query_row(
                    "SELECT value FROM state_kv WHERE key = 'media_index_signature'",
                    [],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| format!("读取媒体索引签名失败: {e}"))?;
            if stored.as_deref() != Some(signature) {
                return Ok(None);
            }
            let mut stmt = conn
                .prepare("SELECT id, info_json FROM media_libraries ORDER BY ord")
                .map_err(|e| format!("准备读取媒体库缓存失败: {e}"))?;
            let lib_rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(|e| format!("读取媒体库缓存失败: {e}"))?;
            let mut libs: Vec<MediaLibrary> = Vec::new();
            for row in lib_rows {
                let (_id, info_json) = row.map_err(|e| format!("读取媒体库缓存行失败: {e}"))?;
                let info: LibraryInfo = serde_json::from_str(&info_json)
                    .map_err(|e| format!("解析媒体库缓存失败: {e}"))?;
                libs.push(MediaLibrary {
                    info,
                    items: Vec::new(),
                });
            }
            drop(stmt);
            let mut stmt = conn
                .prepare(
                    "SELECT library_id, item_json, path, poster_path FROM media_items ORDER BY library_id, ord",
                )
                .map_err(|e| format!("准备读取媒体条目缓存失败: {e}"))?;
            let item_rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                    ))
                })
                .map_err(|e| format!("读取媒体条目缓存失败: {e}"))?;
            for row in item_rows {
                let (lib_id, item_json, path, poster) =
                    row.map_err(|e| format!("读取媒体条目缓存行失败: {e}"))?;
                let item: MediaItem = serde_json::from_str(&item_json)
                    .map_err(|e| format!("解析媒体条目缓存失败: {e}"))?;
                if let Some(lib) = libs.iter_mut().find(|l| l.info.id == lib_id) {
                    lib.items.push(IndexedItem {
                        item,
                        path: PathBuf::from(path),
                        poster_path: poster.map(PathBuf::from),
                    });
                }
            }
            let mut index = Self {
                libraries: libs,
                by_id: HashMap::new(),
            };
            index.rebuild_by_id();
            Ok(Some(index))
        })
        .ok()
        .flatten()
    }

    /// 全量保存媒体索引到 SQLite（单事务替换，确保断电不产生半索引）。
    pub fn save_to_db(&self, dir: &Path, signature: &str) -> Result<(), String> {
        crate::state::with_db_at(dir, |conn| {
            let tx = conn
                .transaction()
                .map_err(|e| format!("开启媒体索引事务失败: {e}"))?;
            tx.execute("DELETE FROM media_libraries", [])
                .map_err(|e| format!("清理媒体库缓存失败: {e}"))?;
            tx.execute("DELETE FROM media_items", [])
                .map_err(|e| format!("清理媒体条目缓存失败: {e}"))?;
            {
                let mut lib_stmt = tx
                    .prepare("INSERT INTO media_libraries (id, info_json, ord) VALUES (?1, ?2, ?3)")
                    .map_err(|e| format!("准备写入媒体库缓存失败: {e}"))?;
                let mut item_stmt = tx
                    .prepare(
                        "INSERT INTO media_items (id, library_id, item_json, path, poster_path, ord) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    )
                    .map_err(|e| format!("准备写入媒体条目缓存失败: {e}"))?;
                for (lib_ord, lib) in self.libraries.iter().enumerate() {
                    let info_json = serde_json::to_string(&lib.info)
                        .map_err(|e| format!("序列化媒体库信息失败: {e}"))?;
                    lib_stmt
                        .execute(params![lib.info.id, info_json, lib_ord as i64])
                        .map_err(|e| format!("写入媒体库缓存失败: {e}"))?;
                    for (ord, indexed) in lib.items.iter().enumerate() {
                        let item_json = serde_json::to_string(&indexed.item)
                            .map_err(|e| format!("序列化媒体条目失败: {e}"))?;
                        item_stmt
                            .execute(params![
                                indexed.item.id,
                                lib.info.id,
                                item_json,
                                indexed.path.to_string_lossy().as_ref(),
                                indexed
                                    .poster_path
                                    .as_ref()
                                    .map(|p| p.to_string_lossy().into_owned()),
                                ord as i64,
                            ])
                            .map_err(|e| format!("写入媒体条目缓存失败: {e}"))?;
                    }
                }
            }
            tx.execute(
                "INSERT OR REPLACE INTO state_kv (key, value) VALUES ('media_index_signature', ?1)",
                params![signature],
            )
            .map_err(|e| format!("写入媒体索引签名失败: {e}"))?;
            tx.commit()
                .map_err(|e| format!("提交媒体索引事务失败: {e}"))
        })
    }

    /// 增量替换单个媒体库的缓存条目，供 watcher 局部重扫后调用。
    pub fn save_library_to_db(
        &self,
        dir: &Path,
        library_id: &str,
        ord: usize,
    ) -> Result<(), String> {
        let Some(lib) = self.get_library(library_id) else {
            return Ok(());
        };
        crate::state::with_db_at(dir, |conn| {
            let tx = conn
                .transaction()
                .map_err(|e| format!("开启媒体索引事务失败: {e}"))?;
            tx.execute(
                "DELETE FROM media_items WHERE library_id = ?1",
                params![library_id],
            )
            .map_err(|e| format!("清理媒体库条目失败: {e}"))?;
            {
                let mut stmt = tx
                    .prepare(
                        "INSERT INTO media_items (id, library_id, item_json, path, poster_path, ord) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    )
                    .map_err(|e| format!("准备写入媒体条目失败: {e}"))?;
                for (item_ord, indexed) in lib.items.iter().enumerate() {
                    let item_json = serde_json::to_string(&indexed.item)
                        .map_err(|e| format!("序列化媒体条目失败: {e}"))?;
                    stmt.execute(params![
                        indexed.item.id,
                        library_id,
                        item_json,
                        indexed.path.to_string_lossy().as_ref(),
                        indexed
                            .poster_path
                            .as_ref()
                            .map(|p| p.to_string_lossy().into_owned()),
                        item_ord as i64,
                    ])
                    .map_err(|e| format!("写入媒体条目失败: {e}"))?;
                }
            }
            let info_json = serde_json::to_string(&lib.info)
                .map_err(|e| format!("序列化媒体库信息失败: {e}"))?;
            tx.execute(
                "INSERT OR REPLACE INTO media_libraries (id, info_json, ord) VALUES (?1, ?2, ?3)",
                params![library_id, info_json, ord as i64],
            )
            .map_err(|e| format!("写入媒体库信息失败: {e}"))?;
            tx.commit()
                .map_err(|e| format!("提交媒体索引事务失败: {e}"))
        })
    }

    /// 增量更新后重建 id 映射与条目计数。
    pub fn rebuild_by_id(&mut self) {
        self.by_id.clear();
        for (lib_idx, lib) in self.libraries.iter_mut().enumerate() {
            lib.info.item_count = lib.items.len();
            for (item_idx, indexed) in lib.items.iter().enumerate() {
                self.by_id
                    .insert(indexed.item.id.clone(), (lib_idx, item_idx));
            }
        }
    }

    /// 扫描单个子目录（供 watcher 增量更新复用同一套媒体识别逻辑）。
    /// `lib_root` 必须是媒体库根路径，保证生成相对路径与 item id 同全量扫描一致。
    pub fn scan_directory(
        dir: &Path,
        lib_root: &Path,
        lib: &LibraryConfig,
        extensions: &[String],
        metadata: &MetadataService,
        force: bool,
    ) -> Vec<IndexedItem> {
        let mut items = Vec::new();
        walk(
            dir, lib_root, lib, extensions, metadata, force, &mut items, None,
        );
        items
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

pub(crate) fn compare_items(a: &MediaItem, b: &MediaItem) -> Ordering {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::LibraryKind;

    #[test]
    fn caches_and_incremental_updates_index_in_sqlite() {
        let nonce = crate::id::stable_guid(&format!(
            "bzmedia-idx:{}:{}",
            crate::state::now_ms(),
            std::process::id()
        ));
        let dir = std::env::temp_dir().join(format!("bzmedia-idx-{nonce}"));
        let root = dir.join("media");
        fs::create_dir_all(&root).unwrap();
        let first = root.join("Movie.2024.mkv");
        let second = root.join("Second.2023.mp4");
        fs::write(&first, b"video").unwrap();
        fs::write(&second, b"video").unwrap();

        let mut config: Config = toml::from_str("").unwrap();
        config.server.data_dir = dir.clone();
        let lib = LibraryConfig {
            name: "电影".to_owned(),
            kind: LibraryKind::Movie,
            path: root.clone(),
            paths: vec![root.clone()],
        };
        let metadata = MetadataService::from_config(&config);
        let sig = MediaIndex::signature(&config, std::slice::from_ref(&lib));
        let index = MediaIndex::scan_with(&config, std::slice::from_ref(&lib), &metadata, false);
        assert_eq!(index.all_items().count(), 2);

        let cached = MediaIndex::load_from_db(&dir, &sig).unwrap();
        assert_eq!(cached.all_items().count(), 2);
        assert_eq!(
            cached
                .all_items()
                .map(|i| i.item.id.clone())
                .collect::<Vec<_>>(),
            index
                .all_items()
                .map(|i| i.item.id.clone())
                .collect::<Vec<_>>()
        );

        // 删除磁盘文件后仍能命中缓存：证明启动不再全量遍历磁盘。
        fs::remove_file(&second).unwrap();
        let cached2 = MediaIndex::scan_with(&config, std::slice::from_ref(&lib), &metadata, false);
        assert_eq!(cached2.all_items().count(), 2);

        // 强制重扫后消失条目清理，SQLite 缓存同步更新。
        let fresh = MediaIndex::scan_with_cancel(
            &config,
            std::slice::from_ref(&lib),
            &metadata,
            true,
            None,
        );
        assert_eq!(fresh.all_items().count(), 1);
        assert_eq!(fresh.library_info()[0].item_count, 1);
        let cached3 = MediaIndex::load_from_db(&dir, &sig).unwrap();
        assert_eq!(cached3.all_items().count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
