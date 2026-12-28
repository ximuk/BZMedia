//! 插件宿主：进程生命周期、启动发现、启停/配置、事件分发与元数据补充 provider。

use crate::{
    id::stable_guid,
    metadata::{Metadata, MetadataHint, MetadataProvider},
    plugin::{
        builtin::{send_webhook, BUILTIN_WEBHOOK},
        manifest::{event_matches, is_valid_event, validate_config, Manifest},
        rpc::{
            PluginProcess, HEALTH_TIMEOUT, HELLO_TIMEOUT, METADATA_TIMEOUT, NOTIFICATION_TIMEOUT,
        },
        state::{DeliveryRecord, NotificationDestination, PluginState},
        store::{self, StoreEntry},
    },
    state::{now_ms, RuntimeState},
};
use serde_json::{json, Map, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;

mod chrono_like {
    use std::time::{SystemTime, UNIX_EPOCH};
    pub fn iso_now() -> String {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        // 仅使用 UTC 秒级 ISO-8601 字符串，无需额外时间依赖。
        let days = secs / 86400;
        let rem = secs % 86400;
        let (hour, min, sec) = (rem / 3600, (rem % 3600) / 60, rem % 60);
        let (year, month, day) = civil_from_days(days as i64);
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
    }
    fn civil_from_days(z: i64) -> (i64, u32, u32) {
        let z = z + 719468;
        let era = if z >= 0 { z } else { z - 146096 } / 146097;
        let doe = (z - era * 146097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let y = yoe as i64 + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
    }
}

/// 供 REST 层创建通知目标时生成 UTC ISO-8601 时间戳。
pub fn iso_now() -> String {
    chrono_like::iso_now()
}

pub struct PluginHost {
    data_dir: PathBuf,
    runtime: Arc<RuntimeState>,
    processes: Mutex<HashMap<String, PluginProcess>>,
}

const MAX_PAGE_SIZE: usize = 200;

impl PluginHost {
    pub async fn new(data_dir: PathBuf, runtime: Arc<RuntimeState>) -> Arc<Self> {
        let host = Arc::new(Self {
            data_dir,
            runtime,
            processes: Mutex::new(HashMap::new()),
        });
        host.refresh_installed().await;
        host
    }

    #[allow(dead_code)]
    pub fn data_dir(&self) -> &PathBuf {
        &self.data_dir
    }

    #[allow(dead_code)]
    pub fn runtime(&self) -> &Arc<RuntimeState> {
        &self.runtime
    }

    fn config_path(&self, id: &str) -> PathBuf {
        store::plugin_dir(&self.data_dir, id).join("config.json")
    }

    fn read_config(&self, id: &str) -> Map<String, Value> {
        std::fs::read_to_string(self.config_path(id))
            .ok()
            .and_then(|text| serde_json::from_str::<Map<String, Value>>(&text).ok())
            .unwrap_or_default()
    }

    fn write_config(&self, id: &str, config: &Map<String, Value>) -> Result<(), String> {
        let path = self.config_path(id);
        let json = serde_json::to_vec_pretty(config).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| format!("写入插件配置失败: {e}"))
    }

    fn audit(&self, kind: &str, message: impl Into<String>, ok: bool) {
        self.runtime.audit(kind, message, ok);
    }

    /// 启动时发现插件目录、补齐 state.json 条目并拉起已启用插件。
    pub async fn refresh_installed(&self) {
        let discovered = store::discover(&self.data_dir);
        let mut states = self.runtime.plugins();
        let mut by_id: HashMap<String, PluginState> = states
            .drain(..)
            .map(|state| (state.id.clone(), state))
            .collect();
        for (manifest, dir) in &discovered {
            let config = self.read_config(&manifest.id);
            let entry = by_id
                .entry(manifest.id.clone())
                .or_insert_with(|| PluginState {
                    id: manifest.id.clone(),
                    version: manifest.version.clone(),
                    enabled: false,
                    config,
                    installed_at: iso_now(),
                    last_health: None,
                    last_error: None,
                    source: "local".to_owned(),
                });
            if entry.version != manifest.version {
                entry.version = manifest.version.clone();
                entry.last_error = None;
            }
            if entry.enabled {
                if let Err(err) = self.spawn_plugin(manifest, dir).await {
                    entry.last_error = Some(err.clone());
                    self.audit(
                        "plugin",
                        format!("插件 {} 启动失败: {err}", manifest.id),
                        false,
                    );
                }
            }
        }
        by_id.retain(|id, _| discovered.iter().any(|(m, _)| &m.id == id));
        let mut states: Vec<PluginState> = by_id.into_values().collect();
        states.sort_by(|a, b| a.id.cmp(&b.id));
        let _ = self.runtime.replace_plugins(states);
    }

    fn manifest_for(&self, id: &str) -> Option<(Manifest, PathBuf)> {
        store::load_installed(&self.data_dir, id).ok()
    }

    async fn spawn_plugin(&self, manifest: &Manifest, dir: &Path) -> Result<(), String> {
        {
            let mut processes = self.processes.lock().await;
            if let Some(proc) = processes.get_mut(&manifest.id) {
                if proc.is_alive() {
                    return Ok(());
                }
            }
            processes.remove(&manifest.id);
        }
        let config = self.read_config(&manifest.id);
        let mut proc = PluginProcess::spawn(dir, manifest, &self.config_path(&manifest.id))?;
        let hello = proc
            .call("plugin.hello", json!({ "config": config }), HELLO_TIMEOUT)
            .await?;
        let ok = hello.get("ok").and_then(Value::as_bool).unwrap_or(true);
        if !ok {
            let message = hello
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("plugin.hello 返回失败");
            proc.shutdown().await;
            return Err(message.to_owned());
        }
        self.processes
            .lock()
            .await
            .insert(manifest.id.clone(), proc);
        self.update_state(&manifest.id, |state| {
            state.version = manifest.version.clone();
            state.last_health = Some("ok".to_owned());
            state.last_error = None;
        });
        Ok(())
    }

    fn update_state(&self, id: &str, change: impl FnOnce(&mut PluginState)) {
        let mut states = self.runtime.plugins();
        if let Some(state) = states.iter_mut().find(|s| s.id == id) {
            change(state);
            let _ = self.runtime.replace_plugins(states);
        }
    }

    async fn stop_plugin(&self, id: &str) {
        let mut proc = self.processes.lock().await.remove(id);
        if let Some(proc) = proc.as_mut() {
            proc.shutdown().await;
        }
    }

    pub async fn set_enabled(&self, id: &str, enabled: bool) -> Result<PluginState, String> {
        let (manifest, dir) = self
            .manifest_for(id)
            .ok_or_else(|| format!("插件 {id} 未安装"))?;
        let mut states = self.runtime.plugins();
        let state = states
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| format!("插件 {id} 状态不存在"))?;
        state.enabled = enabled;
        state.version = manifest.version.clone();
        let updated = state.clone();
        self.runtime.replace_plugins(states)?;
        if enabled {
            if let Err(err) = self.spawn_plugin(&manifest, &dir).await {
                self.update_state(id, |s| s.last_error = Some(err.clone()));
                self.audit("plugin", format!("启用插件 {id} 失败: {err}"), false);
                return Err(err);
            }
            self.audit("plugin", format!("启用插件 {id}"), true);
        } else {
            self.stop_plugin(id).await;
            self.audit("plugin", format!("停用插件 {id}"), true);
        }
        Ok(self.runtime.plugin(id).unwrap_or(updated))
    }

    pub fn set_config(&self, id: &str, config: Map<String, Value>) -> Result<PluginState, String> {
        let (manifest, _) = self
            .manifest_for(id)
            .ok_or_else(|| format!("插件 {id} 未安装"))?;
        let validated = validate_config(&manifest, &config)?;
        self.write_config(id, &validated)?;
        self.update_state(id, |state| state.config = validated);
        self.audit("plugin", format!("更新插件 {id} 配置"), true);
        self.runtime
            .plugin(id)
            .ok_or_else(|| format!("插件 {id} 状态不存在"))
    }

    pub fn logs(&self, id: &str, limit: usize) -> (Vec<String>, usize) {
        let logs = self
            .processes
            .try_lock()
            .ok()
            .and_then(|map| map.get(id).map(|proc| proc.logs(limit)))
            .unwrap_or_default();
        let total = logs.len();
        (logs, total)
    }

    pub async fn check_health(&self, id: &str) -> Result<(bool, String, u64), String> {
        let (manifest, dir) = self
            .manifest_for(id)
            .ok_or_else(|| format!("插件 {id} 未安装"))?;
        let started = Instant::now();
        if let Err(err) = self.spawn_plugin(&manifest, &dir).await {
            self.update_state(id, |s| {
                s.last_health = Some("failed".to_owned());
                s.last_error = Some(err.clone());
            });
            self.audit("plugin", format!("插件 {id} 健康检查失败: {err}"), false);
            return Ok((false, err, started.elapsed().as_millis() as u64));
        }
        let config = self.read_config(id);
        let result = {
            let mut processes = self.processes.lock().await;
            match processes.get_mut(id) {
                Some(proc) => {
                    proc.call("plugin.health", json!({ "config": config }), HEALTH_TIMEOUT)
                        .await
                }
                None => Err("插件进程不可用".to_owned()),
            }
        };
        let latency_ms = started.elapsed().as_millis() as u64;
        let (ok, message) = match result {
            Ok(value) => {
                let ok = value.get("ok").and_then(Value::as_bool).unwrap_or(false);
                let message = value
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or(if ok { "ok" } else { "健康检查失败" })
                    .to_owned();
                (ok, message)
            }
            Err(err) => (false, err),
        };
        self.update_state(id, |s| {
            s.last_health = Some(if ok { "ok" } else { "failed" }.to_owned());
            if ok {
                s.last_error = None;
            } else {
                s.last_error = Some(message.clone());
            }
        });
        if !ok {
            self.stop_plugin(id).await;
        }
        self.audit("plugin", format!("插件 {id} 健康检查: {message}"), ok);
        Ok((ok, message, latency_ms))
    }

    fn store_entries(&self) -> Vec<StoreEntry> {
        let config = self.runtime.store_config();
        if !config.enabled || config.url.trim().is_empty() {
            return Vec::new();
        }
        store::load_store(&self.data_dir, &config.url)
            .map(|(entries, _)| entries)
            .unwrap_or_default()
    }

    fn store_versions(&self) -> HashMap<String, String> {
        self.store_entries()
            .into_iter()
            .filter(|e| !e.version.is_empty())
            .map(|e| (e.id, e.version))
            .collect()
    }

    fn plugin_dto(
        &self,
        manifest: &Manifest,
        state: Option<&PluginState>,
        installed: bool,
        store_versions: &HashMap<String, String>,
    ) -> Value {
        let config = state.map(|s| s.config.clone()).unwrap_or_default();
        let configured =
            manifest.config_fields.is_empty() || validate_config(manifest, &config).is_ok();
        let latest = store_versions.get(&manifest.id).cloned();
        let has_update = installed
            && latest
                .as_deref()
                .is_some_and(|v| compare_version(v, &manifest.version) > 0);
        let icon = store::plugin_dir(&self.data_dir, &manifest.id).join("assets/icon.png");
        let icon_url = if installed && icon.is_file() {
            Some(format!("/api/v1/admin/plugins/{}/icon", manifest.id))
        } else {
            None
        };
        json!({
            "id": manifest.id,
            "name": manifest.name,
            "description": manifest.description,
            "version": manifest.version,
            "category": manifest.category,
            "type": manifest.kind,
            "author": manifest.author,
            "installed": installed,
            "enabled": installed && state.is_some_and(|s| s.enabled),
            "configured": configured,
            "available": true,
            "hasUpdate": has_update,
            "latestVersion": latest,
            "capabilities": manifest.capabilities,
            "configFields": manifest.config_fields,
            "permissions": manifest.permissions,
            "iconUrl": icon_url,
        })
    }

    pub fn list_plugins(&self, q: Option<&str>, page: usize, page_size: usize) -> Value {
        let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
        let states = self.runtime.plugins();
        let state_map: HashMap<String, &PluginState> =
            states.iter().map(|s| (s.id.clone(), s)).collect();
        let versions = self.store_versions();
        let mut items: Vec<Value> = Vec::new();
        let mut ids = std::collections::HashSet::new();
        for (manifest, _) in store::discover(&self.data_dir) {
            ids.insert(manifest.id.clone());
            items.push(self.plugin_dto(
                &manifest,
                state_map.get(&manifest.id).copied(),
                true,
                &versions,
            ));
        }
        // 合并商店条目（未安装的插件以最小 manifest 展示）。
        let store_entries = self.store_entries();
        for entry in store_entries {
            if ids.contains(&entry.id) {
                continue;
            }
            let manifest = Manifest {
                format_version: 1,
                api_version: 1,
                id: entry.id.clone(),
                name: if entry.name.is_empty() {
                    entry.id.clone()
                } else {
                    entry.name
                },
                description: entry.description,
                version: if entry.version.is_empty() {
                    "1.0.0".to_owned()
                } else {
                    entry.version
                },
                category: if entry.category.is_empty() {
                    "工具".to_owned()
                } else {
                    entry.category
                },
                kind: if entry.kind.is_empty() {
                    "general".to_owned()
                } else {
                    entry.kind
                },
                author: entry.author,
                runtime: crate::plugin::manifest::RuntimeSpec {
                    kind: "process".to_owned(),
                    command: "python".to_owned(),
                    args: Vec::new(),
                },
                entrypoint: "main.py".to_owned(),
                capabilities: Vec::new(),
                config_fields: Vec::new(),
                permissions: crate::plugin::manifest::Permissions::default(),
            };
            items.push(self.plugin_dto(&manifest, None, false, &versions));
        }
        if let Some(q) = q.map(str::trim).filter(|s| !s.is_empty()) {
            let q = q.to_ascii_lowercase();
            items.retain(|item| {
                ["id", "name", "description", "category"].iter().any(|k| {
                    item.get(*k)
                        .and_then(Value::as_str)
                        .is_some_and(|v| v.to_ascii_lowercase().contains(&q))
                })
            });
        }
        items.sort_by(|a, b| {
            a.get("id")
                .and_then(Value::as_str)
                .cmp(&b.get("id").and_then(Value::as_str))
        });
        let total = items.len();
        let start = (page.saturating_sub(1)) * page_size;
        let page_items = items
            .into_iter()
            .skip(start)
            .take(page_size)
            .collect::<Vec<_>>();
        json!({ "items": page_items, "total": total, "page": page, "pageSize": page_size })
    }

    pub fn installed_plugins(&self) -> Value {
        let states = self.runtime.plugins();
        let state_map: HashMap<String, &PluginState> =
            states.iter().map(|s| (s.id.clone(), s)).collect();
        let versions = self.store_versions();
        let items: Vec<Value> = store::discover(&self.data_dir)
            .into_iter()
            .map(|(manifest, _)| {
                self.plugin_dto(
                    &manifest,
                    state_map.get(&manifest.id).copied(),
                    true,
                    &versions,
                )
            })
            .collect();
        let total = items.len();
        json!({ "items": items, "total": total })
    }

    /// 按插件 id 返回完整 PluginDto，供启停/配置接口回显。
    pub fn plugin_dto_by_id(&self, id: &str) -> Option<Value> {
        let (manifest, _) = store::discover(&self.data_dir)
            .into_iter()
            .find(|(m, _)| m.id == id)?;
        let state = self.runtime.plugins().into_iter().find(|s| s.id == id);
        Some(self.plugin_dto(&manifest, state.as_ref(), true, &self.store_versions()))
    }

    pub fn notification_providers(&self) -> Value {
        let mut items = vec![json!({
            "id": BUILTIN_WEBHOOK,
            "name": "内置 Webhook",
            "description": "直接向目标 URL POST JSON，无需外部插件进程",
            "enabled": true,
            "configured": true,
        })];
        let states = self.runtime.plugins();
        let state_map: HashMap<String, &PluginState> =
            states.iter().map(|s| (s.id.clone(), s)).collect();
        for (manifest, _) in store::discover(&self.data_dir) {
            if manifest.kind != "notification" {
                continue;
            }
            let state = state_map.get(&manifest.id).copied();
            let configured = manifest.config_fields.is_empty()
                || state.is_some_and(|s| validate_config(&manifest, &s.config).is_ok());
            items.push(json!({
                "id": manifest.id,
                "name": manifest.name,
                "description": manifest.description,
                "enabled": state.is_some_and(|s| s.enabled),
                "configured": configured,
            }));
        }
        let total = items.len();
        json!({ "items": items, "total": total })
    }

    pub fn check_updates(&self) -> Value {
        let versions = self.store_versions();
        let items: Vec<Value> = store::discover(&self.data_dir)
            .into_iter()
            .filter_map(|(manifest, _)| {
                let latest = versions.get(&manifest.id)?;
                Some(json!({
                    "id": manifest.id,
                    "currentVersion": manifest.version,
                    "latestVersion": latest,
                    "updateAvailable": compare_version(latest, &manifest.version) > 0,
                }))
            })
            .collect();
        let total = items.len();
        json!({ "items": items, "total": total })
    }

    pub async fn install(
        self: &Arc<Self>,
        path: Option<&str>,
        id: Option<&str>,
        url: Option<&str>,
        sha256: Option<&str>,
    ) -> Result<Value, String> {
        let (manifest, _, source) = if let Some(path) =
            path.map(str::trim).filter(|s| !s.is_empty())
        {
            store::install_from_local(&self.data_dir, path, sha256)?
        } else if let Some(url) = url.map(str::trim).filter(|s| !s.is_empty()) {
            let store_cfg = self.runtime.store_config();
            if url.ends_with("index.json") || url.starts_with("plugins/") {
                let id = id.ok_or_else(|| "从商店安装必须指定插件 id".to_owned())?;
                let store_url = if url.starts_with("http://") || url.starts_with("https://") {
                    url.to_owned()
                } else if !store_cfg.url.is_empty() {
                    store_cfg.url.clone()
                } else {
                    url.to_owned()
                };
                store::install_from_store(&self.data_dir, &store_url, id, None, sha256)?
            } else if let Some(id) = id {
                let store_url = store_cfg.url.clone();
                if !store_url.is_empty() && store_cfg.enabled {
                    match store::install_from_store(
                        &self.data_dir,
                        &store_url,
                        id,
                        Some(url),
                        sha256,
                    ) {
                        Ok(installed) => installed,
                        Err(_) => store::install_from_url(&self.data_dir, url, Some(id), sha256)?,
                    }
                } else {
                    store::install_from_url(&self.data_dir, url, Some(id), sha256)?
                }
            } else {
                store::install_from_url(&self.data_dir, url, None, sha256)?
            }
        } else if let Some(id) = id {
            let cfg = self.runtime.store_config();
            if cfg.url.trim().is_empty() {
                return Err("未配置插件商店来源，请提供 path 或 url".to_owned());
            }
            store::install_from_store(&self.data_dir, &cfg.url, id, None, sha256)?
        } else {
            return Err("必须提供 path、id 或 url".to_owned());
        };
        self.attach_installed(&manifest, &source)?;
        self.audit(
            "plugin",
            format!("安装插件 {} ({source})", manifest.id),
            true,
        );
        Ok(self.plugin_dto(
            &manifest,
            self.runtime.plugin(&manifest.id).as_ref(),
            true,
            &self.store_versions(),
        ))
    }

    fn attach_installed(&self, manifest: &Manifest, source: &str) -> Result<(), String> {
        let mut states = self.runtime.plugins();
        let config = self.read_config(&manifest.id);
        if let Some(state) = states.iter_mut().find(|s| s.id == manifest.id) {
            state.version = manifest.version.clone();
            state.source = source.to_owned();
            state.last_error = None;
        } else {
            states.push(PluginState {
                id: manifest.id.clone(),
                version: manifest.version.clone(),
                enabled: false,
                config,
                installed_at: iso_now(),
                last_health: None,
                last_error: None,
                source: source.to_owned(),
            });
        }
        states.sort_by(|a, b| a.id.cmp(&b.id));
        self.runtime.replace_plugins(states)
    }

    pub async fn uninstall(self: &Arc<Self>, id: &str) -> Result<(), String> {
        let state = self
            .runtime
            .plugin(id)
            .ok_or_else(|| format!("插件 {id} 未安装"))?;
        self.stop_plugin(id).await;
        store::uninstall(&self.data_dir, id)?;
        let mut states = self.runtime.plugins();
        states.retain(|s| s.id != id);
        self.runtime.replace_plugins(states)?;
        self.audit(
            "plugin",
            format!("卸载插件 {id}（版本 {}）", state.version),
            true,
        );
        Ok(())
    }

    /// 确保插件进程已启动（仅对已启用插件）。
    async fn ensure_started(&self, id: &str) -> Result<(), String> {
        {
            let mut processes = self.processes.lock().await;
            if processes.get_mut(id).is_some_and(|p| p.is_alive()) {
                return Ok(());
            }
            processes.remove(id);
        }
        let state = self
            .runtime
            .plugin(id)
            .ok_or_else(|| format!("插件 {id} 未安装"))?;
        if !state.enabled {
            return Err(format!("插件 {id} 未启用"));
        }
        let (manifest, dir) = self
            .manifest_for(id)
            .ok_or_else(|| format!("插件 {id} 不存在"))?;
        self.spawn_plugin(&manifest, &dir).await
    }

    /// 在同步 MetadataProvider 中安全执行异步 RPC（tokio 多线程 runtime）。
    pub fn call_plugin_sync(
        &self,
        plugin_id: &str,
        method: &str,
        params: Value,
        limit: Duration,
    ) -> Result<Value, String> {
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => tokio::task::block_in_place(|| {
                handle.block_on(async {
                    self.ensure_started(plugin_id).await?;
                    let config = self.read_config(plugin_id);
                    let mut call_params = params;
                    if let Some(obj) = call_params.as_object_mut() {
                        obj.insert("config".to_owned(), json!(config));
                    }
                    let mut processes = self.processes.lock().await;
                    match processes.get_mut(plugin_id) {
                        Some(proc) => proc.call(method, call_params, limit).await,
                        None => Err("插件进程不可用".to_owned()),
                    }
                })
            }),
            Err(_) => Err("当前线程没有 tokio 运行时".to_owned()),
        }
    }

    pub fn metadata_providers(self: &Arc<Self>) -> Vec<Box<dyn MetadataProvider>> {
        let states = self.runtime.plugins();
        let enabled: std::collections::HashSet<String> = states
            .iter()
            .filter(|s| s.enabled)
            .map(|s| s.id.clone())
            .collect();
        store::discover(&self.data_dir)
            .into_iter()
            .filter(|(m, _)| m.kind == "metadata" && enabled.contains(&m.id))
            .map(|(m, _)| {
                Box::new(PluginMetadataProvider {
                    id: m.id,
                    host: self.clone(),
                }) as Box<dyn MetadataProvider>
            })
            .collect()
    }

    /// 分发通知事件到所有已订阅的启用目标，后台执行不阻塞主流程。
    pub fn dispatch_event(self: &Arc<Self>, event: &str, data: Value, server_name: &str) {
        if !is_valid_event(event) {
            return;
        }
        let payload = json!({
            "event": event,
            "at": iso_now(),
            "server": server_name,
            "data": data,
        });
        let destinations: Vec<NotificationDestination> = self
            .runtime
            .notification_state()
            .destinations
            .into_iter()
            .filter(|d| d.enabled && event_matches(&d.events, event))
            .collect();
        for destination in destinations {
            let host = self.clone();
            let payload = payload.clone();
            let event = event.to_owned();
            tokio::spawn(async move {
                host.deliver(&destination, &event, &payload).await;
            });
        }
    }

    async fn deliver(
        &self,
        destination: &NotificationDestination,
        event: &str,
        payload: &Value,
    ) -> DeliveryRecord {
        let result = if destination.provider == BUILTIN_WEBHOOK {
            let url = destination.url.clone().unwrap_or_default();
            let payload = payload.clone();
            let secret = destination.secret.clone();
            tokio::task::spawn_blocking(move || send_webhook(&url, secret.as_deref(), &payload))
                .await
                .unwrap_or_else(|e| Err(format!("Webhook 任务失败: {e}")))
        } else {
            self.deliver_plugin(destination, event, payload).await
        };
        let (status, message) = match result {
            Ok(message) => ("ok", message),
            Err(err) => ("failed", err),
        };
        let record = DeliveryRecord {
            id: stable_guid(&format!(
                "delivery:{}:{}:{}",
                destination.id,
                event,
                now_ms()
            )),
            destination_id: destination.id.clone(),
            destination_name: destination.name.clone(),
            event: event.to_owned(),
            status: status.to_owned(),
            message: message.clone(),
            at: iso_now(),
        };
        {
            let mut state = self.runtime.notification_state();
            if let Some(dest) = state
                .destinations
                .iter_mut()
                .find(|d| d.id == destination.id)
            {
                dest.last_status = Some(status.to_owned());
            }
            state.deliveries.insert(0, record.clone());
            state.deliveries.truncate(500);
            let _ = self.runtime.save_destinations(state.destinations.clone());
            let _ = self.runtime.save_deliveries(state.deliveries);
        }
        self.audit(
            "notification",
            format!(
                "通知 {} → {} ({status}): {message}",
                destination.name, event
            ),
            status == "ok",
        );
        record
    }

    async fn deliver_plugin(
        &self,
        destination: &NotificationDestination,
        _event: &str,
        payload: &Value,
    ) -> Result<String, String> {
        let id = &destination.provider;
        let state = self
            .runtime
            .plugin(id)
            .ok_or_else(|| format!("通知插件 {id} 未安装"))?;
        if !state.enabled {
            return Err(format!("通知插件 {id} 未启用"));
        }
        let (manifest, _) = self
            .manifest_for(id)
            .ok_or_else(|| format!("通知插件 {id} 不存在"))?;
        if manifest.kind != "notification" {
            return Err(format!("插件 {id} 不是通知类型"));
        }
        self.ensure_started(id).await?;
        let config = self.read_config(id);
        let mut params = payload.clone();
        if let Some(obj) = params.as_object_mut() {
            obj.insert("config".to_owned(), json!(config));
        }
        let result = {
            let mut processes = self.processes.lock().await;
            match processes.get_mut(id) {
                Some(proc) => {
                    proc.call("notification.send", params, NOTIFICATION_TIMEOUT)
                        .await
                }
                None => Err("插件进程不可用".to_owned()),
            }
        };
        match result {
            Ok(value) => {
                let ok = value.get("ok").and_then(Value::as_bool).unwrap_or(true);
                if ok {
                    Ok(value
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("ok")
                        .to_owned())
                } else {
                    Err(value
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("插件通知发送失败")
                        .to_owned())
                }
            }
            Err(err) => Err(err),
        }
    }

    pub async fn test_destination(
        &self,
        destination_id: &str,
    ) -> Result<(bool, String, DeliveryRecord), String> {
        let state = self.runtime.notification_state();
        let destination = state
            .destinations
            .iter()
            .find(|d| d.id == destination_id)
            .cloned()
            .ok_or_else(|| "通知目标不存在".to_owned())?;
        let event = destination
            .events
            .iter()
            .find(|e| e.as_str() != "*" && is_valid_event(e))
            .cloned()
            .unwrap_or_else(|| "MEDIA_ADDED".to_owned());
        let payload = json!({
            "event": event,
            "at": iso_now(),
            "server": "BZMedia",
            "data": { "message": "测试通知", "test": true },
        });
        let delivery = self.deliver(&destination, &event, &payload).await;
        let ok = delivery.status == "ok";
        let message = delivery.message.clone();
        Ok((ok, message, delivery))
    }

    pub async fn retry_delivery(&self, delivery_id: &str) -> Result<DeliveryRecord, String> {
        let state = self.runtime.notification_state();
        let original = state
            .deliveries
            .iter()
            .find(|d| d.id == delivery_id)
            .cloned()
            .ok_or_else(|| "投递记录不存在".to_owned())?;
        let destination = state
            .destinations
            .iter()
            .find(|d| d.id == original.destination_id)
            .cloned()
            .ok_or_else(|| "通知目标已删除".to_owned())?;
        let payload = json!({
            "event": original.event,
            "at": iso_now(),
            "server": "BZMedia",
            "data": { "message": "重试投递", "retryOf": original.id },
        });
        Ok(self.deliver(&destination, &original.event, &payload).await)
    }
}

fn parse_metadata(value: &Value, plugin_id: &str) -> Option<Metadata> {
    let item = if value.is_array() {
        value.as_array()?.first()?
    } else {
        value
    };
    let title = item.get("title")?.as_str()?.trim();
    if title.is_empty() {
        return None;
    }
    let year = item.get("year").and_then(|v| {
        v.as_u64().map(|n| n as u32).or_else(|| {
            v.as_str()
                .and_then(|s| s.chars().take(4).collect::<String>().parse().ok())
        })
    });
    let overview = item
        .get("overview")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let season = item.get("season").and_then(Value::as_u64).map(|v| v as u32);
    let episode = item
        .get("episode")
        .and_then(Value::as_u64)
        .map(|v| v as u32);
    Some(Metadata {
        title: Some(title.to_owned()),
        year,
        season,
        episode,
        overview: Some(overview),
        poster: None,
        source: format!("plugin:{plugin_id}"),
    })
}

/// 简单的点分数字版本比较，返回 1 / 0 / -1。
pub fn compare_version(a: &str, b: &str) -> i32 {
    let nums = |v: &str| -> Vec<u64> {
        v.trim()
            .trim_start_matches('v')
            .split(|c: char| !c.is_ascii_digit())
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse::<u64>().ok())
            .collect()
    };
    let left = nums(a);
    let right = nums(b);
    for i in 0..left.len().max(right.len()) {
        let l = left.get(i).copied().unwrap_or(0);
        let r = right.get(i).copied().unwrap_or(0);
        if l > r {
            return 1;
        }
        if l < r {
            return -1;
        }
    }
    0
}

pub struct PluginMetadataProvider {
    pub id: String,
    pub host: Arc<PluginHost>,
}

impl MetadataProvider for PluginMetadataProvider {
    fn name(&self) -> &str {
        &self.id
    }

    fn lookup(&self, hint: &MetadataHint<'_>) -> Option<Metadata> {
        let mut params = json!({ "query": hint.title });
        if let Some(year) = hint.year {
            params["year"] = json!(year);
        }
        let value = self
            .host
            .call_plugin_sync(&self.id, "metadata.search", params, METADATA_TIMEOUT)
            .ok()?;
        let metadata = parse_metadata(&value, &self.id)?;
        if metadata.year.is_some() && hint.year.is_some() && metadata.year != hint.year {
            return None;
        }
        Some(metadata)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert_eq!(compare_version("1.2.0", "1.1.9"), 1);
        assert_eq!(compare_version("1.2", "1.2.0"), 0);
        assert_eq!(compare_version("v1.0.9", "1.0.10"), -1);
    }

    #[test]
    fn parses_plugin_metadata() {
        let value = json!([{ "title": "示例电影", "year": "2024", "overview": "简介" }]);
        let meta = parse_metadata(&value, "demo").unwrap();
        assert_eq!(meta.title.as_deref(), Some("示例电影"));
        assert_eq!(meta.year, Some(2024));
        assert_eq!(meta.source, "plugin:demo");
        assert!(parse_metadata(&json!({}), "demo").is_none());
    }
}
