//! 插件清单解析与严格校验（formatVersion=1, apiVersion=1）。

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;

pub const FORMAT_VERSION: u32 = 1;
pub const API_VERSION: u32 = 1;
pub const CATEGORIES: [&str; 6] = ["媒体", "刮削器", "通知", "工具", "网络", "迁移"];
pub const PLUGIN_TYPES: [&str; 3] = ["metadata", "notification", "general"];
pub const CONFIG_FIELD_TYPES: [&str; 9] = [
    "string", "text", "url", "number", "integer", "boolean", "select", "password", "secret",
];
pub const EVENTS: [&str; 8] = [
    "MEDIA_ADDED",
    "MEDIA_REMOVED",
    "METADATA_UPDATED",
    "SCAN_COMPLETED",
    "SCAN_FAILED",
    "JOB_FAILED",
    "PLAYBACK_STARTED",
    "PLAYBACK_STOPPED",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub format_version: u32,
    pub api_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub version: String,
    #[serde(default)]
    pub category: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub author: String,
    pub runtime: RuntimeSpec,
    pub entrypoint: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub config_fields: Vec<ConfigField>,
    #[serde(default)]
    pub permissions: Permissions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSpec {
    pub kind: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigField {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub field_type: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub options: Option<Vec<String>>,
    #[serde(default)]
    pub sensitive: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Permissions {
    #[serde(default)]
    pub network: bool,
    #[serde(default)]
    pub filesystem: bool,
    #[serde(default)]
    pub host_api: bool,
}

/// 插件 id 仅允许小写字母数字与 -_.，且禁止路径穿越片段。
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id != "."
        && id != ".."
        && !id.contains("..")
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
}

fn is_safe_relative(path: &str) -> bool {
    !path.trim().is_empty()
        && !path.starts_with('/')
        && !path.starts_with('\\')
        && !path.contains("..")
        && !path.contains(':')
        && !path.split(['/', '\\']).any(|part| part.is_empty())
}

pub fn parse_manifest(json: &str) -> Result<Manifest, String> {
    let manifest: Manifest =
        serde_json::from_str(json).map_err(|e| format!("manifest.json 解析失败: {e}"))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

pub fn validate_manifest(manifest: &Manifest) -> Result<(), String> {
    if manifest.format_version != FORMAT_VERSION {
        return Err(format!(
            "不支持的 formatVersion: {}",
            manifest.format_version
        ));
    }
    if manifest.api_version != API_VERSION {
        return Err(format!("不支持的 apiVersion: {}", manifest.api_version));
    }
    if !is_valid_id(&manifest.id) {
        return Err(format!("插件 id 不合法: {}", manifest.id));
    }
    if manifest.name.trim().is_empty() || manifest.name.len() > 120 {
        return Err("插件 name 不能为空且长度不能超过 120".to_owned());
    }
    if manifest.version.trim().is_empty() || manifest.version.len() > 64 {
        return Err("插件 version 不能为空且长度不能超过 64".to_owned());
    }
    if !CATEGORIES.contains(&manifest.category.as_str()) {
        return Err(format!("插件 category 不合法: {}", manifest.category));
    }
    if !PLUGIN_TYPES.contains(&manifest.kind.as_str()) {
        return Err(format!("插件 type 不合法: {}", manifest.kind));
    }
    if manifest.runtime.kind != "process" {
        return Err(format!("不支持的 runtime.kind: {}", manifest.runtime.kind));
    }
    let command = manifest.runtime.command.trim();
    let command_ok = matches!(command, "python" | "python3" | "node")
        || (command.starts_with("./") && is_safe_relative(command.trim_start_matches("./")));
    if !command_ok {
        return Err(format!(
            "不支持的 runtime.command: {}",
            manifest.runtime.command
        ));
    }
    if !is_safe_relative(&manifest.entrypoint) {
        return Err(format!(
            "entrypoint 必须为安全的相对路径: {}",
            manifest.entrypoint
        ));
    }
    let mut keys = HashSet::new();
    for field in &manifest.config_fields {
        if field.key.is_empty()
            || !field
                .key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            || !keys.insert(field.key.clone())
        {
            return Err(format!("configFields.key 不合法或重复: {}", field.key));
        }
        if field.label.trim().is_empty() {
            return Err(format!("configFields[{}].label 不能为空", field.key));
        }
        if !CONFIG_FIELD_TYPES.contains(&field.field_type.as_str()) {
            return Err(format!(
                "configFields[{}].type 不合法: {}",
                field.key, field.field_type
            ));
        }
        if let Some(options) = &field.options {
            if options.is_empty() {
                return Err(format!("configFields[{}].options 不能为空", field.key));
            }
        }
    }
    Ok(())
}

/// 将默认值合并到配置中，不覆盖用户显式设置的值。
pub fn merge_defaults(manifest: &Manifest, config: &Map<String, Value>) -> Map<String, Value> {
    let mut merged = config.clone();
    for field in &manifest.config_fields {
        if !merged.contains_key(&field.key) {
            if let Some(default) = &field.default {
                merged.insert(field.key.clone(), default.clone());
            }
        }
    }
    merged
}

/// 校验配置是否满足 manifest 的 required、type 与 options 约束。
pub fn validate_config(
    manifest: &Manifest,
    config: &Map<String, Value>,
) -> Result<Map<String, Value>, String> {
    let merged = merge_defaults(manifest, config);
    for field in &manifest.config_fields {
        let value = merged.get(&field.key).filter(|v| !v.is_null());
        let present = match value {
            Some(Value::String(s)) => !s.trim().is_empty(),
            Some(Value::Array(a)) => !a.is_empty(),
            Some(_) => true,
            None => false,
        };
        if !present {
            if field.required {
                return Err(format!("缺少必填配置项: {}", field.label));
            }
            continue;
        }
        let value = value.expect("上面已确认存在");
        let type_ok = match field.field_type.as_str() {
            "string" | "text" | "url" | "password" | "secret" | "select" => value.is_string(),
            "number" => value.is_number(),
            "integer" => value.as_i64().is_some(),
            "boolean" => value.is_boolean(),
            _ => true,
        };
        if !type_ok {
            return Err(format!("配置项 {} 类型不正确", field.label));
        }
        if let Some(options) = &field.options {
            if let Some(text) = value.as_str() {
                if !options.iter().any(|o| o == text) {
                    return Err(format!("配置项 {} 不在允许选项中", field.label));
                }
            }
        }
    }
    Ok(merged)
}

pub fn is_valid_event(event: &str) -> bool {
    EVENTS.contains(&event)
}

/// 判断通知目标订阅的事件是否匹配；"*" 表示订阅全部事件。
pub fn event_matches(subscriptions: &[String], event: &str) -> bool {
    subscriptions
        .iter()
        .any(|item| item == "*" || item == event)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!({
            "formatVersion": 1,
            "apiVersion": 1,
            "id": "webhook-notify",
            "name": "Webhook 通知",
            "description": "转发事件",
            "version": "1.0.0",
            "category": "通知",
            "type": "notification",
            "author": "BZMedia",
            "runtime": { "kind": "process", "command": "python", "args": ["-u"] },
            "entrypoint": "main.py",
            "capabilities": ["notification.send"],
            "configFields": [
                { "key": "url", "label": "地址", "type": "url", "required": true },
                { "key": "secret", "label": "密钥", "type": "password", "required": false, "sensitive": true },
                { "key": "mode", "label": "模式", "type": "select", "default": "fast", "options": ["fast", "safe"] }
            ],
            "permissions": { "network": true }
        })
    }

    #[test]
    fn validates_sample_manifest() {
        let m = parse_manifest(&sample().to_string()).unwrap();
        assert_eq!(m.id, "webhook-notify");
        assert!(!m.permissions.host_api);
    }

    #[test]
    fn validates_bundled_example_plugin() {
        let json = include_str!("../../examples/plugins/webhook-notify/manifest.json");
        let m = parse_manifest(json).unwrap();
        assert_eq!(m.id, "webhook-notify");
        assert_eq!(m.kind, "notification");
        assert_eq!(m.entrypoint, "plugin.py");
        assert!(m.permissions.network);
        assert!(validate_config(&m, &serde_json::Map::new()).is_err());
        let mut config = serde_json::Map::new();
        config.insert(
            "targetUrl".to_owned(),
            json!("https://example.invalid/hook"),
        );
        assert!(validate_config(&m, &config).is_ok());
    }

    #[test]
    fn rejects_bad_id_and_api_version() {
        let mut bad = sample();
        bad["id"] = json!("../escape");
        assert!(parse_manifest(&bad.to_string()).is_err());
        let mut bad = sample();
        bad["apiVersion"] = json!(2);
        assert!(parse_manifest(&bad.to_string()).is_err());
        assert!(!is_valid_id("Upper"));
        assert!(is_valid_id("a_b-c.1"));
    }

    #[test]
    fn rejects_bad_runtime_and_fields() {
        let mut bad = sample();
        bad["runtime"]["command"] = json!("bash -c");
        assert!(parse_manifest(&bad.to_string()).is_err());
        let mut bad = sample();
        bad["entrypoint"] = json!("../main.py");
        assert!(parse_manifest(&bad.to_string()).is_err());
        let mut bad = sample();
        bad["configFields"][0]["type"] = json!("unknown");
        assert!(parse_manifest(&bad.to_string()).is_err());
        let mut bad = sample();
        bad["category"] = json!("未知");
        assert!(parse_manifest(&bad.to_string()).is_err());
    }

    #[test]
    fn validates_config_defaults_required_and_options() {
        let m = parse_manifest(&sample().to_string()).unwrap();
        assert!(validate_config(&m, &Map::new()).is_err());
        let mut cfg = Map::new();
        cfg.insert("url".into(), json!("https://example.com/hook"));
        let merged = validate_config(&m, &cfg).unwrap();
        assert_eq!(merged["mode"], json!("fast"));
        cfg.insert("mode".into(), json!("invalid"));
        assert!(validate_config(&m, &cfg).is_err());
    }

    #[test]
    fn filters_notification_events() {
        assert!(event_matches(&["*".into()], "SCAN_COMPLETED"));
        assert!(event_matches(&["MEDIA_ADDED".into()], "MEDIA_ADDED"));
        assert!(!event_matches(&["MEDIA_ADDED".into()], "PLAYBACK_STOPPED"));
        assert!(is_valid_event("JOB_FAILED"));
        assert!(!is_valid_event("UNKNOWN_EVENT"));
    }
}
