use crate::config::LibraryKind;

/// 从文件名解析出的基础元数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedName {
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
}

/// 常见发行/画质标签，解析标题时剔除。
const NOISE_TOKENS: &[&str] = &[
    "1080p", "720p", "2160p", "480p", "4k", "uhd", "hdr", "hdr10", "dv", "hevc", "h264", "h265",
    "x264", "x265", "10bit", "8bit", "blu", "ray", "bluray", "remux", "web", "dl", "web-dl",
    "webdl", "webrip", "dvdrip", "bdrip", "aac", "dts", "ac3", "truehd", "atmos", "proper",
    "repack", "extended", "imax", "multi", "sub", "dub", "cd1", "cd2",
];

/// 解析视频文件名，parent_hint 通常是所在目录名，用作标题兜底。
pub fn parse(file_stem: &str, parent_hint: Option<&str>, kind: LibraryKind) -> ParsedName {
    let normalized = normalize(file_stem);
    let tokens: Vec<String> = normalized.split_whitespace().map(str::to_owned).collect();
    let mut keep = vec![true; tokens.len()];
    let mut year = None;
    let mut season = None;
    let mut episode = None;

    for (i, token) in tokens.iter().enumerate() {
        let lower = token.to_ascii_lowercase();
        if kind == LibraryKind::Tv && season.is_none() {
            if let Some((s, e)) = parse_season_episode(&lower) {
                season = Some(s);
                episode = Some(e);
                keep[i] = false;
                continue;
            }
        }
        if year.is_none() && parse_year(token).is_some() {
            year = parse_year(token);
            keep[i] = false;
            continue;
        }
        if NOISE_TOKENS.contains(&lower.as_str()) {
            keep[i] = false;
        }
    }

    let title = clean_title(
        &tokens
            .iter()
            .enumerate()
            .filter(|(i, _)| keep[*i])
            .map(|(_, t)| t.as_str())
            .collect::<Vec<_>>()
            .join(" "),
    );

    let title = if title.is_empty() {
        parent_hint
            .map(clean_title)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| clean_title(&normalized))
    } else {
        title
    };

    ParsedName {
        title,
        year,
        season,
        episode,
    }
}

fn normalize(input: &str) -> String {
    input.replace(['.', '_'], " ")
}

fn clean_title(input: &str) -> String {
    input
        .trim_matches(|c: char| !c.is_alphanumeric())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_year(token: &str) -> Option<u32> {
    if token.len() != 4 || !token.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let value: u32 = token.parse().ok()?;
    (1900..=2099).contains(&value).then_some(value)
}

/// 在 token 中查找 SxxExx（不区分大小写）。
fn parse_season_episode(token: &str) -> Option<(u32, u32)> {
    let bytes = token.as_bytes();
    for i in 0..bytes.len() {
        if !bytes[i].eq_ignore_ascii_case(&b's') {
            continue;
        }
        let s_start = i + 1;
        let mut s_end = s_start;
        while s_end < bytes.len() && s_end - s_start < 2 && bytes[s_end].is_ascii_digit() {
            s_end += 1;
        }
        if s_end == s_start || s_end >= bytes.len() || !bytes[s_end].eq_ignore_ascii_case(&b'e') {
            continue;
        }
        let e_start = s_end + 1;
        let mut e_end = e_start;
        while e_end < bytes.len() && e_end - e_start < 3 && bytes[e_end].is_ascii_digit() {
            e_end += 1;
        }
        if e_end == e_start {
            continue;
        }
        let season = token[s_start..s_end].parse().ok()?;
        let episode = token[e_start..e_end].parse().ok()?;
        if season > 0 && episode > 0 {
            return Some((season, episode));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_movie_name() {
        let p = parse(
            "The.Matrix.1999.1080p.BluRay.x264",
            None,
            LibraryKind::Movie,
        );
        assert_eq!(p.title, "The Matrix");
        assert_eq!(p.year, Some(1999));
        assert_eq!(p.season, None);
        assert_eq!(p.episode, None);
    }

    #[test]
    fn parses_episode_name() {
        let p = parse("Breaking.Bad.S01E02.720p.WEB-DL", None, LibraryKind::Tv);
        assert_eq!(p.title, "Breaking Bad");
        assert_eq!(p.season, Some(1));
        assert_eq!(p.episode, Some(2));
    }

    #[test]
    fn parses_chinese_title_and_falls_back_to_parent() {
        let p = parse("S04E03.1080P", Some("权力的游戏"), LibraryKind::Tv);
        assert_eq!(p.title, "权力的游戏");
        assert_eq!(p.season, Some(4));
        assert_eq!(p.episode, Some(3));
    }
}
