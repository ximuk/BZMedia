//! .strm 指针文件解析。
//!
//! 约定：文件内容取首个非空且非 # 开头的行，支持两类目标：
//! - 同一媒体库目录内的本地视频文件（相对路径先按 .strm 所在目录解析，再按库根目录解析）；
//! - http:// 或 https:// 远程地址（播放时 302 重定向，不做代理）。
//!
//! 本地目标必须落在所属媒体库的根目录内且为允许的视频扩展名，避免跨账号/跨库读取任意文件。

use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StrmTarget {
    Local(PathBuf),
    Remote(String),
}

/// 解析 .strm 文件；目标无效或越界时返回 None。
pub fn resolve(strm_path: &Path, roots: &[PathBuf], extensions: &[String]) -> Option<StrmTarget> {
    let text = std::fs::read_to_string(strm_path).ok()?;
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))?;
    if line.chars().any(char::is_control) {
        return None;
    }

    if line.starts_with("http://") || line.starts_with("https://") {
        let rest = line.split_once("://")?.1;
        if rest.is_empty() || rest.chars().any(char::is_whitespace) {
            return None;
        }
        return Some(StrmTarget::Remote(line.to_owned()));
    }
    // 拒绝其他 URL scheme（在 Windows 上可能被当作相对路径拼接）。
    if line.contains("://") {
        return None;
    }

    let allowed_video = |path: &Path| -> bool {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| {
                !ext.eq_ignore_ascii_case("strm")
                    && extensions
                        .iter()
                        .any(|allowed| allowed.eq_ignore_ascii_case(ext))
            })
    };

    let normalized_roots: Vec<PathBuf> = roots.iter().map(|root| absolute(root)).collect();
    let raw = Path::new(line);
    let mut candidates = Vec::new();
    if raw.is_absolute() {
        candidates.push(absolute(raw));
    } else {
        if let Some(dir) = strm_path.parent() {
            candidates.push(absolute(&dir.join(raw)));
        }
        for root in roots {
            candidates.push(absolute(&root.join(raw)));
        }
    }

    let valid = candidates
        .into_iter()
        .filter(|candidate| {
            allowed_video(candidate)
                && normalized_roots
                    .iter()
                    .any(|root| candidate.starts_with(root))
        })
        .collect::<Vec<_>>();
    // 优先选择实际存在的目标；均不存在时仍保留首个合法目标，便于目标暂时离线。
    valid
        .iter()
        .find(|candidate| candidate.is_file())
        .or_else(|| valid.first())
        .cloned()
        .map(StrmTarget::Local)
}

/// 词法规范化为绝对路径（不访问文件系统，不跟随符号链接）。
fn absolute(path: &Path) -> PathBuf {
    let base = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    normalize(&base)
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exts() -> Vec<String> {
        vec!["mp4".into(), "mkv".into(), "strm".into()]
    }

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::current_dir()
            .unwrap()
            .join(PathBuf::from("temp").join(format!(
                "bzmedia-strm-{}-{}",
                std::process::id(),
                name
            )));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn resolves_local_relative_and_absolute_targets() {
        let root = temp_root("valid");
        let sub = root.join("sub");
        let strm = sub.join("A.strm");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(&strm, "# pointer\nA.mkv\n").unwrap();
        assert_eq!(
            resolve(&strm, std::slice::from_ref(&root), &exts()),
            Some(StrmTarget::Local(sub.join("A.mkv")))
        );

        std::fs::write(sub.join("B.mkv"), b"x").unwrap();
        std::fs::write(&strm, "sub/B.mkv").unwrap();
        assert_eq!(
            resolve(&strm, std::slice::from_ref(&root), &exts()),
            Some(StrmTarget::Local(sub.join("B.mkv")))
        );

        let abs = root.join("B.mp4");
        std::fs::write(&strm, format!("{}\n", abs.display())).unwrap();
        assert_eq!(
            resolve(&strm, std::slice::from_ref(&root), &exts()),
            Some(StrmTarget::Local(abs))
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_outside_root_and_non_video_targets() {
        let root = temp_root("reject");
        let strm = root.join("escape.strm");
        std::fs::write(&strm, "../../outside.mp4").unwrap();
        assert_eq!(resolve(&strm, std::slice::from_ref(&root), &exts()), None);

        let outside = root.parent().unwrap().join("bzmedia-strm-outside.mp4");
        std::fs::write(&strm, format!("{}\n", outside.display())).unwrap();
        assert_eq!(resolve(&strm, std::slice::from_ref(&root), &exts()), None);

        std::fs::write(&strm, "state.json").unwrap();
        assert_eq!(resolve(&strm, std::slice::from_ref(&root), &exts()), None);

        std::fs::write(&strm, "chain.strm").unwrap();
        assert_eq!(resolve(&strm, std::slice::from_ref(&root), &exts()), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn resolves_remote_urls_and_rejects_injection() {
        let root = temp_root("remote");
        let strm = root.join("remote.strm");
        std::fs::write(&strm, "https://example.com/video.mp4?token=abc").unwrap();
        assert_eq!(
            resolve(&strm, std::slice::from_ref(&root), &exts()),
            Some(StrmTarget::Remote(
                "https://example.com/video.mp4?token=abc".into()
            ))
        );
        std::fs::write(&strm, "https://example.com/a\rX-Injected: 1").unwrap();
        assert_eq!(resolve(&strm, std::slice::from_ref(&root), &exts()), None);
        std::fs::write(&strm, "ftp://example.com/video.mp4").unwrap();
        assert_eq!(resolve(&strm, std::slice::from_ref(&root), &exts()), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
