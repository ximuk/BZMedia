//! 本地运行时状态：扫描任务历史、播放记录与账号列表。
//! 持久化到 `[server] data_dir` 下的 JSON 文件，无外部数据库；
//! 文件写入使用临时文件 + 原子替换，避免进程中断造成半写入。
//! 每个账号的媒体库、扫描历史与播放记录彼此隔离，互不越权访问。

use crate::{config::AuthConfig, id::stable_guid};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, RwLock},
    time::{SystemTime, UNIX_EPOCH},
};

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
}

impl LocalUser {
    /// 登录成功后下发的访问令牌；由账号凭据确定性派生，重启后仍有效。
    pub fn access_token(&self, api_key: &str) -> String {
        stable_guid(&format!(
            "bzmedia-token:{}:{}:{}",
            self.name, self.password, api_key
        ))
        .replace('-', "")
    }

    pub fn can_see_library(&self, library_id: &str) -> bool {
        self.library_ids.iter().any(|id| id == library_id)
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Persisted {
    #[serde(default)]
    scans: Vec<ScanTask>,
    #[serde(default)]
    playbacks: Vec<PlaybackRecord>,
    #[serde(default)]
    users: Vec<LocalUser>,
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
            });
        }
        let scans = per_user_limit(persisted.scans, max_scans, |t| &t.user_id);
        let playbacks = per_user_limit(persisted.playbacks, max_playbacks, |r| &r.user_id);
        let state = Self {
            dir: dir.to_path_buf(),
            max_scans,
            max_playbacks,
            scans: RwLock::new(scans),
            playbacks: RwLock::new(playbacks),
            users: RwLock::new(users),
            libraries: RwLock::new(libraries),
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
        self.persist()
    }
}
