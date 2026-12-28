//! 插件目录发现、本地/商店安装与卸载、SHA-256 校验。

use crate::plugin::manifest::{is_valid_id, parse_manifest, validate_manifest, Manifest};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

const MAX_FILES: usize = 256;
const MAX_BYTES: u64 = 32 * 1024 * 1024;
const MAX_INDEX_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreConfig {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreEntry {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub version: String,
    #[serde(default, rename = "category")]
    pub category: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub local_path: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
}

pub fn plugin_root(data_dir: &Path) -> PathBuf {
    data_dir.join("plugins")
}

pub fn plugin_dir(data_dir: &Path, id: &str) -> PathBuf {
    plugin_root(data_dir).join(id)
}

/// 扫描 data_dir/plugins/<id>/ 下所有可解析的 manifest。
pub fn discover(data_dir: &Path) -> Vec<(Manifest, PathBuf)> {
    let root = plugin_root(data_dir);
    let Ok(entries) = fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let manifest_path = dir.join("manifest.json");
        let Ok(text) = fs::read_to_string(&manifest_path) else {
            continue;
        };
        if let Ok(manifest) = parse_manifest(&text) {
            if is_valid_id(&manifest.id) {
                found.push((manifest, dir));
            }
        }
    }
    found.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    found
}

pub fn load_installed(data_dir: &Path, id: &str) -> Result<(Manifest, PathBuf), String> {
    if !is_valid_id(id) {
        return Err(format!("插件 id 不合法: {id}"));
    }
    let dir = plugin_dir(data_dir, id);
    let text = fs::read_to_string(dir.join("manifest.json"))
        .map_err(|_| format!("插件 {id} 未安装或缺少 manifest.json"))?;
    let manifest = parse_manifest(&text)?;
    if manifest.id != id {
        return Err(format!("插件 id 与目录不一致: {} != {id}", manifest.id));
    }
    Ok((manifest, dir))
}

pub fn uninstall(data_dir: &Path, id: &str) -> Result<(), String> {
    if !is_valid_id(id) {
        return Err(format!("插件 id 不合法: {id}"));
    }
    let dir = plugin_dir(data_dir, id);
    if !dir.is_dir() {
        return Err(format!("插件 {id} 未安装"));
    }
    fs::remove_dir_all(&dir).map_err(|e| format!("卸载插件 {id} 失败: {e}"))
}

/// 读取商店 index.json，支持本地路径与 HTTPS URL。
pub fn load_store(data_dir: &Path, url: &str) -> Result<(Vec<StoreEntry>, PathBuf), String> {
    let url = url.trim();
    if url.is_empty() {
        return Err("插件商店来源未配置".to_owned());
    }
    if url.starts_with("http://") || url.starts_with("https://") {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();
        let response = agent
            .get(url)
            .call()
            .map_err(|e| format!("读取商店 index.json 失败: {e}"))?;
        let bytes = response
            .into_body()
            .with_config()
            .limit(MAX_INDEX_BYTES as u64)
            .read_to_vec()
            .map_err(|e| format!("读取商店 index.json 内容失败: {e}"))?;
        let text = String::from_utf8(bytes).map_err(|_| "商店 index.json 不是 UTF-8".to_owned())?;
        Ok((parse_store_entries(&text)?, PathBuf::from(url)))
    } else {
        let path = resolve_local_path(data_dir, url)?;
        let text =
            fs::read_to_string(&path).map_err(|e| format!("读取本地商店 index.json 失败: {e}"))?;
        let base = path.parent().unwrap_or(data_dir).to_path_buf();
        Ok((parse_store_entries(&text)?, base))
    }
}

fn parse_store_entries(text: &str) -> Result<Vec<StoreEntry>, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|e| format!("商店 index.json 不是合法 JSON: {e}"))?;
    let arr = value
        .as_array()
        .or_else(|| value.get("items").and_then(Value::as_array))
        .or_else(|| value.get("plugins").and_then(Value::as_array))
        .ok_or_else(|| "商店 index.json 必须是条目数组".to_owned())?;
    let entries: Vec<StoreEntry> = serde_json::from_value(Value::Array(arr.clone()))
        .map_err(|e| format!("商店条目解析失败: {e}"))?;
    for entry in &entries {
        if !is_valid_id(&entry.id) {
            return Err(format!("商店条目 id 不合法: {}", entry.id));
        }
    }
    Ok(entries)
}

fn resolve_local_path(data_dir: &Path, raw: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(raw);
    let candidate = if path.is_absolute() {
        path
    } else {
        let relative_to_data = data_dir.join(&path);
        if relative_to_data.exists() {
            relative_to_data
        } else {
            path
        }
    };
    let canonical =
        fs::canonicalize(&candidate).map_err(|e| format!("路径不存在或不可访问: {raw} ({e})"))?;
    Ok(canonical)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    let mut files = 0usize;
    let mut total = 0u64;
    copy_dir_inner(src, dst, &mut files, &mut total)?;
    Ok(())
}

fn copy_dir_inner(
    src: &Path,
    dst: &Path,
    files: &mut usize,
    total: &mut u64,
) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("创建插件目录失败: {e}"))?;
    for entry in fs::read_dir(src).map_err(|e| format!("读取插件目录失败: {e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        if file_type.is_symlink() {
            continue;
        }
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_inner(&from, &to, files, total)?;
        } else if file_type.is_file() {
            *files += 1;
            if *files > MAX_FILES {
                return Err("插件文件数量超过上限".to_owned());
            }
            let size = entry.metadata().map_err(|e| e.to_string())?.len();
            *total += size;
            if *total > MAX_BYTES {
                return Err("插件体积超过 32MiB 上限".to_owned());
            }
            fs::copy(&from, &to).map_err(|e| format!("复制插件文件失败: {e}"))?;
        }
    }
    Ok(())
}

fn check_sha256(actual: &str, expected: Option<&str>) -> Result<(), String> {
    if let Some(expected) = expected.map(str::trim).filter(|s| !s.is_empty()) {
        if !actual.eq_ignore_ascii_case(expected) {
            return Err("SHA-256 校验失败".to_owned());
        }
    }
    Ok(())
}

fn write_plugin_config(dir: &Path, manifest: &Manifest) -> Result<(), String> {
    let mut defaults = serde_json::Map::new();
    for field in &manifest.config_fields {
        if let Some(default) = &field.default {
            defaults.insert(field.key.clone(), default.clone());
        }
    }
    let path = dir.join("config.json");
    if !path.exists() {
        fs::write(
            &path,
            serde_json::to_vec_pretty(&defaults).map_err(|e| e.to_string())?,
        )
        .map_err(|e| format!("写入插件配置失败: {e}"))?;
    }
    Ok(())
}

fn finalize_install(
    data_dir: &Path,
    manifest: &Manifest,
    staged: &Path,
    source: &str,
) -> Result<(Manifest, PathBuf, String), String> {
    let dest = plugin_dir(data_dir, &manifest.id);
    if dest.exists() {
        fs::remove_dir_all(&dest).map_err(|e| format!("清理旧插件目录失败: {e}"))?;
    }
    copy_dir_recursive(staged, &dest)?;
    write_plugin_config(&dest, manifest)?;
    Ok((manifest.clone(), dest, source.to_owned()))
}

/// 从本地插件目录或单文件（+ 同名 .manifest.json）安装。
pub fn install_from_local(
    data_dir: &Path,
    raw_path: &str,
    expected_sha256: Option<&str>,
) -> Result<(Manifest, PathBuf, String), String> {
    let path = resolve_local_path(data_dir, raw_path)?;
    if path.is_dir() {
        let manifest_text = fs::read_to_string(path.join("manifest.json"))
            .map_err(|_| "本地插件目录缺少 manifest.json".to_owned())?;
        let manifest = parse_manifest(&manifest_text)?;
        if let Some(hash) = expected_sha256 {
            let entry_bytes = fs::read(path.join(&manifest.entrypoint))
                .map_err(|_| "无法读取插件入口文件以校验 SHA-256".to_owned())?;
            check_sha256(&sha256_hex(&entry_bytes), Some(hash))?;
        }
        return finalize_install(data_dir, &manifest, &path, "local");
    }
    if path.is_file() {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| "无法解析插件文件名".to_owned())?;
        let manifest_path = path.with_file_name(format!("{stem}.manifest.json"));
        let manifest_text = fs::read_to_string(&manifest_path)
            .map_err(|_| format!("单文件安装需要同目录的 {stem}.manifest.json"))?;
        let mut manifest = parse_manifest(&manifest_text)?;
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| "无法解析插件文件名".to_owned())?;
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        check_sha256(&sha256_hex(&bytes), expected_sha256)?;
        manifest.entrypoint = file_name.to_owned();
        let staged = std::env::temp_dir().join(format!("bzmedia-plugin-{}", uuid_like()));
        fs::create_dir_all(&staged).map_err(|e| e.to_string())?;
        fs::copy(&path, staged.join(file_name)).map_err(|e| e.to_string())?;
        fs::write(
            staged.join("manifest.json"),
            serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let result = finalize_install(data_dir, &manifest, &staged, "local");
        let _ = fs::remove_dir_all(&staged);
        return result;
    }
    Err("安装路径不存在".to_owned())
}

fn uuid_like() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{}", std::process::id(), nanos)
}

fn manifest_from_entry(entry: &StoreEntry, file_name: &str) -> Manifest {
    let lower = file_name.to_ascii_lowercase();
    let command = if lower.ends_with(".js") || lower.ends_with(".mjs") {
        "node"
    } else {
        "python"
    };
    let category = if entry.category.is_empty() {
        "工具".to_owned()
    } else {
        entry.category.clone()
    };
    let kind = if entry.kind.is_empty() {
        "general".to_owned()
    } else {
        entry.kind.clone()
    };
    Manifest {
        format_version: 1,
        api_version: 1,
        id: entry.id.clone(),
        name: if entry.name.is_empty() {
            entry.id.clone()
        } else {
            entry.name.clone()
        },
        description: entry.description.clone(),
        version: if entry.version.is_empty() {
            "1.0.0".to_owned()
        } else {
            entry.version.clone()
        },
        category,
        kind,
        author: entry.author.clone(),
        runtime: crate::plugin::manifest::RuntimeSpec {
            kind: "process".to_owned(),
            command: command.to_owned(),
            args: Vec::new(),
        },
        entrypoint: file_name.to_owned(),
        capabilities: Vec::new(),
        config_fields: Vec::new(),
        permissions: crate::plugin::manifest::Permissions::default(),
    }
}

fn download_bytes(url: &str) -> Result<Vec<u8>, String> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err(format!("不支持的下载地址: {url}"));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let response = agent
        .get(url)
        .call()
        .map_err(|e| format!("下载插件失败: {e}"))?;
    response
        .into_body()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|e| format!("读取插件下载内容失败: {e}"))
}

fn install_single_bytes(
    data_dir: &Path,
    id: &str,
    file_name: &str,
    bytes: &[u8],
    expected_sha256: Option<&str>,
) -> Result<(Manifest, PathBuf, String), String> {
    check_sha256(&sha256_hex(bytes), expected_sha256)?;
    let staged = std::env::temp_dir().join(format!("bzmedia-plugin-{}", uuid_like()));
    fs::create_dir_all(&staged).map_err(|e| e.to_string())?;
    fs::write(staged.join(file_name), bytes).map_err(|e| e.to_string())?;
    let mut manifest = Manifest {
        format_version: 1,
        api_version: 1,
        id: id.to_owned(),
        name: id.to_owned(),
        description: String::new(),
        version: "1.0.0".to_owned(),
        category: "工具".to_owned(),
        kind: "general".to_owned(),
        author: String::new(),
        runtime: crate::plugin::manifest::RuntimeSpec {
            kind: "process".to_owned(),
            command: if file_name.ends_with(".js") || file_name.ends_with(".mjs") {
                "node".to_owned()
            } else {
                "python".to_owned()
            },
            args: Vec::new(),
        },
        entrypoint: file_name.to_owned(),
        capabilities: Vec::new(),
        config_fields: Vec::new(),
        permissions: crate::plugin::manifest::Permissions::default(),
    };
    // 若单文件本身是带 manifest 字段的 JSON，则优先使用其清单信息。
    if let Ok(value) = serde_json::from_slice::<Value>(bytes) {
        if value.get("formatVersion").is_some() {
            if let Ok(parsed) = serde_json::from_value::<Manifest>(value.clone()) {
                validate_manifest(&parsed)?;
                manifest = parsed;
                manifest.entrypoint = file_name.to_owned();
            }
        }
    }
    let manifest_json = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    fs::write(staged.join("manifest.json"), manifest_json).map_err(|e| e.to_string())?;
    let result = finalize_install(data_dir, &manifest, &staged, "store");
    let _ = fs::remove_dir_all(&staged);
    result
}

/// 从商店条目安装：支持本地目录复制与远端单文件下载。
pub fn install_from_store(
    data_dir: &Path,
    store_url: &str,
    entry_id: &str,
    url_override: Option<&str>,
    expected_sha256: Option<&str>,
) -> Result<(Manifest, PathBuf, String), String> {
    let (entries, store_base) = load_store(data_dir, store_url)?;
    let entry = entries
        .iter()
        .find(|e| e.id == entry_id)
        .ok_or_else(|| format!("商店中未找到插件: {entry_id}"))?;
    let hash = expected_sha256.or(entry.sha256.as_deref());
    if let Some(local) = entry.local_path.as_deref() {
        let candidate = PathBuf::from(local);
        let resolved = if candidate.is_absolute() {
            candidate
        } else if store_base.is_dir() {
            store_base.join(&candidate)
        } else {
            resolve_local_path(data_dir, local)?
        };
        return install_from_local(
            data_dir,
            &resolved.to_string_lossy(),
            hash.or(entry.sha256.as_deref()),
        );
    }
    if let Some(download) = url_override.or(entry.download_url.as_deref()) {
        if download.starts_with("http://") || download.starts_with("https://") {
            let bytes = download_bytes(download)?;
            let file_name = extract_file_name(download, entry.kind.as_str());
            let manifest = manifest_from_entry(entry, &file_name);
            validate_manifest(&manifest)?;
            check_sha256(&sha256_hex(&bytes), hash)?;
            return install_single_bytes(data_dir, &entry.id, &file_name, &bytes, None);
        }
        return install_from_local(data_dir, download, hash);
    }
    Err(format!("商店条目 {entry_id} 没有下载地址或本地路径"))
}

/// 直接通过 URL 安装单文件（id 由请求或文件清单提供）。
pub fn install_from_url(
    data_dir: &Path,
    url: &str,
    id: Option<&str>,
    expected_sha256: Option<&str>,
) -> Result<(Manifest, PathBuf, String), String> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return install_from_local(data_dir, url, expected_sha256);
    }
    let bytes = download_bytes(url)?;
    let file_name = extract_file_name(url, "general");
    let id = id
        .ok_or_else(|| "通过 URL 安装单文件插件时必须提供 id".to_owned())?
        .to_owned();
    if !is_valid_id(&id) {
        return Err(format!("插件 id 不合法: {id}"));
    }
    check_sha256(&sha256_hex(&bytes), expected_sha256)?;
    install_single_bytes(data_dir, &id, &file_name, &bytes, None)
}

/// 查询商店中插件的最新版本（保留供外部扩展使用）。
#[allow(dead_code)]
pub fn latest_version(data_dir: &Path, store_url: &str) -> Result<Value, String> {
    let (entries, _) = load_store(data_dir, store_url)?;
    let mut map = serde_json::Map::new();
    for entry in entries {
        if !entry.version.is_empty() {
            map.insert(entry.id, json!(entry.version));
        }
    }
    Ok(Value::Object(map))
}

fn extract_file_name(url: &str, kind: &str) -> String {
    let path = url.split('?').next().unwrap_or(url);
    let base = path.rsplit('/').next().unwrap_or("plugin");
    let lower = base.to_ascii_lowercase();
    if lower.ends_with(".py") || lower.ends_with(".js") || lower.ends_with(".mjs") {
        base.to_owned()
    } else if kind == "notification" || kind == "metadata" {
        "plugin.py".to_owned()
    } else {
        "main.py".to_owned()
    }
}

/// 纯 Rust SHA-256（无外部依赖），供单文件与目录入口校验。
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut padded = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, bytes) in chunk.chunks_exact(4).take(16).enumerate() {
            w[i] = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    h.iter().map(|v| format!("{v:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn checks_sha256_case_insensitively() {
        assert!(check_sha256(
            &sha256_hex(b"abc"),
            Some("BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD")
        )
        .is_ok());
        assert!(check_sha256(&sha256_hex(b"abc"), Some("deadbeef")).is_err());
    }
}
