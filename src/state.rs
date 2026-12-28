//! 本地运行时状态：扫描任务历史、播放记录、账号与轻量用户状态。
//! 持久化到 `[server] data_dir` 下的 JSON 文件，无外部数据库；
//! 文件写入使用临时文件 + 原子替换，避免进程中断造成半写入。
//! 每个账号的媒体库、扫描历史、播放记录、收藏与进度彼此隔离，互不越权访问。

use crate::{
    config::AuthConfig,
    id::stable_guid,
    plugin::state::{
        default_scheduled_tasks, DeliveryRecord, NotificationDestination, NotificationState,
        PluginState, ScheduledTaskState,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, RwLock},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_EVENTS: usize = 500;
const MAX_JOBS: usize = 100;

/// 按账号保留每个账号最新的 `limit` 条记录，避免一个账号的写入挤掉其他账号历史。
fn per_user_limit<T>(items: Vec<T>, limit: usize, user_of: impl Fn(&T) -> &str) -> Vec<T> {
    let mut seen = std::collections::HashMap::<String, usize>::new();
    items
        .into_iter()
        .filter(|item| {
            let entry = seen.entry(user_of(item).to_owned()).or_insert(0);
            *entry += 1;
            *entry <= limit
        })
        .collect()
}

/// Unix 毫秒时间戳，无需额外时间依赖。
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 运行期可编辑的媒体库配置，持久化到 [server] data_dir/libraries.json。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryConfig {
    pub name: String,
    pub kind: crate::config::LibraryKind,
    /// 单根路径兼容字段，始终等于 paths[0]。
    #[serde(default)]
    pub path: PathBuf,
    /// 单库可绑定多个本地根目录。
    #[serde(default)]
    pub paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanTask {
    pub id: String,
    pub user_id: String,
    pub started_at: u64,
    pub finished_at: u64,
    pub items: usize,
    pub libraries: usize,
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybackRecord {
    pub id: String,
    pub user_id: String,
    pub user_name: String,
    pub item_id: String,
    pub item_name: String,
    pub action: String,
    pub position_ticks: u64,
    pub is_paused: bool,
    pub at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalUser {
    pub id: String,
    pub name: String,
    pub password: String,
    pub is_administrator: bool,
    pub is_disabled: bool,
    /// 账号可见/可操作的媒体库 ID；空表示不分配任何媒体库。
    pub library_ids: Vec<String>,
    pub created_at: u64,
    /// 每次登录/改密旋转的随机因子，防止旧令牌在凭据还原后复活。
    #[serde(default)]
    pub token_nonce: String,
}

impl LocalUser {
    /// 登录成功后下发的访问令牌；由账号凭据与 nonce 派生，重启后仍有效。
    pub fn access_token(&self, api_key: &str) -> String {
        stable_guid(&format!(
            "bzmedia-token:{}:{}:{}:{}",
            self.name, self.password, api_key, self.token_nonce
        ))
        .replace('-', "")
    }

    pub fn can_see_library(&self, library_id: &str) -> bool {
        self.library_ids.iter().any(|id| id == library_id)
    }
}

/// 活动与审计事件，用于管理端「活动记录」与「任务与日志」。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityEvent {
    pub id: String,
    pub kind: String,
    pub at: u64,
    pub user_id: String,
    pub user_name: String,
    #[serde(default)]
    pub item_id: Option<String>,
    #[serde(default)]
    pub item_name: Option<String>,
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Favorite {
    pub user_id: String,
    pub item_id: String,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybackProgress {
    pub user_id: String,
    pub item_id: String,
    pub position_ticks: u64,
    pub is_paused: bool,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RuntimeSettings {
    #[serde(default)]
    pub server_name: Option<String>,
    #[serde(default)]
    pub scan_extensions: Option<Vec<String>>,
    #[serde(default)]
    pub metadata_local_nfo: Option<bool>,
    #[serde(default)]
    pub metadata_tmdb_enabled: Option<bool>,
    /// 管理端填写的 TMDB API Key；空串表示清除页面密钥，None 表示不修改。
    #[serde(default)]
    pub metadata_tmdb_api_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobRecord {
    pub id: String,
    pub job_type: String,
    pub status: String,
    pub started_at: u64,
    #[serde(default)]
    pub finished_at: Option<u64>,
    #[serde(default)]
    pub library_ids: Vec<String>,
    pub processed: usize,
    pub total: usize,
    pub message: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Persisted {
    #[serde(default)]
    scans: Vec<ScanTask>,
    #[serde(default)]
    playbacks: Vec<PlaybackRecord>,
    #[serde(default)]
    users: Vec<LocalUser>,
    #[serde(default)]
    events: Vec<ActivityEvent>,
    #[serde(default)]
    favorites: Vec<Favorite>,
    #[serde(default)]
    progress: Vec<PlaybackProgress>,
    #[serde(default)]
    settings: RuntimeSettings,
    #[serde(default)]
    jobs: Vec<JobRecord>,
    #[serde(default)]
    plugins: Vec<PluginState>,
    #[serde(default)]
    notifications: NotificationState,
    #[serde(default)]
    scheduled_tasks: BTreeMap<String, ScheduledTaskState>,
    #[serde(default)]
    revoked_tokens: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedLibraries {
    #[serde(default)]
    libraries: Vec<LibraryConfig>,
}

/// 所有管理端状态的容器，由 AppState 共享。
pub struct RuntimeState {
    dir: PathBuf,
    max_scans: usize,
    max_playbacks: usize,
    scans: RwLock<Vec<ScanTask>>,
    playbacks: RwLock<Vec<PlaybackRecord>>,
    users: RwLock<Vec<LocalUser>>,
    libraries: RwLock<Vec<LibraryConfig>>,
    events: RwLock<Vec<ActivityEvent>>,
    favorites: RwLock<Vec<Favorite>>,
    progress: RwLock<Vec<PlaybackProgress>>,
    settings: RwLock<RuntimeSettings>,
    jobs: RwLock<Vec<JobRecord>>,
    plugins: RwLock<Vec<PluginState>>,
    notifications: RwLock<NotificationState>,
    scheduled_tasks: RwLock<BTreeMap<String, ScheduledTaskState>>,
    revoked_tokens: RwLock<Vec<String>>,
    write_lock: Mutex<()>,
}

fn write_atomic(path: &Path, json: &str) -> Result<(), String> {
    let tmp = path.with_extension("json.tmp");
    let mut f =
        fs::File::create(&tmp).map_err(|e| format!("无法写入临时文件 {}: {e}", tmp.display()))?;
    f.write_all(json.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|e| format!("无法写入文件: {e}"))?;
    drop(f);
    fs::rename(&tmp, path).map_err(|e| format!("无法替换文件 {}: {e}", path.display()))
}

impl RuntimeState {
    /// 新增/编辑媒体库时同步给启用中的管理员账号，保证管理员始终可见所有库。
    fn sync_admin_libraries(&self, libraries: &[LibraryConfig]) {
        if let Ok(mut users) = self.users.write() {
            let all_ids: Vec<String> = libraries.iter().map(crate::media::library_id).collect();
            for user in users.iter_mut().filter(|u| u.is_administrator) {
                user.library_ids = all_ids
                    .iter()
                    .filter(|id| user.library_ids.contains(id) || user.is_administrator)
                    .cloned()
                    .collect();
            }
        }
    }
}

impl RuntimeState {
    pub fn load(
        dir: &Path,
        auth: &AuthConfig,
        initial_libraries: &[LibraryConfig],
        max_scans: usize,
        max_playbacks: usize,
    ) -> Result<Self, String> {
        fs::create_dir_all(dir).map_err(|e| format!("无法创建数据目录 {}: {e}", dir.display()))?;
        let file = dir.join("state.json");
        let persisted: Persisted = if file.is_file() {
            let text = fs::read_to_string(&file)
                .map_err(|e| format!("无法读取数据文件 {}: {e}", file.display()))?;
            serde_json::from_str(&text)
                .map_err(|e| format!("数据文件格式错误 {}: {e}", file.display()))?
        } else {
            Persisted::default()
        };
        let mut users = persisted.users;
        let libraries_file = dir.join("libraries.json");
        let mut libraries = if libraries_file.is_file() {
            let text = fs::read_to_string(&libraries_file)
                .map_err(|e| format!("无法读取媒体库配置 {}: {e}", libraries_file.display()))?;
            let parsed: PersistedLibraries = serde_json::from_str(&text)
                .map_err(|e| format!("媒体库配置格式错误 {}: {e}", libraries_file.display()))?;
            parsed.libraries
        } else {
            initial_libraries.to_vec()
        };
        for lib in &mut libraries {
            crate::config::normalize_library(lib)?;
        }
        let all_library_ids: Vec<String> = libraries.iter().map(crate::media::library_id).collect();
        if users.is_empty() {
            users.push(LocalUser {
                id: auth.user_id(),
                name: auth.username.clone(),
                password: auth.password.clone(),
                is_administrator: true,
                is_disabled: false,
                library_ids: all_library_ids.to_vec(),
                created_at: now_ms(),
                token_nonce: String::new(),
            });
        }
        let scans = per_user_limit(persisted.scans, max_scans, |t| &t.user_id);
        let playbacks = per_user_limit(persisted.playbacks, max_playbacks, |r| &r.user_id);
        let mut events = persisted.events;
        events.truncate(MAX_EVENTS);
        let mut jobs = persisted.jobs;
        jobs.truncate(MAX_JOBS);
        let state = Self {
            dir: dir.to_path_buf(),
            max_scans,
            max_playbacks,
            scans: RwLock::new(scans),
            playbacks: RwLock::new(playbacks),
            users: RwLock::new(users),
            libraries: RwLock::new(libraries),
            events: RwLock::new(events),
            favorites: RwLock::new(persisted.favorites),
            progress: RwLock::new(persisted.progress),
            settings: RwLock::new(persisted.settings),
            jobs: RwLock::new(jobs),
            plugins: RwLock::new(persisted.plugins),
            notifications: RwLock::new(persisted.notifications),
            scheduled_tasks: RwLock::new(if persisted.scheduled_tasks.is_empty() {
                default_scheduled_tasks()
            } else {
                persisted.scheduled_tasks
            }),
            revoked_tokens: RwLock::new(persisted.revoked_tokens),
            write_lock: Mutex::new(()),
        };
        state.persist()?;
        state.persist_libraries()?;
        Ok(state)
    }

    fn persist(&self) -> Result<(), String> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| "状态写入锁已损坏".to_owned())?;
        let data = Persisted {
            scans: self
                .scans
                .read()
                .map_err(|_| "扫描历史锁已损坏".to_owned())?
                .clone(),
            playbacks: self
                .playbacks
                .read()
                .map_err(|_| "播放记录锁已损坏".to_owned())?
                .clone(),
            users: self
                .users
                .read()
                .map_err(|_| "用户列表锁已损坏".to_owned())?
                .clone(),
            events: self
                .events
                .read()
                .map_err(|_| "活动记录锁已损坏".to_owned())?
                .clone(),
            favorites: self
                .favorites
                .read()
                .map_err(|_| "收藏锁已损坏".to_owned())?
                .clone(),
            progress: self
                .progress
                .read()
                .map_err(|_| "播放进度锁已损坏".to_owned())?
                .clone(),
            settings: self
                .settings
                .read()
                .map_err(|_| "设置锁已损坏".to_owned())?
                .clone(),
            jobs: self
                .jobs
                .read()
                .map_err(|_| "作业记录锁已损坏".to_owned())?
                .clone(),
            plugins: self
                .plugins
                .read()
                .map_err(|_| "插件状态锁已损坏".to_owned())?
                .clone(),
            notifications: self
                .notifications
                .read()
                .map_err(|_| "通知状态锁已损坏".to_owned())?
                .clone(),
            scheduled_tasks: self
                .scheduled_tasks
                .read()
                .map_err(|_| "计划任务锁已损坏".to_owned())?
                .clone(),
            revoked_tokens: self
                .revoked_tokens
                .read()
                .map_err(|_| "令牌撤销集合锁已损坏".to_owned())?
                .clone(),
        };
        let json =
            serde_json::to_string_pretty(&data).map_err(|e| format!("无法序列化状态: {e}"))?;
        write_atomic(&self.dir.join("state.json"), &json)
    }

    fn persist_libraries(&self) -> Result<(), String> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| "状态写入锁已损坏".to_owned())?;
        let libraries = self
            .libraries
            .read()
            .map_err(|_| "媒体库配置锁已损坏".to_owned())?
            .clone();
        let json = serde_json::to_string_pretty(&PersistedLibraries { libraries })
            .map_err(|e| format!("无法序列化媒体库配置: {e}"))?;
        write_atomic(&self.dir.join("libraries.json"), &json)
    }

    pub fn begin_scan(&self, user_id: &str, libraries: usize) -> (String, u64) {
        (
            stable_guid(&format!("scan:{}:{}:{}", user_id, now_ms(), libraries)),
            now_ms(),
        )
    }

    pub fn finish_scan(&self, mut task: ScanTask) -> Result<ScanTask, String> {
        task.finished_at = now_ms();
        {
            let mut scans = self
                .scans
                .write()
                .map_err(|_| "扫描历史锁已损坏".to_owned())?;
            scans.insert(0, task.clone());
            let mut seen = 0;
            scans.retain(|t| {
                if t.user_id == task.user_id {
                    seen += 1;
                    seen <= self.max_scans
                } else {
                    true
                }
            });
        }
        let _ = self.push_event(ActivityEvent {
            id: stable_guid(&format!("event:scan:{}", task.id)),
            kind: "scan".to_owned(),
            at: task.finished_at,
            user_id: task.user_id.clone(),
            user_name: String::new(),
            item_id: None,
            item_name: None,
            ok: task.ok,
            message: format!("扫描完成 · {} 个媒体条目", task.items),
        });
        self.persist()?;
        Ok(task)
    }

    /// 只返回当前账号的扫描历史。
    pub fn scans(&self, user_id: &str, limit: usize) -> Result<Vec<ScanTask>, String> {
        let scans = self
            .scans
            .read()
            .map_err(|_| "扫描历史锁已损坏".to_owned())?;
        Ok(scans
            .iter()
            .filter(|t| t.user_id == user_id)
            .take(limit)
            .cloned()
            .collect())
    }

    pub fn record_playback(&self, record: PlaybackRecord) -> Result<(), String> {
        {
            let mut playbacks = self
                .playbacks
                .write()
                .map_err(|_| "播放记录锁已损坏".to_owned())?;
            let user_id = record.user_id.clone();
            playbacks.insert(0, record);
            let mut seen = 0;
            playbacks.retain(|r| {
                if r.user_id == user_id {
                    seen += 1;
                    seen <= self.max_playbacks
                } else {
                    true
                }
            });
        }
        self.persist()
    }

    /// 强制按当前账号过滤，再按条目、动作过滤并分页。
    pub fn playbacks(
        &self,
        user_id: &str,
        item_id: Option<&str>,
        action: Option<&str>,
        start: usize,
        limit: usize,
    ) -> Result<(Vec<PlaybackRecord>, usize), String> {
        let playbacks = self
            .playbacks
            .read()
            .map_err(|_| "播放记录锁已损坏".to_owned())?;
        let filtered: Vec<PlaybackRecord> = playbacks
            .iter()
            .filter(|r| r.user_id == user_id)
            .filter(|r| item_id.is_none_or(|v| r.item_id == v))
            .filter(|r| action.is_none_or(|v| r.action == v))
            .cloned()
            .collect();
        let total = filtered.len();
        let page = filtered.into_iter().skip(start).take(limit).collect();
        Ok((page, total))
    }

    /// 追加活动事件并按总量上限裁剪。
    pub fn push_event(&self, event: ActivityEvent) -> Result<(), String> {
        {
            let mut events = self
                .events
                .write()
                .map_err(|_| "活动记录锁已损坏".to_owned())?;
            events.insert(0, event);
            events.truncate(MAX_EVENTS);
        }
        self.persist()
    }

    pub fn events(
        &self,
        user_id: &str,
        kind: Option<&str>,
        start: usize,
        limit: usize,
    ) -> Result<(Vec<ActivityEvent>, usize), String> {
        let events = self
            .events
            .read()
            .map_err(|_| "活动记录锁已损坏".to_owned())?;
        let filtered: Vec<ActivityEvent> = events
            .iter()
            .filter(|e| e.user_id == user_id)
            .filter(|e| kind.is_none_or(|k| e.kind == k))
            .cloned()
            .collect();
        let total = filtered.len();
        let page = filtered.into_iter().skip(start).take(limit).collect();
        Ok((page, total))
    }

    pub fn favorites(&self, user_id: &str) -> Vec<Favorite> {
        self.favorites
            .read()
            .map(|all| {
                all.iter()
                    .filter(|f| f.user_id == user_id)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn set_favorite(&self, user_id: &str, item_id: &str, favorite: bool) -> Result<(), String> {
        {
            let mut all = self
                .favorites
                .write()
                .map_err(|_| "收藏锁已损坏".to_owned())?;
            all.retain(|f| !(f.user_id == user_id && f.item_id == item_id));
            if favorite {
                all.push(Favorite {
                    user_id: user_id.to_owned(),
                    item_id: item_id.to_owned(),
                    created_at: now_ms(),
                });
            }
        }
        self.persist()
    }

    pub fn progress(&self, user_id: &str) -> Vec<PlaybackProgress> {
        self.progress
            .read()
            .map(|all| {
                all.iter()
                    .filter(|p| p.user_id == user_id)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn set_progress(&self, entry: PlaybackProgress) -> Result<(), String> {
        {
            let mut all = self
                .progress
                .write()
                .map_err(|_| "播放进度锁已损坏".to_owned())?;
            all.retain(|p| !(p.user_id == entry.user_id && p.item_id == entry.item_id));
            all.push(entry);
        }
        self.persist()
    }

    pub fn remove_progress(&self, user_id: &str, item_id: &str) -> Result<(), String> {
        {
            let mut all = self
                .progress
                .write()
                .map_err(|_| "播放进度锁已损坏".to_owned())?;
            all.retain(|p| !(p.user_id == user_id && p.item_id == item_id));
        }
        self.persist()
    }

    pub fn settings(&self) -> RuntimeSettings {
        self.settings.read().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn update_settings(&self, updated: RuntimeSettings) -> Result<RuntimeSettings, String> {
        {
            let mut current = self
                .settings
                .write()
                .map_err(|_| "设置锁已损坏".to_owned())?;
            if let Some(name) = updated.server_name {
                let name = name.trim().to_owned();
                if name.is_empty() {
                    return Err("服务名称不能为空".to_owned());
                }
                current.server_name = Some(name);
            }
            if let Some(exts) = updated.scan_extensions {
                let list: Vec<String> = exts
                    .into_iter()
                    .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
                    .filter(|e| !e.is_empty())
                    .collect();
                if list.is_empty() {
                    return Err("扫描扩展名不能为空".to_owned());
                }
                current.scan_extensions = Some(list);
            }
            if let Some(enabled) = updated.metadata_local_nfo {
                current.metadata_local_nfo = Some(enabled);
            }
            if let Some(enabled) = updated.metadata_tmdb_enabled {
                current.metadata_tmdb_enabled = Some(enabled);
            }
            if let Some(key) = updated.metadata_tmdb_api_key {
                current.metadata_tmdb_api_key = Some(key.trim().to_owned());
            }
            let merged = current.clone();
            drop(current);
            self.persist()?;
            Ok(merged)
        }
    }

    pub fn jobs(
        &self,
        status: Option<&str>,
        start: usize,
        limit: usize,
    ) -> (Vec<JobRecord>, usize) {
        let jobs = self.jobs.read().map(|all| {
            all.iter()
                .filter(|j| status.is_none_or(|s| j.status == s))
                .cloned()
                .collect::<Vec<_>>()
        });
        let Ok(filtered) = jobs else {
            return (Vec::new(), 0);
        };
        let total = filtered.len();
        let page = filtered.into_iter().skip(start).take(limit).collect();
        (page, total)
    }

    pub fn job(&self, id: &str) -> Option<JobRecord> {
        self.jobs.read().ok()?.iter().find(|j| j.id == id).cloned()
    }

    pub fn create_job(&self, job_type: &str, library_ids: Vec<String>, total: usize) -> JobRecord {
        let job = JobRecord {
            id: stable_guid(&format!(
                "job:{}:{}:{}",
                job_type,
                now_ms(),
                library_ids.len()
            )),
            job_type: job_type.to_owned(),
            status: "running".to_owned(),
            started_at: now_ms(),
            finished_at: None,
            library_ids,
            processed: 0,
            total,
            message: "执行中".to_owned(),
        };
        if let Ok(mut jobs) = self.jobs.write() {
            jobs.insert(0, job.clone());
            jobs.truncate(MAX_JOBS);
        }
        let _ = self.persist();
        job
    }

    pub fn finish_job(
        &self,
        id: &str,
        processed: usize,
        status: &str,
        message: &str,
    ) -> Option<JobRecord> {
        let updated = {
            let mut jobs = self.jobs.write().ok()?;
            let job = jobs.iter_mut().find(|j| j.id == id)?;
            job.processed = processed;
            job.status = status.to_owned();
            job.finished_at = Some(now_ms());
            job.message = message.to_owned();
            job.clone()
        };
        let _ = self.persist();
        Some(updated)
    }

    pub fn cancel_job(&self, id: &str) -> Option<JobRecord> {
        {
            let jobs = self.jobs.read().ok()?;
            let job = jobs.iter().find(|j| j.id == id)?;
            if job.status != "running" {
                return Some(job.clone());
            }
        }
        self.finish_job(id, 0, "cancelled", "已取消")
    }

    pub fn users(&self) -> Result<Vec<LocalUser>, String> {
        Ok(self
            .users
            .read()
            .map_err(|_| "用户列表锁已损坏".to_owned())?
            .clone())
    }

    pub fn find_user(&self, id: &str) -> Result<Option<LocalUser>, String> {
        Ok(self.users()?.into_iter().find(|u| u.id == id))
    }

    pub fn find_user_by_name(&self, name: &str) -> Result<Option<LocalUser>, String> {
        Ok(self
            .users()?
            .into_iter()
            .find(|u| u.name.eq_ignore_ascii_case(name)))
    }

    pub fn add_user(
        &self,
        name: &str,
        password: &str,
        admin: bool,
        library_ids: Vec<String>,
    ) -> Result<LocalUser, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("用户名不能为空".to_owned());
        }
        if self.find_user_by_name(name)?.is_some() {
            return Err("用户名已存在".to_owned());
        }
        let user = LocalUser {
            id: stable_guid(&format!("bzmedia-user:{}", name)),
            name: name.to_owned(),
            password: password.to_owned(),
            is_administrator: admin,
            is_disabled: false,
            library_ids,
            created_at: now_ms(),
            token_nonce: String::new(),
        };
        {
            let mut users = self
                .users
                .write()
                .map_err(|_| "用户列表锁已损坏".to_owned())?;
            users.push(user.clone());
        }
        self.persist()?;
        Ok(user)
    }

    pub fn update_user(
        &self,
        id: &str,
        name: Option<&str>,
        password: Option<&str>,
        is_disabled: Option<bool>,
        is_administrator: Option<bool>,
        library_ids: Option<Vec<String>>,
    ) -> Result<LocalUser, String> {
        let mut users = self
            .users
            .write()
            .map_err(|_| "用户列表锁已损坏".to_owned())?;
        let pos = users
            .iter()
            .position(|u| u.id == id)
            .ok_or_else(|| "用户不存在".to_owned())?;
        if let Some(name) = name {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return Err("用户名不能为空".to_owned());
            }
            if users
                .iter()
                .enumerate()
                .any(|(i, u)| i != pos && u.name.eq_ignore_ascii_case(trimmed))
            {
                return Err("用户名已存在".to_owned());
            }
            users[pos].name = trimmed.to_owned();
        }
        if let Some(password) = password {
            users[pos].password = password.to_owned();
        }
        if let Some(v) = is_disabled {
            if users[pos].is_administrator && v {
                return Err("不能禁用最后一个管理员账号".to_owned());
            }
            users[pos].is_disabled = v;
        }
        if let Some(v) = is_administrator {
            if !v
                && users
                    .iter()
                    .filter(|u| u.is_administrator && !u.is_disabled)
                    .count()
                    <= 1
                && users[pos].is_administrator
            {
                return Err("至少需要保留一个管理员账号".to_owned());
            }
            users[pos].is_administrator = v;
        }
        if let Some(libs) = library_ids {
            users[pos].library_ids = libs;
        }
        let updated = users[pos].clone();
        drop(users);
        self.persist()?;
        Ok(updated)
    }

    /// 删除用户；不允许删掉最后一个启用中的管理员。
    pub fn delete_user(&self, id: &str) -> Result<(), String> {
        let mut users = self
            .users
            .write()
            .map_err(|_| "用户列表锁已损坏".to_owned())?;
        let pos = users
            .iter()
            .position(|u| u.id == id)
            .ok_or_else(|| "用户不存在".to_owned())?;
        if users[pos].is_administrator
            && users
                .iter()
                .filter(|u| u.is_administrator && !u.is_disabled)
                .count()
                <= 1
        {
            return Err("不能删除最后一个管理员账号".to_owned());
        }
        users.remove(pos);
        drop(users);
        self.persist()
    }

    /// 用当前账号列表覆盖配置中的单用户凭据，使后续重启仍使用同一套账号。
    pub fn sync_auth_config(&self, auth: &mut AuthConfig) -> Result<(), String> {
        let users = self.users()?;
        let primary = users
            .iter()
            .find(|u| u.is_administrator && !u.is_disabled)
            .or_else(|| users.first())
            .ok_or_else(|| "账号列表为空".to_owned())?;
        auth.username = primary.name.clone();
        auth.password = primary.password.clone();
        Ok(())
    }

    /// 当前持久化的媒体库配置（按配置顺序）。
    pub fn libraries(&self) -> Result<Vec<LibraryConfig>, String> {
        Ok(self
            .libraries
            .read()
            .map_err(|_| "媒体库配置锁已损坏".to_owned())?
            .clone())
    }

    pub fn add_library(&self, mut lib: LibraryConfig) -> Result<LibraryConfig, String> {
        crate::config::normalize_library(&mut lib)?;
        let mut updated = self.libraries()?;
        let new_id = crate::media::library_id(&lib);
        if updated
            .iter()
            .any(|l| crate::media::library_id(l) == new_id)
        {
            return Err("同名同路径的媒体库已存在".to_owned());
        }
        updated.push(lib.clone());
        self.sync_admin_libraries(&updated);
        self.replace_libraries(updated)?;
        Ok(lib)
    }

    pub fn update_library(
        &self,
        id: &str,
        name: &str,
        kind: crate::config::LibraryKind,
        paths: &[PathBuf],
    ) -> Result<LibraryConfig, String> {
        let mut updated_lib = LibraryConfig {
            name: name.trim().to_owned(),
            kind,
            path: PathBuf::new(),
            paths: paths.to_vec(),
        };
        crate::config::normalize_library(&mut updated_lib)?;
        let mut updated = self.libraries()?;
        let pos = updated
            .iter()
            .position(|l| crate::media::library_id(l) == id)
            .ok_or_else(|| "媒体库不存在".to_owned())?;
        let new_id = crate::media::library_id(&updated_lib);
        if updated
            .iter()
            .enumerate()
            .any(|(i, l)| i != pos && crate::media::library_id(l) == new_id)
        {
            return Err("同名同路径的媒体库已存在".to_owned());
        }
        updated[pos] = updated_lib.clone();
        if new_id != id {
            if let Ok(mut users) = self.users.write() {
                for user in users.iter_mut() {
                    for assigned in &mut user.library_ids {
                        if assigned == id {
                            *assigned = new_id.clone();
                        }
                    }
                }
            }
        }
        self.sync_admin_libraries(&updated);
        self.replace_libraries(updated)?;
        Ok(updated_lib)
    }

    pub fn delete_library(&self, id: &str) -> Result<(), String> {
        let mut updated = self.libraries()?;
        if !updated.iter().any(|l| crate::media::library_id(l) == id) {
            return Err("媒体库不存在".to_owned());
        }
        updated.retain(|l| crate::media::library_id(l) != id);
        if let Ok(mut users) = self.users.write() {
            for user in users.iter_mut() {
                user.library_ids.retain(|v| v != id);
            }
        }
        self.replace_libraries(updated)
    }

    fn replace_libraries(&self, libraries: Vec<LibraryConfig>) -> Result<(), String> {
        {
            let mut guard = self
                .libraries
                .write()
                .map_err(|_| "媒体库配置锁已损坏".to_owned())?;
            *guard = libraries;
        }
        self.persist_libraries()?;
        self.persist()?;
        Ok(())
    }

    pub fn plugins(&self) -> Vec<PluginState> {
        self.plugins.read().map(|v| v.clone()).unwrap_or_default()
    }

    pub fn plugin(&self, id: &str) -> Option<PluginState> {
        self.plugins().into_iter().find(|p| p.id == id)
    }

    pub fn replace_plugins(&self, plugins: Vec<PluginState>) -> Result<(), String> {
        {
            let mut guard = self
                .plugins
                .write()
                .map_err(|_| "插件状态锁已损坏".to_owned())?;
            *guard = plugins;
        }
        self.persist()
    }

    pub fn notification_state(&self) -> NotificationState {
        self.notifications
            .read()
            .map(|v| v.clone())
            .unwrap_or_default()
    }

    pub fn save_destinations(
        &self,
        destinations: Vec<NotificationDestination>,
    ) -> Result<(), String> {
        {
            let mut guard = self
                .notifications
                .write()
                .map_err(|_| "通知状态锁已损坏".to_owned())?;
            guard.destinations = destinations;
        }
        self.persist()
    }

    pub fn save_deliveries(&self, mut deliveries: Vec<DeliveryRecord>) -> Result<(), String> {
        deliveries.truncate(500);
        {
            let mut guard = self
                .notifications
                .write()
                .map_err(|_| "通知状态锁已损坏".to_owned())?;
            guard.deliveries = deliveries;
        }
        self.persist()
    }

    pub fn store_config(&self) -> crate::plugin::store::StoreConfig {
        self.notification_state().store
    }

    pub fn save_store_config(
        &self,
        store: crate::plugin::store::StoreConfig,
    ) -> Result<(), String> {
        {
            let mut guard = self
                .notifications
                .write()
                .map_err(|_| "通知状态锁已损坏".to_owned())?;
            guard.store = store;
        }
        self.persist()
    }

    pub fn scheduled_tasks(&self) -> BTreeMap<String, ScheduledTaskState> {
        self.scheduled_tasks
            .read()
            .map(|v| v.clone())
            .unwrap_or_default()
    }

    pub fn update_scheduled_task(
        &self,
        id: &str,
        enabled: Option<bool>,
        interval_minutes: Option<u64>,
    ) -> Result<ScheduledTaskState, String> {
        let updated = {
            let mut guard = self
                .scheduled_tasks
                .write()
                .map_err(|_| "计划任务锁已损坏".to_owned())?;
            let task = guard
                .get_mut(id)
                .ok_or_else(|| format!("计划任务不存在: {id}"))?;
            if let Some(v) = enabled {
                task.enabled = v;
            }
            if let Some(v) = interval_minutes {
                task.interval_minutes = v;
            }
            task.clone()
        };
        self.persist()?;
        Ok(updated)
    }

    /// 旋转账号令牌因子并持久化；旧令牌立即失效，即使密码改回原值也不会复活。
    pub fn rotate_token_nonce(&self, id: &str) -> Result<LocalUser, String> {
        let mut users = self
            .users
            .write()
            .map_err(|_| "用户列表锁已损坏".to_owned())?;
        let pos = users
            .iter()
            .position(|u| u.id == id)
            .ok_or_else(|| "用户不存在".to_owned())?;
        let seed = format!("token-nonce:{}:{}:{}", id, now_ms(), users[pos].token_nonce);
        users[pos].token_nonce = stable_guid(&seed);
        let updated = users[pos].clone();
        drop(users);
        self.persist()?;
        Ok(updated)
    }

    pub fn revoke_token(&self, token: &str) -> Result<(), String> {
        {
            let mut guard = self
                .revoked_tokens
                .write()
                .map_err(|_| "令牌撤销集合锁已损坏".to_owned())?;
            if !guard.iter().any(|t| t == token) {
                guard.push(token.to_owned());
                guard.truncate(1000);
            }
        }
        self.persist()
    }

    pub fn is_token_revoked(&self, token: &str) -> bool {
        self.revoked_tokens
            .read()
            .is_ok_and(|all| all.iter().any(|t| t == token))
    }

    /// 写插件/通知相关的审计事件，失败静默。
    pub fn audit(&self, kind: &str, message: impl Into<String>, ok: bool) {
        let _ = self.push_event(ActivityEvent {
            id: stable_guid(&format!("event:{kind}:{}", now_ms())),
            kind: kind.to_owned(),
            at: now_ms(),
            user_id: String::new(),
            user_name: "system".to_owned(),
            item_id: None,
            item_name: None,
            ok,
            message: message.into(),
        });
    }
}
