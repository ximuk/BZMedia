//! 真实计划任务调度：startup-scan 启动触发，periodic-scan / metadata-refresh 按配置周期执行。

use crate::{
    plugin::state::{TASK_METADATA_REFRESH, TASK_PERIODIC_SCAN, TASK_STARTUP_SCAN},
    server::AppState,
    service::access::Auth,
};
use serde_json::json;
use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// 配置变更轮询间隔（秒）。PUT 计划任务后最多 30 秒生效。
const CONFIG_POLL_SECS: u64 = 30;
/// periodic-scan 与 metadata-refresh 的最小周期（分钟）。
const MIN_INTERVAL_MINUTES: u64 = 5;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// 启动后台调度器；startup-scan 在独立任务中执行，不阻塞 HTTP 服务启动。
pub fn start(state: Arc<AppState>) {
    let tasks = state.runtime.scheduled_tasks();
    if tasks.get(TASK_STARTUP_SCAN).is_some_and(|t| t.enabled) {
        let s = state.clone();
        tokio::spawn(async move {
            run_scan(&s, TASK_STARTUP_SCAN).await;
        });
    }
    for id in [TASK_PERIODIC_SCAN, TASK_METADATA_REFRESH] {
        let s = state.clone();
        tokio::spawn(async move {
            let mut last_run = now_ms();
            loop {
                tokio::time::sleep(Duration::from_secs(CONFIG_POLL_SECS)).await;
                let tasks = s.runtime.scheduled_tasks();
                let Some(task) = tasks.get(id) else { continue };
                if !task.enabled || task.interval_minutes == 0 {
                    continue;
                }
                let interval_ms = task.interval_minutes.max(MIN_INTERVAL_MINUTES) * 60 * 1000;
                if now_ms().saturating_sub(last_run) < interval_ms {
                    continue;
                }
                last_run = now_ms();
                match id {
                    TASK_PERIODIC_SCAN => run_scan(&s, id).await,
                    TASK_METADATA_REFRESH => run_refresh(&s, id).await,
                    _ => {}
                }
            }
        });
    }
}

fn system_auth(state: &Arc<AppState>) -> Option<Auth> {
    let users = state.runtime.users().ok()?;
    let user = users
        .iter()
        .find(|u| !u.is_disabled && u.is_administrator)
        .or_else(|| users.iter().find(|u| !u.is_disabled))?;
    Some(Auth { user: user.clone() })
}

async fn run_scan(state: &Arc<AppState>, source: &str) {
    let job = state.runtime.create_job("scan", Vec::new(), 0);
    state.begin_cancellable();
    let payload = json!({"jobId": job.id, "source": source});
    let auth = match system_auth(state) {
        Some(auth) => auth,
        None => {
            state
                .runtime
                .finish_job(&job.id, 0, "failed", "无可用管理员账号");
            state.runtime.audit(
                "job",
                format!("计划任务 {source} 失败：无可用管理员账号"),
                false,
            );
            state.emit("JOB_FAILED", payload);
            return;
        }
    };
    let s = state.clone();
    let cancel = state.cancel_flag.clone();
    let result = tokio::task::spawn_blocking(move || {
        let result = crate::service::library::perform_scan(&auth, &s);
        (result, cancel.load(std::sync::atomic::Ordering::SeqCst))
    })
    .await;
    match result {
        Ok((Ok(value), false)) => {
            let count = value.get("itemCount").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            state
                .runtime
                .finish_job(&job.id, count, "completed", "计划扫描完成");
            state.emit(
                "SCAN_COMPLETED",
                json!({"jobId": job.id, "source": source, "itemCount": count}),
            );
        }
        Ok((Ok(_), true)) => {
            state
                .runtime
                .finish_job(&job.id, 0, "cancelled", "扫描已取消");
        }
        Ok((Err(err), _)) => {
            let message = err.message();
            state.runtime.finish_job(&job.id, 0, "failed", &message);
            state
                .runtime
                .audit("job", format!("计划任务 {source} 失败：{message}"), false);
            state.emit(
                "JOB_FAILED",
                json!({"jobId": job.id, "source": source, "message": message}),
            );
            state.emit(
                "SCAN_FAILED",
                json!({"jobId": job.id, "source": source, "message": "计划扫描失败"}),
            );
        }
        Err(err) => {
            let message = format!("后台任务异常：{err}");
            state.runtime.finish_job(&job.id, 0, "failed", &message);
            state
                .runtime
                .audit("job", format!("计划任务 {source} 失败：{message}"), false);
            state.emit(
                "JOB_FAILED",
                json!({"jobId": job.id, "source": source, "message": message}),
            );
        }
    }
}

async fn run_refresh(state: &Arc<AppState>, source: &str) {
    let job = state.runtime.create_job("metadata-refresh", Vec::new(), 0);
    state.begin_cancellable();
    let s = state.clone();
    let cancel = state.cancel_flag.clone();
    let result = tokio::task::spawn_blocking(move || {
        let result = crate::service::library::refresh_index_with_cancel(&s, true, Some(&cancel));
        (result, cancel.load(std::sync::atomic::Ordering::SeqCst))
    })
    .await;
    match result {
        Ok((Ok((total, updated)), false)) => {
            state
                .runtime
                .finish_job(&job.id, updated, "completed", "元数据刷新完成");
            state.emit(
                "METADATA_UPDATED",
                json!({"jobId": job.id, "source": source, "total": total, "updated": updated}),
            );
        }
        Ok((Ok(_), true)) => {
            state
                .runtime
                .finish_job(&job.id, 0, "cancelled", "元数据刷新已取消");
        }
        Ok((Err(err), _)) => {
            let message = err.message();
            state.runtime.finish_job(&job.id, 0, "failed", &message);
            state
                .runtime
                .audit("job", format!("计划任务 {source} 失败：{message}"), false);
            state.emit(
                "JOB_FAILED",
                json!({"jobId": job.id, "source": source, "message": message}),
            );
        }
        Err(err) => {
            let message = err.to_string();
            state.runtime.finish_job(&job.id, 0, "failed", &message);
            state
                .runtime
                .audit("job", format!("计划任务 {source} 失败：{message}"), false);
            state.emit(
                "JOB_FAILED",
                json!({"jobId": job.id, "source": source, "message": message}),
            );
        }
    }
}
