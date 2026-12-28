//! 插件子进程 JSON 行 RPC：超时、4MiB 响应上限与 stderr 环形日志。

use crate::plugin::manifest::Manifest;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    path::Path,
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, BufWriter},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::Mutex as AsyncMutex,
    task::JoinHandle,
    time::timeout,
};

pub const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
pub const STDERR_RING: usize = 200;
pub const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
pub const HEALTH_TIMEOUT: Duration = Duration::from_secs(5);
pub const METADATA_TIMEOUT: Duration = Duration::from_secs(8);
pub const NOTIFICATION_TIMEOUT: Duration = Duration::from_secs(10);
pub const SHUTDOWN_GRACE: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RpcError {
    #[serde(default)]
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct RpcEnvelope {
    pub id: String,
    pub result: Option<Value>,
    pub error: Option<RpcError>,
}

/// 解析单行 JSON-RPC 响应；非法行、缺少 id 均视为协议错误。
pub fn parse_rpc_line(line: &str) -> Result<RpcEnvelope, String> {
    let value: Value =
        serde_json::from_str(line.trim()).map_err(|e| format!("RPC 响应不是合法 JSON: {e}"))?;
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "RPC 响应缺少 id".to_owned())?
        .to_owned();
    let error = match value.get("error") {
        Some(Value::String(message)) => Some(RpcError {
            code: "PLUGIN_ERROR".to_owned(),
            message: message.clone(),
        }),
        Some(err @ Value::Object(_)) => Some(
            serde_json::from_value::<RpcError>(err.clone()).unwrap_or(RpcError {
                code: "PLUGIN_ERROR".to_owned(),
                message: err.to_string(),
            }),
        ),
        _ => None,
    };
    Ok(RpcEnvelope {
        id,
        result: value.get("result").cloned(),
        error,
    })
}

pub fn push_stderr_line(logs: &Arc<Mutex<VecDeque<String>>>, line: String) {
    if let Ok(mut guard) = logs.lock() {
        if guard.len() >= STDERR_RING {
            guard.pop_front();
        }
        guard.push_back(line);
    }
}

pub struct PluginProcess {
    pub id: String,
    child: Option<Child>,
    stdin: Option<BufWriter<ChildStdin>>,
    stdout: Option<BufReader<ChildStdout>>,
    logs: Arc<Mutex<VecDeque<String>>>,
    stderr_task: Option<JoinHandle<()>>,
    call_lock: AsyncMutex<()>,
    next_id: u64,
}

impl PluginProcess {
    /// 启动插件进程并注入唯一的 BZMEDIA_PLUGIN_CONFIG 环境变量。
    pub fn spawn(
        plugin_dir: &Path,
        manifest: &Manifest,
        config_path: &Path,
    ) -> Result<Self, String> {
        let command = manifest.runtime.command.trim();
        let program = if command.starts_with("./") {
            plugin_dir.join(command.trim_start_matches("./"))
        } else {
            std::path::PathBuf::from(command)
        };
        let mut cmd = Command::new(program);
        cmd.current_dir(plugin_dir)
            .args(&manifest.runtime.args)
            .arg(&manifest.entrypoint)
            .env("BZMEDIA_PLUGIN_CONFIG", config_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("启动插件 {} 失败: {e}", manifest.id))?;
        let stdin = child.stdin.take().map(BufWriter::new);
        let stdout = child.stdout.take().map(BufReader::new);
        let stderr = child.stderr.take().map(BufReader::new);
        let logs = Arc::new(Mutex::new(VecDeque::new()));
        let stderr_logs = logs.clone();
        let stderr_task = stderr.map(|mut pipe| {
            tokio::spawn(async move {
                let mut line = Vec::new();
                loop {
                    line.clear();
                    match pipe.read_until(b'\n', &mut line).await {
                        Ok(0) => break,
                        Ok(_) => push_stderr_line(
                            &stderr_logs,
                            String::from_utf8_lossy(&line).trim_end().to_owned(),
                        ),
                        Err(_) => break,
                    }
                }
            })
        });
        Ok(Self {
            id: manifest.id.clone(),
            child: Some(child),
            stdin,
            stdout,
            logs,
            stderr_task,
            call_lock: AsyncMutex::new(()),
            next_id: 1,
        })
    }

    pub fn logs(&self, limit: usize) -> Vec<String> {
        self.logs
            .lock()
            .map(|guard| {
                let skip = guard.len().saturating_sub(limit);
                guard.iter().skip(skip).cloned().collect()
            })
            .unwrap_or_default()
    }

    pub fn is_alive(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }

    /// 发起一次 JSON 行 RPC 调用，严格限制响应体积与耗时。
    pub async fn call(
        &mut self,
        method: &str,
        params: Value,
        limit: Duration,
    ) -> Result<Value, String> {
        let _guard = self.call_lock.lock().await;
        let id = format!("bz-{}-{}", self.id, self.next_id);
        self.next_id += 1;
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| "插件 stdin 不可用".to_owned())?;
        let stdout = self
            .stdout
            .as_mut()
            .ok_or_else(|| "插件 stdout 不可用".to_owned())?;
        let request = json!({ "id": id, "method": method, "params": params });
        let line = format!(
            "{}\n",
            serde_json::to_string(&request).map_err(|e| e.to_string())?
        );
        stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|e| format!("写入插件 stdin 失败: {e}"))?;
        stdin
            .flush()
            .await
            .map_err(|e| format!("刷新插件 stdin 失败: {e}"))?;

        let mut total_bytes = 0usize;
        let mut buffer = Vec::new();
        let result = timeout(limit, async {
            loop {
                buffer.clear();
                let read = stdout
                    .read_until(b'\n', &mut buffer)
                    .await
                    .map_err(|e| format!("读取插件 stdout 失败: {e}"))?;
                if read == 0 {
                    return Err("插件进程已退出".to_owned());
                }
                total_bytes += read;
                if total_bytes > MAX_RESPONSE_BYTES {
                    return Err("插件响应超过 4MiB 上限".to_owned());
                }
                let line = String::from_utf8_lossy(&buffer);
                let envelope = match parse_rpc_line(&line) {
                    Ok(envelope) => envelope,
                    // 忽略插件打印到 stdout 的非协议行，继续等待对应 id 的响应。
                    Err(_) => continue,
                };
                if envelope.id != id {
                    continue;
                }
                if let Some(err) = envelope.error {
                    return Err(format!("{}: {}", err.code, err.message));
                }
                return Ok(envelope.result.unwrap_or(Value::Null));
            }
        })
        .await
        .map_err(|_| format!("插件方法 {method} 超时（{}ms）", limit.as_millis()))?;
        drop(_guard);
        if result.is_err() {
            self.mark_broken().await;
        }
        result
    }

    /// 尝试优雅关闭，500ms 宽限后强制 kill。
    pub async fn shutdown(&mut self) {
        if self.is_alive() {
            let _ = timeout(
                SHUTDOWN_GRACE,
                self.call("plugin.shutdown", json!({}), SHUTDOWN_GRACE),
            )
            .await;
        }
        self.mark_broken().await;
    }

    async fn mark_broken(&mut self) {
        self.stdin.take();
        self.stdout.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
        if let Some(task) = self.stderr_task.take() {
            task.abort();
        }
    }
}

impl Drop for PluginProcess {
    fn drop(&mut self) {
        self.stdin.take();
        self.stdout.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.start_kill();
        }
        if let Some(task) = self.stderr_task.take() {
            task.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_result_and_error_lines() {
        let ok = parse_rpc_line(r#"{"id":"1","result":{"ok":true}}"#).unwrap();
        assert_eq!(ok.id, "1");
        assert_eq!(ok.result, Some(json!({"ok": true})));
        assert!(ok.error.is_none());
        let err =
            parse_rpc_line(r#"{"id":"2","error":{"code":"E_FAIL","message":"boom"}}"#).unwrap();
        assert_eq!(err.error.unwrap().code, "E_FAIL");
        assert!(parse_rpc_line("not json").is_err());
        assert!(parse_rpc_line(r#"{"result":1}"#).is_err());
    }

    #[test]
    fn stderr_ring_keeps_last_200_lines() {
        let logs = Arc::new(Mutex::new(VecDeque::new()));
        for i in 0..250 {
            push_stderr_line(&logs, format!("line-{i}"));
        }
        let lines = logs.lock().unwrap();
        assert_eq!(lines.len(), STDERR_RING);
        assert_eq!(lines.front().unwrap(), "line-50");
        assert_eq!(lines.back().unwrap(), "line-249");
    }

    #[test]
    fn response_limit_is_4mib() {
        assert_eq!(MAX_RESPONSE_BYTES, 4 * 1024 * 1024);
    }
}
