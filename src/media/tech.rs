//! 读取 Emby 风格的 <文件名>-mediainfo.json 技术信息，替代 .strm 指针文件的字节数。
//! 仅解析本地只读 sidecar，不修改原文件，不发起网络请求。

use serde_json::Value;
use std::{fs, path::Path};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TechInfo {
    pub size: Option<u64>,
    pub run_time_ticks: Option<u64>,
    pub bitrate: Option<u64>,
    pub resolution: Option<String>,
}

impl TechInfo {
    pub fn is_empty(&self) -> bool {
        self.size.is_none()
            && self.run_time_ticks.is_none()
            && self.bitrate.is_none()
            && self.resolution.is_none()
    }
}

/// 优先读取 <stem>-mediainfo.json，其次 <stem>.mediainfo.json。
pub fn read_sidecar(media_path: &Path) -> Option<TechInfo> {
    let dir = media_path.parent()?;
    let stem = media_path.file_stem()?.to_str()?;
    for name in [
        format!("{stem}-mediainfo.json"),
        format!("{stem}.mediainfo.json"),
    ] {
        let path = dir.join(name);
        if !path.is_file() {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if let Some(info) = parse(&text) {
            return Some(info);
        }
    }
    None
}

pub fn parse(text: &str) -> Option<TechInfo> {
    let root: Value = serde_json::from_str(text).ok()?;
    let entry = root.as_array().and_then(|a| a.first()).unwrap_or(&root);
    let source = entry.get("MediaSourceInfo").unwrap_or(entry);
    let size = u64_field(source, "Size");
    let run_time_ticks = u64_field(source, "RunTimeTicks");
    let bitrate = u64_field(source, "Bitrate");
    let resolution = source
        .get("MediaStreams")
        .and_then(Value::as_array)
        .and_then(|streams| {
            streams.iter().find(|s| {
                s.get("Type")
                    .and_then(Value::as_str)
                    .is_some_and(|t| t.eq_ignore_ascii_case("video"))
            })
        })
        .and_then(|v| v.get("Height").and_then(Value::as_i64))
        .map(resolution_label);
    let info = TechInfo {
        size,
        run_time_ticks,
        bitrate,
        resolution,
    };
    (!info.is_empty()).then_some(info)
}

fn u64_field(value: &Value, key: &str) -> Option<u64> {
    value.get(key).and_then(Value::as_u64).or_else(|| {
        value
            .get(key)
            .and_then(Value::as_str)
            .and_then(|s| s.parse().ok())
    })
}

fn resolution_label(height: i64) -> String {
    match height {
        h if h >= 2160 => "4K".to_owned(),
        h if h >= 1440 => "1440p".to_owned(),
        h if h >= 1080 => "1080p".to_owned(),
        h if h >= 720 => "720p".to_owned(),
        _ => "SD".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_emby_mediainfo_array() {
        let text = r#"[{"MediaSourceInfo":{"Size":13662068288,"RunTimeTicks":28497331660,"Bitrate":38353256,"MediaStreams":[{"Type":"VIDEO","Height":2160},{"Type":"AUDIO","Channels":6}]}}]"#;
        let info = parse(text).unwrap();
        assert_eq!(info.size, Some(13662068288));
        assert_eq!(info.run_time_ticks, Some(28497331660));
        assert_eq!(info.bitrate, Some(38353256));
        assert_eq!(info.resolution.as_deref(), Some("4K"));
    }

    #[test]
    fn ignores_invalid_sidecar() {
        assert_eq!(parse("not json"), None);
        assert_eq!(parse("[]"), None);
    }
}
