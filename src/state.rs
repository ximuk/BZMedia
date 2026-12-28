//! 本地运行时状态：扫描任务历史、播放记录、账号与轻量用户状态。
//! 持久化到 `[server] data_dir` 下的 SQLite 数据库 bzmedia.db；
//! 首次启动自动迁移旧版 JSON 文件（保留原文件不删除），WAL + 短事务避免写入阻塞。
//! 每个账号的媒体库、扫描历史、播放记录、收藏与进度彼此隔离，互不越权访问。

use crate::{
    config::AuthConfig,
    id::stable_guid,
    plugin::state::{
        default_scheduled_tasks, DeliveryRecord, NotificationDestination, NotificationState,
        PluginState, ScheduledTaskState,
    },
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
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

/// 运行期可编辑的媒体库配置，持久化到 [server] data_dir/bzmedia.db。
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

/// SQLite 数据库文件名；旧版 state.json / libraries.json 仅在首次迁移时读取，不删除。
const DB_FILE: &str = "bzmedia.db";
/// 打开（或初始化）SQLite 数据库：WAL 模式 + 5 秒忙等待，避免短事务互相阻塞。
pub(crate) fn open_db(dir: &Path) -> Result<Connection, String> {
    fs::create_dir_all(dir).map_err(|e| format!("无法创建数据目录 {}: {e}", dir.display()))?;
    let conn =
        Connection::open(dir.join(DB_FILE)).map_err(|e| format!("无法打开 SQLite 数据库: {e}"))?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 5000; PRAGMA synchronous = NORMAL;",
    )
    .map_err(|e| format!("无法配置 SQLite: {e}"))?;
    conn.execute_batch("
        CREATE TABLE IF NOT EXISTS state_kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS state_rows (table_name TEXT NOT NULL, ord INTEGER NOT NULL, payload TEXT NOT NULL, PRIMARY KEY (table_name, ord));
        CREATE TABLE IF NOT EXISTS media_libraries (
            id TEXT PRIMARY KEY, info_json TEXT NOT NULL, ord INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS media_items (
            id TEXT PRIMARY KEY, library_id TEXT NOT NULL,
            item_json TEXT NOT NULL, path TEXT NOT NULL, poster_path TEXT, ord INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_media_items_library ON media_items (library_id, ord);
    ")
        .map_err(|e| format!("无法初始化 SQLite 表结构: {e}"))?;
    Ok(conn)
}

/// 在一次事务中替换某个实体表的所有行。
fn write_rows<T: serde::Serialize>(
    tx: &rusqlite::Transaction<'_>,
    table_name: &str,
    items: &[T],
) -> Result<(), String> {
    tx.execute(
        "DELETE FROM state_rows WHERE table_name = ?1",
        params![table_name],
    )
    .map_err(|e| format!("清理 SQLite 数据失败: {e}"))?;
    let mut stmt = tx
        .prepare("INSERT INTO state_rows (table_name, ord, payload) VALUES (?1, ?2, ?3)")
        .map_err(|e| format!("准备 SQLite 写入失败: {e}"))?;
    for (ord, item) in items.iter().enumerate() {
        let json = serde_json::to_string(item).map_err(|e| format!("序列化状态失败: {e}"))?;
        stmt.execute(params![table_name, ord as i64, json])
            .map_err(|e| format!("写入 SQLite 数据失败: {e}"))?;
    }
    Ok(())
}

/// 读取某个实体表的全部行。
fn read_rows<T: serde::de::DeserializeOwned>(
    conn: &Connection,
    table_name: &str,
) -> Result<Vec<T>, String> {
    let mut stmt = conn
        .prepare("SELECT payload FROM state_rows WHERE table_name = ?1 ORDER BY ord")
        .map_err(|e| format!("准备 SQLite 读取失败: {e}"))?;
    let rows = stmt
        .query_map(params![table_name], |row| row.get::<_, String>(0))
        .map_err(|e| format!("读取 SQLite 数据失败: {e}"))?;
    let mut out = Vec::new();
    for row in rows {
        let json = row.map_err(|e| format!("读取 SQLite 行失败: {e}"))?;
        let item = serde_json::from_str(&json).map_err(|e| format!("解析 SQLite 数据失败: {e}"))?;
        out.push(item);
    }
    Ok(out)
}

/// 读取单个键值（设置 / 通知状态 / 计划任务等对象型状态）。
fn read_kv<T: serde::de::DeserializeOwned>(
    conn: &Connection,
    key: &str,
) -> Result<Option<T>, String> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM state_kv WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("读取 SQLite 配置失败: {e}"))?;
    match raw {
        Some(json) => Ok(Some(
            serde_json::from_str(&json).map_err(|e| format!("解析 SQLite 配置失败: {e}"))?,
        )),
        None => Ok(None),
    }
}

/// 写入单个键值。
fn write_kv<T: serde::Serialize>(
    tx: &rusqlite::Transaction<'_>,
    key: &str,
    value: &T,
) -> Result<(), String> {
    let json = serde_json::to_string(value).map_err(|e| format!("序列化 SQLite 配置失败: {e}"))?;
    tx.execute(
        "INSERT OR REPLACE INTO state_kv (key, value) VALUES (?1, ?2)",
        params![key, json],
    )
    .map_err(|e| format!("写入 SQLite 配置失败: {e}"))?;
    Ok(())
}

/// 读取旧版 JSON 状态（兼容首次迁移）。
fn read_legacy_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let text =
        fs::read_to_string(path).map_err(|e| format!("无法读取旧数据 {}: {e}", path.display()))?;
    let data = serde_json::from_str(&text)
        .map_err(|e| format!("旧数据格式错误 {}: {e}", path.display()))?;
    Ok(Some(data))
}

/// 对指定数据目录执行短时数据库操作（供媒体索引缓存共用）。
pub(crate) fn with_db_at<T>(
    dir: &Path,
    f: impl FnOnce(&mut Connection) -> Result<T, String>,
) -> Result<T, String> {
    let mut conn = open_db(dir)?;
    f(&mut conn)
}
/// 所有管理端状态的容器，由 AppState 共享；持久化到 [server] data_dir/bzmedia.db。
pub struct RuntimeState {
    max_scans: usize,
    max_playbacks: usize,
    /// 共享 SQLite 连接，所有持久化写入都在短事务内完成。
    db: Mutex<Connection>,
    /// 索引扫描串行锁：全量扫描与 watcher 增量扫描不会互相覆盖。
    scan_lock: Mutex<()>,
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
    /// 串行化全量扫描与 watcher 增量扫描，避免索引写入互相覆盖。
    pub(crate) fn with_scan_lock<T>(&self, f: impl FnOnce() -> T) -> T {
        let _guard = self.scan_lock.lock().unwrap_or_else(|e| e.into_inner());
        f()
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
        let conn = open_db(dir)?;
        let initialized: Option<String> = conn
            .query_row(
                "SELECT value FROM state_kv WHERE key = '__initialized'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("读取 SQLite 初始化标记失败: {e}"))?;
        // 首次启动：若存在旧版 JSON 则迁移到 SQLite（保留原文件不删除）。
        let (mut persisted, mut libraries) = if initialized.is_some() {
            let p = Persisted {
                scans: read_rows(&conn, "scans")?,
                playbacks: read_rows(&conn, "playbacks")?,
                users: read_rows(&conn, "users")?,
                events: read_rows(&conn, "events")?,
                favorites: read_rows(&conn, "favorites")?,
                progress: read_rows(&conn, "progress")?,
                settings: read_kv(&conn, "settings")?.unwrap_or_default(),
                jobs: read_rows(&conn, "jobs")?,
                plugins: read_rows(&conn, "plugins")?,
                notifications: read_kv(&conn, "notifications")?.unwrap_or_default(),
                scheduled_tasks: read_kv(&conn, "scheduled_tasks")?.unwrap_or_default(),
                revoked_tokens: read_rows(&conn, "revoked_tokens")?,
            };
            let libs = read_rows::<LibraryConfig>(&conn, "libraries")?;
            (
                p,
                if libs.is_empty() {
                    initial_libraries.to_vec()
                } else {
                    libs
                },
            )
        } else {
            let p = read_legacy_json::<Persisted>(&dir.join("state.json"))?.unwrap_or_default();
            let libs = read_legacy_json::<PersistedLibraries>(&dir.join("libraries.json"))?
                .map(|v| v.libraries)
                .unwrap_or_else(|| initial_libraries.to_vec());
            (p, libs)
        };
        let mut users = std::mem::take(&mut persisted.users);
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
            max_scans,
            max_playbacks,
            db: Mutex::new(conn),
            scan_lock: Mutex::new(()),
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
        if initialized.is_none() {
            let db = state
                .db
                .lock()
                .map_err(|_| "SQLite 连接锁已损坏".to_owned())?;
            db.execute(
                "INSERT OR REPLACE INTO state_kv (key, value) VALUES ('__initialized', '1')",
                [],
            )
            .map_err(|e| format!("写入 SQLite 初始化标记失败: {e}"))?;
        }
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
        let mut db = self
            .db
            .lock()
            .map_err(|_| "SQLite 连接锁已损坏".to_owned())?;
        let tx = db
            .transaction()
            .map_err(|e| format!("开启 SQLite 事务失败: {e}"))?;
        write_rows(&tx, "scans", &data.scans)?;
        write_rows(&tx, "playbacks", &data.playbacks)?;
        write_rows(&tx, "users", &data.users)?;
        write_rows(&tx, "events", &data.events)?;
        write_rows(&tx, "favorites", &data.favorites)?;
        write_rows(&tx, "progress", &data.progress)?;
        write_rows(&tx, "jobs", &data.jobs)?;
        write_rows(&tx, "plugins", &data.plugins)?;
        write_rows(&tx, "revoked_tokens", &data.revoked_tokens)?;
        write_kv(&tx, "settings", &data.settings)?;
        write_kv(&tx, "notifications", &data.notifications)?;
        write_kv(&tx, "scheduled_tasks", &data.scheduled_tasks)?;
        tx.commit()
            .map_err(|e| format!("提交 SQLite 事务失败: {e}"))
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
        let mut db = self
            .db
            .lock()
            .map_err(|_| "SQLite 连接锁已损坏".to_owned())?;
        let tx = db
            .transaction()
            .map_err(|e| format!("开启 SQLite 事务失败: {e}"))?;
        write_rows(&tx, "libraries", &libraries)?;
        tx.commit()
            .map_err(|e| format!("提交 SQLite 事务失败: {e}"))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AuthConfig, LibraryKind};

    fn temp_dir(tag: &str) -> PathBuf {
        let nonce = stable_guid(&format!(
            "bzmedia-test:{tag}:{}:{}",
            now_ms(),
            std::process::id()
        ));
        let dir = std::env::temp_dir().join(format!("bzmedia-{tag}-{nonce}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn migrates_legacy_json_and_persists_to_sqlite() {
        let dir = temp_dir("sqlite");
        let media = dir.join("media");
        fs::create_dir_all(&media).unwrap();
        let legacy = Persisted {
            users: vec![LocalUser {
                id: "u1".to_owned(),
                name: "alice".to_owned(),
                password: "pw".to_owned(),
                is_administrator: true,
                is_disabled: false,
                library_ids: vec![],
                created_at: 7,
                token_nonce: "nonce".to_owned(),
            }],
            favorites: vec![Favorite {
                user_id: "u1".to_owned(),
                item_id: "item-1".to_owned(),
                created_at: 42,
            }],
            settings: RuntimeSettings {
                server_name: Some("旧服务".to_owned()),
                ..Default::default()
            },
            ..Default::default()
        };
        fs::write(
            dir.join("state.json"),
            serde_json::to_string(&legacy).unwrap(),
        )
        .unwrap();
        let libs = PersistedLibraries {
            libraries: vec![LibraryConfig {
                name: "电影".to_owned(),
                kind: LibraryKind::Movie,
                path: media.clone(),
                paths: vec![media.clone()],
            }],
        };
        fs::write(
            dir.join("libraries.json"),
            serde_json::to_string(&libs).unwrap(),
        )
        .unwrap();
        let auth = AuthConfig {
            username: "admin".to_owned(),
            password: "pw".to_owned(),
            api_key: String::new(),
        };

        let state = RuntimeState::load(&dir, &auth, &[], 10, 10).unwrap();
        assert!(dir.join(DB_FILE).is_file());
        // 旧版 JSON 文件保留，不删除。
        assert!(dir.join("state.json").is_file());
        assert!(dir.join("libraries.json").is_file());
        assert_eq!(state.settings().server_name.as_deref(), Some("旧服务"));
        assert_eq!(state.libraries().unwrap().len(), 1);
        assert_eq!(state.users().unwrap()[0].name, "alice");
        assert_eq!(state.favorites("u1").len(), 1);

        state
            .update_settings(RuntimeSettings {
                server_name: Some("新服务".to_owned()),
                ..Default::default()
            })
            .unwrap();
        drop(state);
        // 删除旧 JSON 后重启，完全由 SQLite 恢复状态。
        fs::remove_file(dir.join("state.json")).unwrap();
        fs::remove_file(dir.join("libraries.json")).unwrap();
        let reloaded = RuntimeState::load(&dir, &auth, &[], 10, 10).unwrap();
        assert_eq!(reloaded.settings().server_name.as_deref(), Some("新服务"));
        assert_eq!(reloaded.libraries().unwrap().len(), 1);
        assert_eq!(reloaded.users().unwrap()[0].name, "alice");
        assert_eq!(reloaded.favorites("u1").len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
