use serde::Deserialize;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// 服务运行配置，由 config.toml 加载。
#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub scan: ScanConfig,
    #[serde(default)]
    pub auth: AuthConfig,
    /// 兼容旧配置中的静态媒体库；新部署默认 0 库，运行期库列表持久化在 libraries.json。
    #[serde(default)]
    pub libraries: Vec<LibraryConfig>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: default_host(),
            port: default_port(),
            web_dir: default_web_dir(),
            admin_dir: default_admin_dir(),
            data_dir: default_data_dir(),
            max_scan_history: default_max_scan_history(),
            max_playback_history: default_max_playback_history(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerConfig {
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    /// Vue 前端构建产物目录；未构建时服务会返回提示页。
    #[serde(default = "default_web_dir")]
    pub web_dir: PathBuf,
    /// 管理端构建产物目录（挂载于 /admin）。
    #[serde(default = "default_admin_dir")]
    pub admin_dir: PathBuf,
    /// 运行数据目录：保存扫描任务历史、播放记录与本地账号。
    #[serde(default = "default_data_dir")]
    pub data_dir: PathBuf,
    /// 每个账号最多保留的扫描任务历史条数。
    #[serde(default = "default_max_scan_history")]
    pub max_scan_history: usize,
    /// 每个账号最多保留的播放记录条数。
    #[serde(default = "default_max_playback_history")]
    pub max_playback_history: usize,
}

impl Default for ScanConfig {
    fn default() -> Self {
        Self {
            extensions: default_extensions(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScanConfig {
    #[serde(default = "default_extensions")]
    pub extensions: Vec<String>,
}

/// 默认管理员凭据；运行期账号列表由 state.rs 持久化并同步回此处。
impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            username: default_username(),
            password: String::new(),
            api_key: String::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthConfig {
    #[serde(default = "default_username")]
    pub username: String,
    #[serde(default)]
    pub password: String,
    /// 可选静态 API Key；留空时只接受登录获得的 AccessToken。
    #[serde(default)]
    pub api_key: String,
}

impl AuthConfig {
    pub fn user_id(&self) -> String {
        crate::id::stable_guid(&format!("bzmedia-user:{}", self.username))
    }
}

pub use crate::state::LibraryConfig;

/// 媒体库内容类型：电影、剧集、混合与家庭视频。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LibraryKind {
    Movie,
    Tv,
    Mixed,
    HomeVideo,
}

impl LibraryKind {
    /// Emby Views 接口中的 CollectionType。
    pub fn collection_type(self) -> &'static str {
        match self {
            LibraryKind::Movie => "movies",
            LibraryKind::Tv => "tvshows",
            LibraryKind::Mixed => "mixed",
            LibraryKind::HomeVideo => "homevideos",
        }
    }

    /// 是否按 SxxExx 规则将条目解析为剧集。
    pub fn parse_episodes(self) -> bool {
        matches!(self, LibraryKind::Tv | LibraryKind::Mixed)
    }
}

pub const DEFAULT_MAX_SCANS: usize = 200;
pub const DEFAULT_MAX_PLAYBACKS: usize = 1000;
pub const MAX_HISTORY_LIMIT: usize = 10_000;

fn default_host() -> String {
    "127.0.0.1".to_owned()
}

fn default_port() -> u16 {
    8080
}

fn default_web_dir() -> PathBuf {
    PathBuf::from("web/dist")
}

fn default_admin_dir() -> PathBuf {
    PathBuf::from("admin/dist")
}

fn default_data_dir() -> PathBuf {
    PathBuf::from("data")
}

fn default_max_scan_history() -> usize {
    DEFAULT_MAX_SCANS
}

fn default_max_playback_history() -> usize {
    DEFAULT_MAX_PLAYBACKS
}

fn default_username() -> String {
    "admin".to_owned()
}

fn default_extensions() -> Vec<String> {
    ["mp4", "mkv", "webm", "avi", "mov", "m4v", "ts", "strm"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect()
}

impl Config {
    /// 从指定 TOML 文件读取并校验配置。
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("无法读取配置文件 {}: {e}", path.display()))?;
        let mut config: Self = toml::from_str(&text)
            .map_err(|e| format!("配置文件格式错误 {}: {e}", path.display()))?;

        if config.auth.username.trim().is_empty() {
            return Err("[auth] username 不能为空".to_owned());
        }
        if config.server.max_scan_history == 0 || config.server.max_scan_history > MAX_HISTORY_LIMIT
        {
            return Err(format!(
                "[server] max_scan_history 必须为 1..={MAX_HISTORY_LIMIT} 的整数"
            ));
        }
        if config.server.max_playback_history == 0
            || config.server.max_playback_history > MAX_HISTORY_LIMIT
        {
            return Err(format!(
                "[server] max_playback_history 必须为 1..={MAX_HISTORY_LIMIT} 的整数"
            ));
        }
        for lib in &mut config.libraries {
            normalize_library(lib)?;
        }

        config.scan.extensions = config
            .scan
            .extensions
            .iter()
            .map(|ext| ext.trim().trim_start_matches('.').to_ascii_lowercase())
            .filter(|ext| !ext.is_empty())
            .collect();
        if config.scan.extensions.is_empty() {
            config.scan.extensions = default_extensions();
        }

        Ok(config)
    }
}

/// 配置路径优先级：--config <PATH> > BZMEDIA_CONFIG > ./config.toml。
pub fn config_path_from_args() -> PathBuf {
    let args: Vec<String> = env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--config") {
        if let Some(value) = args.get(pos + 1) {
            return PathBuf::from(value);
        }
    }
    if let Ok(value) = env::var("BZMEDIA_CONFIG") {
        if !value.trim().is_empty() {
            return PathBuf::from(value);
        }
    }
    PathBuf::from("config.toml")
}
/// 兼容旧配置中的单路径字段：仅填写 path 时视为单根路径。
pub fn normalize_library(lib: &mut LibraryConfig) -> Result<(), String> {
    if lib.paths.is_empty() && !lib.path.as_os_str().is_empty() {
        lib.paths.push(lib.path.clone());
    }
    if !lib.paths.is_empty() {
        lib.path = lib.paths[0].clone();
    }
    validate_library(lib)
}

/// 校验静态或运行期媒体库配置。
pub fn validate_library(lib: &LibraryConfig) -> Result<(), String> {
    if lib.name.trim().is_empty() {
        return Err("媒体库名称不能为空".to_owned());
    }
    if lib.paths.is_empty() {
        return Err("媒体库至少需要一个本地目录".to_owned());
    }
    for path in &lib.paths {
        if !path.is_dir() {
            return Err(format!("媒体库目录不存在或不是目录: {}", path.display()));
        }
    }
    Ok(())
}
