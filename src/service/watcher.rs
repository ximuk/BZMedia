//! 媒体目录实时增量监听：基于 notify 递归监控媒体库，按防抖窗口合并事件后局部重扫。
//! 增量结果同步写入内存 MediaIndex 与 SQLite media_items，并分发扫描完成事件。

use crate::{
    media::{compare_items, library_id, MediaIndex},
    server::AppState,
    service::library::{emit_diff, index_snapshot},
    state::{now_ms, ScanTask},
};
use notify::{EventKind, RecursiveMode, Watcher};
use serde_json::json;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{mpsc as std_mpsc, Arc},
    time::Duration,
};
use tokio::sync::mpsc::{self, UnboundedSender};

/// 交给异步任务的监控消息：路径变更或需要全量重同步。
enum WatchMessage {
    Paths(Vec<PathBuf>),
    Resync,
}

/// 启动目录监控；`config.scan.watch == false` 时不启动并返回 None。
pub fn start(state: Arc<AppState>) -> Option<tokio::task::JoinHandle<()>> {
    if !state.config.scan.watch {
        return None;
    }
    let (tx, mut rx) = mpsc::unbounded_channel::<WatchMessage>();
    let watcher_state = state.clone();
    std::thread::Builder::new()
        .name("bzmedia-watcher".to_owned())
        .spawn(move || watcher_loop(watcher_state, tx))
        .ok()?;
    Some(tokio::spawn(async move {
        let debounce = Duration::from_millis(state.config.scan.watch_debounce_ms.max(50));
        while let Some(msg) = rx.recv().await {
            let mut paths = Vec::new();
            let mut resync = false;
            match msg {
                WatchMessage::Paths(p) => paths.extend(p),
                WatchMessage::Resync => resync = true,
            }
            // 合并窗口内所有事件，避免反复触发磁盘遍历。
            let deadline = tokio::time::Instant::now() + debounce;
            while let Ok(Some(next)) = tokio::time::timeout_at(deadline, rx.recv()).await {
                match next {
                    WatchMessage::Paths(p) => paths.extend(p),
                    WatchMessage::Resync => resync = true,
                }
            }
            let task_state = state.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if resync {
                    rescan_all(&task_state);
                } else {
                    incremental_scan(&task_state, paths);
                }
            })
            .await;
        }
    }))
}

/// 采集当前需要监听的目录：媒体库根路径；根目录暂缺时退回父目录。
fn watched_paths(state: &Arc<AppState>) -> HashSet<PathBuf> {
    let mut out = HashSet::new();
    if let Ok(libraries) = state.runtime.libraries() {
        for lib in libraries {
            for root in &lib.paths {
                if root.is_dir() {
                    out.insert(root.clone());
                } else if let Some(parent) = root.parent().filter(|p| p.is_dir()) {
                    out.insert(parent.to_path_buf());
                }
            }
        }
    }
    out
}

/// 原生文件监听线程：同步 watched 路径集合（支持媒体库热增删改），转发事件。
fn watcher_loop(state: Arc<AppState>, tx: UnboundedSender<WatchMessage>) {
    let (ev_tx, ev_rx) = std_mpsc::channel::<notify::Result<notify::Event>>();
    let mut watcher = match notify::recommended_watcher(ev_tx) {
        Ok(w) => w,
        Err(err) => {
            eprintln!("[BZMedia] 无法初始化目录监控: {err}");
            return;
        }
    };
    let mut watched: HashSet<PathBuf> = HashSet::new();
    let mut first = true;
    loop {
        let wanted = watched_paths(&state);
        if wanted != watched {
            for old in watched.difference(&wanted) {
                let _ = watcher.unwatch(old);
            }
            for new in wanted.difference(&watched) {
                if let Err(err) = watcher.watch(new, RecursiveMode::Recursive) {
                    eprintln!("[BZMedia] 监听目录失败 {}: {err}", new.display());
                }
            }
            watched = wanted;
            if !first {
                // 媒体库配置发生增删：全量重扫一次，纳入新库并移除旧库条目。
                if tx.send(WatchMessage::Resync).is_err() {
                    break;
                }
            }
            first = false;
        }
        match ev_rx.recv_timeout(Duration::from_secs(2)) {
            Ok(Ok(event)) => {
                if !matches!(
                    event.kind,
                    EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
                ) {
                    continue;
                }
                if event.need_rescan() {
                    // 操作系统事件队列溢出，退化为全量重扫。
                    if tx.send(WatchMessage::Resync).is_err() {
                        break;
                    }
                    continue;
                }
                let paths: Vec<PathBuf> = event
                    .paths
                    .into_iter()
                    .filter(|p| !p.as_os_str().is_empty())
                    .collect();
                if !paths.is_empty() && tx.send(WatchMessage::Paths(paths)).is_err() {
                    break;
                }
            }
            Ok(Err(err)) => eprintln!("[BZMedia] 目录监控事件错误: {err}"),
            Err(std_mpsc::RecvTimeoutError::Timeout) => {}
            Err(std_mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// 统一路径大小写与分隔符，便于 Windows 下进行子树判断。
fn norm_path(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

/// 实时扫描历史与活动记录归属首个启用的管理员，便于管理端按账号查看。
fn system_user_id(state: &Arc<AppState>) -> String {
    state
        .runtime
        .users()
        .ok()
        .and_then(|users| {
            users
                .into_iter()
                .find(|u| u.is_administrator && !u.is_disabled)
                .map(|u| u.id)
        })
        .unwrap_or_else(|| "system".to_owned())
}

/// 媒体库配置变化时执行一次全量同步，并写入扫描历史。
fn rescan_all(state: &Arc<AppState>) {
    let user_id = system_user_id(state);
    let (task_id, started_at) = state.runtime.begin_scan(&user_id, 0);
    let result = crate::service::library::refresh_index_with_cancel(state, false, None);
    match result {
        Ok((total, _)) => {
            let libraries = state.runtime.libraries().map(|l| l.len()).unwrap_or(0);
            let _ = state.runtime.finish_scan(ScanTask {
                id: task_id.clone(),
                user_id: user_id.clone(),
                started_at,
                finished_at: now_ms(),
                items: total,
                libraries,
                ok: true,
                message: "实时全量同步完成".to_owned(),
            });
            emit_scan_completed(
                state,
                &task_id,
                &user_id,
                total,
                libraries,
                "watcher-resync",
            );
        }
        Err(err) => {
            eprintln!("[BZMedia] 实时全量同步失败: {}", err.message());
            state.emit(
                "SCAN_FAILED",
                json!({"taskId": task_id, "source": "watcher", "message": err.message()}),
            );
        }
    }
}

/// 按受影响目录局部重扫，增量更新内存索引与 SQLite，并发扫描完成事件。
fn incremental_scan(state: &Arc<AppState>, paths: Vec<PathBuf>) {
    let user_id = system_user_id(state);
    let (task_id, started_at) = state.runtime.begin_scan(&user_id, 0);
    let Some((affected, before, total)) = state
        .runtime
        .with_scan_lock(|| apply_incremental(state, paths))
    else {
        return;
    };
    emit_diff(state, &before);
    let _ = state.runtime.finish_scan(ScanTask {
        id: task_id.clone(),
        user_id: user_id.clone(),
        started_at,
        finished_at: now_ms(),
        items: total,
        libraries: affected,
        ok: true,
        message: "实时增量扫描完成".to_owned(),
    });
    emit_scan_completed(state, &task_id, &user_id, total, affected, "watcher");
}

/// 分发扫描完成事件：与手动扫描保持同一事件名，并自动广播到 WebSocket 与插件。
fn emit_scan_completed(
    state: &Arc<AppState>,
    task_id: &str,
    user_id: &str,
    items: usize,
    libraries: usize,
    source: &str,
) {
    let payload = json!({
        "taskId": task_id,
        "userId": user_id,
        "items": items,
        "libraries": libraries,
        "source": source,
    });
    state.emit("SCAN_COMPLETED", payload.clone());
}

/// 在扫描锁内计算受影响目录并更新索引；库集合变化时交由 Resync 处理。
type IncrementalResult = (usize, Vec<(String, String)>, usize);

fn apply_incremental(state: &Arc<AppState>, paths: Vec<PathBuf>) -> Option<IncrementalResult> {
    let libraries = state.runtime.libraries().ok()?;
    let config = state.scan_config();
    let metadata = state.metadata_service();
    let before = index_snapshot(state);
    let mut affected: Vec<usize> = Vec::new();
    let mut scan_dirs: Vec<Vec<(PathBuf, PathBuf)>> = vec![Vec::new(); libraries.len()];

    for path in &paths {
        let np = norm_path(path);
        for (lib_idx, lib) in libraries.iter().enumerate() {
            for root in &lib.paths {
                let nr = norm_path(root);
                let Some(rel) = np.strip_prefix(&nr) else {
                    continue;
                };
                let is_root = rel.is_empty() || rel.starts_with('\\');
                let dir = if is_root {
                    root.clone()
                } else if path.is_dir() {
                    path.clone()
                } else {
                    // 文件或已删除路径：重扫所在父目录，逐级回退到存在的目录。
                    let mut candidate = path.parent().unwrap_or(root);
                    while !candidate.is_dir() && norm_path(candidate).starts_with(&nr) {
                        match candidate.parent() {
                            Some(parent) => candidate = parent,
                            None => break,
                        }
                    }
                    if candidate.is_dir() {
                        candidate.to_path_buf()
                    } else {
                        root.clone()
                    }
                };
                let nd = norm_path(&dir);
                let mut skip = false;
                let mut replace = None;
                for (i, (existing, _)) in scan_dirs[lib_idx].iter().enumerate() {
                    let ne = norm_path(existing);
                    if nd.starts_with(&ne) {
                        skip = true;
                        break;
                    }
                    if ne.starts_with(&nd) {
                        replace = Some(i);
                        break;
                    }
                }
                if skip {
                    break;
                }
                if let Some(i) = replace {
                    scan_dirs[lib_idx][i] = (dir, root.clone());
                } else {
                    scan_dirs[lib_idx].push((dir, root.clone()));
                }
                if !affected.contains(&lib_idx) {
                    affected.push(lib_idx);
                }
                break;
            }
        }
    }
    if affected.is_empty() {
        return None;
    }

    let mut index = state.index.write().ok()?;
    // 库集合与索引不一致时等待 Resync 全量同步，避免错位更新。
    if index.libraries.len() != libraries.len()
        || index
            .libraries
            .iter()
            .enumerate()
            .any(|(i, lib)| lib.info.id != library_id(&libraries[i]))
    {
        return None;
    }
    for &lib_idx in &affected {
        let lib = &libraries[lib_idx];
        let lib_id = library_id(lib);
        let dirs = std::mem::take(&mut scan_dirs[lib_idx]);
        let items = &mut index.libraries[lib_idx].items;
        // 移除已消失条目：仅保留不在任何受影响子树内的旧条目。
        items.retain(|indexed| {
            let np = norm_path(&indexed.path);
            !dirs.iter().any(|(dir, root)| {
                np.starts_with(&norm_path(root)) && np.starts_with(&norm_path(dir))
            })
        });
        for (dir, root) in dirs {
            if !dir.is_dir() {
                continue;
            }
            let mut fresh = MediaIndex::scan_directory(
                &dir,
                &root,
                lib,
                &config.scan.extensions,
                &metadata,
                false,
            );
            items.append(&mut fresh);
        }
        let mut seen = HashSet::new();
        items.retain(|indexed| seen.insert(indexed.item.id.clone()));
        items.sort_by(|a, b| compare_items(&a.item, &b.item));
        index.libraries[lib_idx].info.name = lib.name.clone();
        index.libraries[lib_idx].info.kind = lib.kind;
        if let Err(err) = index.save_library_to_db(&config.server.data_dir, &lib_id, lib_idx) {
            eprintln!("[BZMedia] 增量索引写入 SQLite 失败: {err}");
        }
    }
    index.rebuild_by_id();
    let total = index.all_items().count();
    drop(index);
    Some((affected.len(), before, total))
}
