//! 可选 ffmpeg 基础转码：探测可执行文件并管理 HLS 会话。
use crate::{config::TranscodeConfig, server::AppState, state::now_ms};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    env,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::{process::Command, sync::oneshot};

/// 会话空闲回收窗口：10 分钟无访问即自动停止。
const IDLE_TTL_MS: u64 = 10 * 60 * 1000;
/// 等待首个 HLS 播放列表生成的最长时间。
const STARTUP_WAIT_MS: u64 = 3000;

/// 基础转码档位：直通封装、仅转音频、H.264 视频重编码。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Remux,
    Audio,
    H264,
}

impl Profile {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "remux" => Some(Self::Remux),
            "audio" => Some(Self::Audio),
            "h264" => Some(Self::H264),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Remux => "remux",
            Self::Audio => "audio",
            Self::H264 => "h264",
        }
    }

    /// ffmpeg 编码参数，均输出未加密的文本 HLS。
    fn args(self) -> &'static [&'static str] {
        match self {
            Self::Remux => &["-c", "copy"],
            Self::Audio => &["-c:v", "copy", "-c:a", "aac", "-b:a", "192k"],
            Self::H264 => &[
                "-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-c:a", "aac",
            ],
        }
    }
}

/// 启动转码会话时可能出现的业务错误，由路由层转换为 409/503。
#[derive(Debug)]
pub enum StartError {
    Unavailable(String),
    LimitReached(usize),
    Failed(String),
}

/// 转码会话对外信息。
#[derive(Debug, Clone, Serialize)]
pub struct SessionInfo {
    pub session_id: String,
    pub item_id: String,
    pub profile: String,
    pub created_at: u64,
    pub last_access: u64,
    pub playlist_url: String,
}

struct Session {
    info: SessionInfo,
    dir: PathBuf,
    stop_tx: Option<oneshot::Sender<()>>,
}

struct Inner {
    enabled: bool,
    ffmpeg: Option<PathBuf>,
    max_sessions: usize,
    base_dir: PathBuf,
    sessions: Mutex<HashMap<String, Session>>,
    seq: AtomicU64,
}

/// 转码会话管理器，可安全在多个请求间共享。
#[derive(Clone)]
pub struct TranscodeManager {
    inner: Arc<Inner>,
}

impl TranscodeManager {
    pub fn new(config: &TranscodeConfig, data_dir: &Path) -> Self {
        let base_dir = data_dir.join("transcode");
        let _ = std::fs::create_dir_all(&base_dir);
        Self {
            inner: Arc::new(Inner {
                enabled: config.enabled,
                ffmpeg: probe_ffmpeg(&config.ffmpeg_path),
                max_sessions: config.max_sessions.max(1),
                base_dir,
                sessions: Mutex::new(HashMap::new()),
                seq: AtomicU64::new(1),
            }),
        }
    }

    /// 配置启用且探测到 ffmpeg 时才允许转码。
    pub fn available(&self) -> bool {
        self.inner.enabled && self.inner.ffmpeg.is_some()
    }

    /// 状态接口数据，顺便回收过期会话。
    pub fn status(&self, state: &Arc<AppState>) -> Value {
        self.cleanup_idle(state);
        json!({
            "available": self.available(),
            "ffmpeg": self.inner.ffmpeg.is_some(),
            "max_sessions": self.inner.max_sessions,
            "sessions": self.list(state),
        })
    }

    pub fn list(&self, state: &Arc<AppState>) -> Vec<SessionInfo> {
        self.cleanup_idle(state);
        let Ok(map) = self.inner.sessions.lock() else {
            return Vec::new();
        };
        let mut items: Vec<SessionInfo> = map.values().map(|s| s.info.clone()).collect();
        items.sort_by_key(|s| s.created_at);
        items
    }

    /// 查询会话并清理过期会话。
    pub fn session(&self, id: &str, state: &Arc<AppState>) -> Option<SessionInfo> {
        self.cleanup_idle(state);
        if !is_safe_id(id) {
            return None;
        }
        self.inner
            .sessions
            .lock()
            .ok()?
            .get(id)
            .map(|s| s.info.clone())
    }

    /// 刷新会话活跃时间，返回会话是否存在。
    pub fn touch(&self, id: &str) -> bool {
        if !is_safe_id(id) {
            return false;
        }
        let Ok(mut map) = self.inner.sessions.lock() else {
            return false;
        };
        if let Some(session) = map.get_mut(id) {
            session.info.last_access = now_ms();
            return true;
        }
        false
    }

    /// 返回已验证会话的输出目录。
    pub fn session_dir(&self, id: &str) -> Option<PathBuf> {
        if !is_safe_id(id) {
            return None;
        }
        self.inner
            .sessions
            .lock()
            .ok()?
            .get(id)
            .map(|s| s.dir.clone())
    }

    /// 启动一个 ffmpeg HLS 转码会话。
    pub async fn start_session(
        &self,
        state: Arc<AppState>,
        item_id: &str,
        source: PathBuf,
        profile: Profile,
    ) -> Result<SessionInfo, StartError> {
        if !self.available() {
            let msg = if self.inner.enabled {
                "未检测到 ffmpeg，暂不支持转码，请使用直连播放".to_owned()
            } else {
                "转码功能已在配置中禁用，请使用直连播放".to_owned()
            };
            return Err(StartError::Unavailable(msg));
        }
        self.cleanup_idle(&state);
        {
            let map = self
                .inner
                .sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if map.len() >= self.inner.max_sessions {
                return Err(StartError::LimitReached(self.inner.max_sessions));
            }
        }

        let seq = self.inner.seq.fetch_add(1, Ordering::Relaxed);
        let session_id = crate::id::stable_guid(&format!("transcode:{item_id}:{seq}:{}", now_ms()))
            .replace('-', "");
        let dir = self.inner.base_dir.join(&session_id);
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| StartError::Failed(format!("无法创建转码会话目录：{e}")))?;

        let ffmpeg = self.inner.ffmpeg.clone().expect("已探测到 ffmpeg");
        let playlist = dir.join("index.m3u8");
        let mut child = Command::new(&ffmpeg)
            .arg("-y")
            .arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-i")
            .arg(&source)
            .args(profile.args())
            .arg("-f")
            .arg("hls")
            .arg("-hls_time")
            .arg("6")
            .arg("-hls_list_size")
            .arg("0")
            .arg("-hls_segment_filename")
            .arg(dir.join("segment_%05d.ts"))
            .arg(&playlist)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| StartError::Failed(format!("无法启动 ffmpeg：{e}")))?;

        // 等待首个播放列表落盘，避免客户端首次请求拿到 404。
        let deadline = tokio::time::Instant::now() + Duration::from_millis(STARTUP_WAIT_MS);
        loop {
            if let Ok(meta) = tokio::fs::metadata(&playlist).await {
                if meta.len() > 0 {
                    break;
                }
            }
            if let Ok(Some(status)) = child.try_wait() {
                let _ = tokio::fs::remove_dir_all(&dir).await;
                return Err(StartError::Failed(format!(
                    "ffmpeg 转码启动失败（退出码 {}），请检查媒体格式",
                    status.code().unwrap_or(-1)
                )));
            }
            if tokio::time::Instant::now() >= deadline {
                let _ = child.kill().await;
                let _ = tokio::fs::remove_dir_all(&dir).await;
                return Err(StartError::Failed(
                    "ffmpeg 转码启动超时，请稍后重试".to_owned(),
                ));
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let (stop_tx, stop_rx) = oneshot::channel::<()>();
        let now = now_ms();
        let info = SessionInfo {
            session_id: session_id.clone(),
            item_id: item_id.to_owned(),
            profile: profile.as_str().to_owned(),
            created_at: now,
            last_access: now,
            playlist_url: format!("/api/v1/transcode/{session_id}/index.m3u8"),
        };
        {
            let mut map = self
                .inner
                .sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            map.insert(
                session_id.clone(),
                Session {
                    info: info.clone(),
                    dir: dir.clone(),
                    stop_tx: Some(stop_tx),
                },
            );
        }

        // 独立监听进程退出：正常转码完成后仍保留 HLS 文件，供客户端拉取播放列表与分片，
        // 由显式停止或 10 分钟空闲回收清理；异常结束则立即清理并广播。
        let inner = self.inner.clone();
        let sid = session_id.clone();
        let ended_info = info.clone();
        tokio::spawn(async move {
            let reason = tokio::select! {
                status = child.wait() => match status {
                    Ok(s) if s.success() => "completed",
                    _ => "failed",
                },
                _ = stop_rx => {
                    let _ = child.kill().await;
                    "stopped"
                }
            };
            if reason == "completed" {
                state.emit(
                    "TRANSCODE_SESSION_ENDED",
                    json!({
                        "sessionId": sid,
                        "itemId": ended_info.item_id,
                        "profile": ended_info.profile,
                        "reason": "completed",
                    }),
                );
            } else {
                TranscodeManager { inner }.finish_session(&sid, reason, &state);
            }
        });
        Ok(info)
    }

    /// 主动停止会话并广播事件。
    pub fn stop(&self, id: &str, state: &Arc<AppState>) -> bool {
        if !is_safe_id(id) {
            return false;
        }
        let removed = self
            .inner
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
        let Some(session) = removed else { return false };
        if let Some(tx) = session.stop_tx {
            let _ = tx.send(());
        }
        let dir = session.dir.clone();
        tokio::spawn(async move {
            let _ = tokio::fs::remove_dir_all(&dir).await;
        });
        state.emit(
            "TRANSCODE_SESSION_STOPPED",
            json!({
                "sessionId": id,
                "itemId": session.info.item_id,
                "profile": session.info.profile,
                "reason": "stopped",
            }),
        );
        true
    }

    /// 惰性回收 10 分钟无访问的会话。
    fn cleanup_idle(&self, state: &Arc<AppState>) {
        let now = now_ms();
        let expired: Vec<Session> = {
            let mut map = self
                .inner
                .sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let ids: Vec<String> = map
                .iter()
                .filter(|(_, s)| now.saturating_sub(s.info.last_access) > IDLE_TTL_MS)
                .map(|(k, _)| k.clone())
                .collect();
            ids.iter().filter_map(|id| map.remove(id)).collect()
        };
        for session in expired {
            if let Some(tx) = session.stop_tx {
                let _ = tx.send(());
            }
            let dir = session.dir.clone();
            tokio::spawn(async move {
                let _ = tokio::fs::remove_dir_all(&dir).await;
            });
            state.emit(
                "TRANSCODE_SESSION_STOPPED",
                json!({
                    "sessionId": session.info.session_id,
                    "itemId": session.info.item_id,
                    "profile": session.info.profile,
                    "reason": "idle_timeout",
                }),
            );
        }
    }

    /// ffmpeg 进程结束后的收尾：防止重复清理与重复广播。
    fn finish_session(&self, id: &str, reason: &str, state: &Arc<AppState>) {
        let removed = self
            .inner
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
        let Some(session) = removed else { return };
        if let Some(tx) = session.stop_tx {
            let _ = tx.send(());
        }
        let dir = session.dir.clone();
        tokio::spawn(async move {
            let _ = tokio::fs::remove_dir_all(&dir).await;
        });
        state.emit(
            "TRANSCODE_SESSION_ENDED",
            json!({
                "sessionId": id,
                "itemId": session.info.item_id,
                "profile": session.info.profile,
                "reason": reason,
            }),
        );
    }
}

/// 会话 ID 仅允许十六进制字符，杜绝路径穿越。
pub fn is_safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_hexdigit())
}

/// 按配置路径 → PATH → 本机常见位置探测 ffmpeg。
fn probe_ffmpeg(configured: &str) -> Option<PathBuf> {
    let candidate = PathBuf::from(configured.trim());
    if !candidate.as_os_str().is_empty() && candidate.is_file() {
        return Some(candidate);
    }
    #[cfg(windows)]
    let exe = "ffmpeg.exe";
    #[cfg(not(windows))]
    let exe = "ffmpeg";
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            let path = dir.join(exe);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    let common = [
        r"C:\Users\LHAQI\.dsh-wallpaper-engine\ffmpeg\ffmpeg.exe",
        r"D:\Tools\FFmpegGUI_V3.5.8_full\ffmpeg.exe",
        r"C:\ffmpeg\bin\ffmpeg.exe",
        "/usr/bin/ffmpeg",
        "/usr/local/bin/ffmpeg",
    ];
    common.iter().map(PathBuf::from).find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_parse_and_map_args() {
        assert_eq!(Profile::parse("Remux"), Some(Profile::Remux));
        assert_eq!(Profile::parse("audio"), Some(Profile::Audio));
        assert_eq!(Profile::parse("H264"), Some(Profile::H264));
        assert_eq!(Profile::parse("vp9"), None);
        assert_eq!(
            Profile::Audio.args(),
            &["-c:v", "copy", "-c:a", "aac", "-b:a", "192k"]
        );
    }

    #[test]
    fn session_id_rejects_traversal() {
        assert!(is_safe_id("a1b2c3"));
        assert!(!is_safe_id("../etc"));
        assert!(!is_safe_id("a/b"));
        assert!(!is_safe_id(""));
    }

    #[test]
    fn disabled_manager_is_unavailable() {
        let cfg = TranscodeConfig {
            enabled: false,
            ..Default::default()
        };
        let mgr = TranscodeManager::new(&cfg, Path::new("target/test-transcode"));
        assert!(!mgr.available());
        assert_eq!(mgr.inner.max_sessions, 2);
    }
}
