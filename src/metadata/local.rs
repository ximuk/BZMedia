//! 本地元数据：零外部依赖，直接读取媒体同目录的 .meta.json 或 Kodi 风格 .nfo。
//! 优先级：<片名>.meta.json > <片名>.nfo > movie.nfo / tvshow.nfo。

use super::{Metadata, MetadataHint, MetadataProvider};
use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Default)]
pub struct LocalProvider;

#[derive(Debug, Deserialize)]
struct JsonMeta {
    title: Option<String>,
    year: Option<u32>,
    season: Option<u32>,
    episode: Option<u32>,
    overview: Option<String>,
    poster: Option<String>,
}

impl MetadataProvider for LocalProvider {
    fn name(&self) -> &'static str {
        "local"
    }

    fn lookup(&self, hint: &MetadataHint<'_>) -> Option<Metadata> {
        let dir = hint.media_path.parent()?;
        let stem = hint.media_path.file_stem()?.to_str()?;
        let candidates = [
            format!("{stem}.meta.json"),
            format!("{stem}.nfo"),
            "movie.nfo".to_owned(),
            "tvshow.nfo".to_owned(),
        ];
        for name in candidates {
            let path = dir.join(name);
            if !path.is_file() {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let meta = if path.extension().and_then(|e| e.to_str()) == Some("json") {
                parse_json(&text, dir)
            } else {
                parse_nfo(&text, dir)
            };
            if !meta.is_empty() {
                return Some(meta);
            }
        }
        None
    }
}

fn parse_json(text: &str, dir: &Path) -> Metadata {
    let Ok(parsed) = serde_json::from_str::<JsonMeta>(text) else {
        return Metadata::default();
    };
    Metadata {
        title: parsed.title,
        year: parsed.year,
        season: parsed.season,
        episode: parsed.episode,
        overview: parsed.overview,
        poster: parsed.poster.and_then(|p| local_poster(&p, dir)),
        source: "local".to_owned(),
    }
}

fn parse_nfo(xml: &str, dir: &Path) -> Metadata {
    let year = tag_value(xml, &["year", "releasedate"])
        .and_then(|v| v.get(..4).and_then(|y| y.parse::<u32>().ok()))
        .or_else(|| {
            tag_value(xml, &["releasedate", "premiered"])
                .and_then(|v| v.get(..4).and_then(|y| y.parse::<u32>().ok()))
        });
    Metadata {
        title: tag_value(xml, &["title"]),
        year,
        season: tag_value(xml, &["season", "seasonnumber"]).and_then(|v| v.parse().ok()),
        episode: tag_value(xml, &["episode", "episodenumber"]).and_then(|v| v.parse().ok()),
        overview: tag_value(xml, &["plot", "overview", "description"]),
        poster: tag_value(xml, &["thumb", "poster"]).and_then(|v| local_poster(&v, dir)),
        source: "local".to_owned(),
    }
}

/// 轻量 XML 单标签提取：大小写不敏感、支持属性与 CDATA，不引额外解析库。
fn tag_value(xml: &str, names: &[&str]) -> Option<String> {
    let lower = xml.to_ascii_lowercase();
    for name in names {
        let target = name.to_ascii_lowercase();
        let open = format!("<{target}");
        let close = format!("</{target}>");
        let mut from = 0;
        while let Some(pos) = lower[from..].find(&open) {
            let start = from + pos;
            let after = start + open.len();
            let rest = &lower[after..];
            if !rest.starts_with('>')
                && !rest.starts_with(' ')
                && !rest.starts_with('\t')
                && !rest.starts_with('\n')
            {
                from = after;
                continue;
            }
            let Some(gt) = rest.find('>') else { break };
            let content_start = after + gt + 1;
            let Some(end_rel) = lower[content_start..].find(&close) else {
                break;
            };
            let raw = &xml[content_start..content_start + end_rel];
            let text = raw.trim();
            let text = text
                .strip_prefix("<![CDATA[")
                .and_then(|s| s.strip_suffix("]]>"))
                .unwrap_or(text);
            let decoded = decode_entities(text.trim());
            if !decoded.is_empty() {
                return Some(decoded);
            }
            from = content_start + end_rel + close.len();
        }
    }
    None
}

fn decode_entities(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

/// 仅接受同目录图片文件名，忽略远程 URL 与任何路径穿越。
fn local_poster(raw: &str, dir: &Path) -> Option<PathBuf> {
    if raw.contains("://") || raw.contains('/') || raw.contains('\\') || raw.contains("..") {
        return None;
    }
    let ext = Path::new(raw).extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp") {
        return None;
    }
    let path = dir.join(raw);
    path.is_file().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nfo_extracts_fields() {
        let xml = "<movie><title>云尾 &amp; 星图</title><year>2024</year><plot><![CDATA[一段简介]]></plot><thumb>poster.jpg</thumb></movie>";
        let dir = Path::new("D:/media/movies/A");
        let meta = parse_nfo(xml, dir);
        assert_eq!(meta.title.as_deref(), Some("云尾 & 星图"));
        assert_eq!(meta.year, Some(2024));
        assert_eq!(meta.overview.as_deref(), Some("一段简介"));
        assert_eq!(meta.poster, None); // 测试目录无实际图片
    }

    #[test]
    fn json_extracts_fields() {
        let json = r#"{"title":"白泽","year":2025,"overview":"简介","poster":"cover.png"}"#;
        let meta = parse_json(json, Path::new("D:/media/movies/B"));
        assert_eq!(meta.title.as_deref(), Some("白泽"));
        assert_eq!(meta.season, None);
        assert_eq!(meta.source, "local");
    }

    #[test]
    fn local_poster_rejects_remote_and_traversal() {
        let dir = Path::new("D:/media");
        assert_eq!(local_poster("https://example.com/a.jpg", dir), None);
        assert_eq!(local_poster("../a.jpg", dir), None);
        assert_eq!(local_poster("a.txt", dir), None);
    }
}
