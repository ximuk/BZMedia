//! 插件、通知与计划任务的持久化数据结构（写 state.json，兼容旧文件）。

use serde::{Deserialize, Serialize};
use serde_json::Map;
use std::collections::BTreeMap;

use crate::plugin::store::StoreConfig;

pub const TASK_STARTUP_SCAN: &str = "startup-scan";
pub const TASK_PERIODIC_SCAN: &str = "periodic-scan";
pub const TASK_METADATA_REFRESH: &str = "metadata-refresh";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginState {
    pub id: String,
    pub version: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub config: Map<String, serde_json::Value>,
    #[serde(default)]
    pub installed_at: String,
    #[serde(default)]
    pub last_health: Option<String>,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationDestination {
    pub id: String,
    pub name: String,
    pub provider: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
    #[serde(default)]
    pub events: Vec<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_status: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryRecord {
    pub id: String,
    pub destination_id: String,
    pub destination_name: String,
    pub event: String,
    pub status: String,
    pub message: String,
    pub at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledTaskState {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub interval_minutes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationState {
    #[serde(default)]
    pub destinations: Vec<NotificationDestination>,
    #[serde(default)]
    pub deliveries: Vec<DeliveryRecord>,
    #[serde(default)]
    pub store: StoreConfig,
}

pub fn default_scheduled_tasks() -> BTreeMap<String, ScheduledTaskState> {
    let mut tasks = BTreeMap::new();
    tasks.insert(
        TASK_STARTUP_SCAN.to_owned(),
        ScheduledTaskState {
            enabled: true,
            interval_minutes: 0,
        },
    );
    tasks.insert(
        TASK_PERIODIC_SCAN.to_owned(),
        ScheduledTaskState {
            enabled: false,
            interval_minutes: 30,
        },
    );
    tasks.insert(
        TASK_METADATA_REFRESH.to_owned(),
        ScheduledTaskState {
            enabled: false,
            interval_minutes: 60,
        },
    );
    tasks
}
