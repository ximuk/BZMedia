//! 可选 TMDB 刮削器：默认关闭，启用后仅在本地元数据未命中时查询。
//! 查询结果与海报缓存在 [server] data_dir 下，网络异常静默降级，不影响扫描。

use super::{Metadata, MetadataHint, MetadataProvider};
use crate::config::TmdbConfig;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use ureq::Agent;

const API_BASE: &str = "https://api.themoviedb.org/3";
const IMAGE_BASE: &str = "https://image.tmdb.org/t/p/w500";
const MAX_POSTER_BYTES: u64 = 5 * 1024 * 1024;

pub struct TmdbProvider {
    api_key: String,
    language: String,
    cache_dir: PathBuf,
    poster_dir: PathBuf,
    cache_days: u32,
    agent: Agent,
}

impl TmdbProvider {
    pub fn new(config: &TmdbConfig, data_dir: &Path) -> Result<Self, String> {
        let cache_dir = data_dir.join("metadata-cache");
        let poster_dir = cache_dir.join("posters");
        fs::create_dir_all(&poster_dir).map_err(|e| format!("创建元数据缓存目录失败：{e}"))?;
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(6)))
            .build()
            .into();
        Ok(Self {
            api_key: config.api_key.trim().to_owned(),
            language: if config.language.trim().is_empty() {
                "zh-CN".to_owned()
            } else {
                config.language.trim().to_owned()
            },
            cache_dir,
            poster_dir,
            cache_days: config.cache_days,
            agent,
        })
    }

    fn get_json(&self, path: &str, query: &[(&str, &str)]) -> Option<Value> {
        let url = format!("{API_BASE}{path}");
        let mut request = self
            .agent
            .get(&url)
            .query("api_key", &self.api_key)
            .query("language", &self.language);
        for (key, value) in query {
            request = request.query(key, value);
        }
        match request.call() {
            Ok(mut response) => response.body_mut().read_json::<Value>().ok(),
            Err(err) => {
                eprintln!("[warn] TMDB 请求失败 {path}：{err}");
                None
            }
        }
    }

    fn download_poster(&self, remote_path: &str) -> Option<PathBuf> {
        let remote_path = remote_path.trim().trim_start_matches('/');
        if remote_path.is_empty() || remote_path.contains("..") {
            return None;
        }
        let url = format!("{IMAGE_BASE}/{remote_path}");
        let file = self.poster_dir.join(format!("{}.jpg", short_hash(&url)));
        if file.is_file() {
            return Some(file);
        }
        let response = match self.agent.get(&url).call() {
            Ok(response) => response,
            Err(err) => {
                eprintln!("[warn] TMDB 海报下载失败：{err}");
                return None;
            }
        };
        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !content_type.starts_with("image/") {
            return None;
        }
        let bytes = match response
            .into_body()
            .with_config()
            .limit(MAX_POSTER_BYTES)
            .read_to_vec()
        {
            Ok(bytes) => bytes,
            Err(err) => {
                eprintln!("[warn] TMDB 海报读取失败：{err}");
                return None;
            }
        };
        if fs::write(&file, &bytes).is_err() {
            return None;
        }
        Some(file)
    }

    fn cache_file(&self, hint: &MetadataHint<'_>) -> PathBuf {
        let kind = if hint.is_episode { "tv" } else { "movie" };
        let key = format!(
            "{kind}|{}|{}|{}|{}|{}|{}",
            hint.title,
            hint.year.unwrap_or(0),
            hint.season.unwrap_or(0),
            hint.episode.unwrap_or(0),
            self.language,
            self.cache_days
        );
        self.cache_dir.join(format!("{}.json", short_hash(&key)))
    }

    fn read_cache(&self, path: &Path) -> Option<Metadata> {
        let modified = fs::metadata(path).ok()?.modified().ok()?;
        let age = SystemTime::now().duration_since(modified).ok()?;
        if age > Duration::from_secs(u64::from(self.cache_days) * 86_400) {
            return None;
        }
        let text = fs::read_to_string(path).ok()?;
        let meta: Metadata = serde_json::from_str(&text).ok()?;
        if meta.poster.as_ref().is_some_and(|p| !p.is_file()) {
            return None;
        }
        Some(meta)
    }

    fn lookup_remote(&self, hint: &MetadataHint<'_>) -> Option<Metadata> {
        let kind = if hint.is_episode { "tv" } else { "movie" };
        let year_value = hint.year.map(|year| year.to_string());
        let mut query: Vec<(&str, &str)> = vec![("query", hint.title)];
        if let Some(ref year) = year_value {
            let key = if hint.is_episode {
                "first_air_date_year"
            } else {
                "year"
            };
            query.push((key, year.as_str()));
        }
        let search = self.get_json(&format!("/search/{kind}"), &query)?;
        let result = search.get("results")?.as_array()?.first()?;
        let id = result.get("id")?.as_u64()?;
        let fallback_overview = result
            .get("overview")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let date = result
            .get(if hint.is_episode {
                "first_air_date"
            } else {
                "release_date"
            })
            .and_then(Value::as_str)
            .and_then(|s| s.get(..4))
            .and_then(|s| s.parse::<u32>().ok());
        let fallback_poster = result
            .get("poster_path")
            .and_then(Value::as_str)
            .map(str::to_owned);

        let (overview, poster_path) = if hint.is_episode {
            match (hint.season, hint.episode) {
                (Some(season), Some(episode)) => {
                    let path = format!("/tv/{id}/season/{season}/episode/{episode}");
                    let detail = self.get_json(&path, &[]);
                    let overview = detail
                        .as_ref()
                        .and_then(|v| v.get("overview"))
                        .and_then(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .map(str::to_owned)
                        .or(fallback_overview);
                    let poster = detail
                        .as_ref()
                        .and_then(|v| v.get("still_path"))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .or(fallback_poster);
                    (overview, poster)
                }
                _ => (fallback_overview, fallback_poster),
            }
        } else {
            (fallback_overview, fallback_poster)
        };

        let poster = poster_path.and_then(|p| self.download_poster(&p));
        Some(Metadata {
            title: None, // 沿用文件名解析出的标题，避免外文剧名覆盖本地命名
            year: date,
            season: None,
            episode: None,
            overview,
            poster,
            source: "tmdb".to_owned(),
        })
    }
}

impl MetadataProvider for TmdbProvider {
    fn name(&self) -> &'static str {
        "tmdb"
    }

    fn lookup(&self, hint: &MetadataHint<'_>) -> Option<Metadata> {
        if !hint.force {
            if let Some(cached) = self.read_cache(&self.cache_file(hint)) {
                return Some(cached);
            }
        }
        let meta = self.lookup_remote(hint)?;
        if meta.is_empty() {
            return None;
        }
        if let Ok(text) = serde_json::to_string(&meta) {
            let _ = fs::write(self.cache_file(hint), text);
        }
        Some(meta)
    }
}

/// FNV-1a 64 位短哈希，保证缓存文件名稳定且不含非法字符。
fn short_hash(text: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_hash_is_stable() {
        assert_eq!(short_hash("movie|a|2024"), short_hash("movie|a|2024"));
        assert_ne!(short_hash("movie|a|2024"), short_hash("movie|b|2024"));
        assert_eq!(short_hash("movie|a|2024").len(), 16);
    }

    #[test]
    fn search_result_shape() {
        let body: Value = serde_json::from_str(r#"{"results":[{"id":42,"title":"云尾","release_date":"2024-05-01","overview":"简介","poster_path":"/a.jpg"}]}"#).unwrap();
        let first = &body["results"][0];
        assert_eq!(first["id"].as_u64(), Some(42));
        assert_eq!(
            first["release_date"].as_str().and_then(|s| s.get(..4)),
            Some("2024")
        );
    }
}
