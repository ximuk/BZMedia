use crate::config::LibraryKind;

/// 从文件名解析出的基础元数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedName {
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
}

/// 从剧集目录名提取的剧级信息，例如 `J 嫁金钗 (2026) {tmdb-300146} (全33集)`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesInfo {
    pub title: String,
    pub year: Option<u32>,
    pub tmdb_id: Option<u32>,
}

/// 常见发行/画质标签，解析标题时剔除。
const NOISE_TOKENS: &[&str] = &[
    "1080p",
    "720p",
    "2160p",
    "480p",
    "4k",
    "uhd",
    "uhdtv",
    "hdr",
    "hdr10",
    "hdr10plus",
    "hlg",
    "hlg10",
    "sdr",
    "dv",
    "dolby",
    "vision",
    "hevc",
    "h264",
    "h265",
    "x264",
    "x265",
    "10bit",
    "8bit",
    "bit",
    "fps",
    "blu",
    "ray",
    "bluray",
    "remux",
    "web",
    "dl",
    "web-dl",
    "webdl",
    "webrip",
    "dvdrip",
    "bdrip",
    "aac",
    "dts",
    "ac3",
    "truehd",
    "atmos",
    "ddp",
    "proper",
    "repack",
    "extended",
    "imax",
    "multi",
    "sub",
    "dub",
    "cd1",
    "cd2",
    "season",
    "specials",
    "complete",
];

/// 解析视频文件名，parent_hint 通常是所在目录名，用作标题兜底。
#[allow(dead_code)]
pub fn parse(file_stem: &str, parent_hint: Option<&str>, kind: LibraryKind) -> ParsedName {
    parse_with_series(file_stem, None, parent_hint, kind)
}

/// 结合剧目录信息解析文件名；剧集优先采用目录中的剧名与年份。
pub fn parse_with_series(
    file_stem: &str,
    series: Option<&SeriesInfo>,
    parent_hint: Option<&str>,
    kind: LibraryKind,
) -> ParsedName {
    let normalized = normalize(file_stem);
    let tokens: Vec<String> = normalized.split_whitespace().map(str::to_owned).collect();
    let mut keep = vec![true; tokens.len()];
    let mut year = None;
    let mut season = None;
    let mut episode = None;

    for (i, token) in tokens.iter().enumerate() {
        let lower = token.to_ascii_lowercase();
        if kind.parse_episodes() && season.is_none() {
            if let Some((s, e)) = parse_season_episode(&lower) {
                season = Some(s);
                episode = Some(e);
                keep[i] = false;
                continue;
            }
            if let Some(e) = parse_chinese_episode(&lower) {
                season = Some(1);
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
        if is_noise_token(&lower, tokens.get(i + 1).map(|s| s.as_str())) {
            keep[i] = false;
        }
    }

    let from_file = clean_title(
        &tokens
            .iter()
            .enumerate()
            .filter(|(i, _)| keep[*i])
            .map(|(_, t)| t.as_str())
            .collect::<Vec<_>>()
            .join(" "),
    );

    if kind.parse_episodes() && (season.is_some() || episode.is_some()) {
        let title = series.map(|s| s.title.clone()).unwrap_or_else(|| {
            if !from_file.is_empty() {
                from_file
            } else {
                parent_hint
                    .map(clean_title)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| clean_title(&normalized))
            }
        });
        return ParsedName {
            title,
            year: year.or_else(|| series.and_then(|s| s.year)),
            season: season.or(Some(1)),
            episode,
        };
    }

    let title = if !from_file.is_empty() {
        from_file
    } else {
        parent_hint
            .map(clean_title)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| clean_title(&normalized))
    };
    ParsedName {
        title,
        year,
        season,
        episode,
    }
}

/// 从剧集所在目录名提取剧名、年份与 TMDB ID；季目录或纯序号目录返回 None。
pub fn parse_series_dir(name: &str) -> Option<SeriesInfo> {
    let mut tmdb_id = None;
    let mut outside = String::new();
    let mut bracket = String::new();
    let mut in_bracket = false;

    for ch in name.chars() {
        match ch {
            '{' | '[' | '(' | '（' => {
                in_bracket = true;
                bracket.clear();
            }
            '}' | ']' | ')' | '）' => {
                if in_bracket && tmdb_id.is_none() {
                    tmdb_id = parse_tmdb_id(&bracket);
                }
                in_bracket = false;
                bracket.clear();
                outside.push(' ');
            }
            _ if in_bracket => bracket.push(ch),
            _ => outside.push(ch),
        }
    }

    let year = year_from_text(&outside).or_else(|| year_from_text(name));
    let normalized = normalize(&outside);
    let tokens: Vec<&str> = normalized.split_whitespace().collect();
    let kept: Vec<&str> = tokens
        .iter()
        .copied()
        .enumerate()
        .filter(|(i, t)| {
            let lower = t.to_ascii_lowercase();
            if *i == 0 && t.len() == 1 && t.as_bytes()[0].is_ascii_alphabetic() {
                return false;
            }
            let next = tokens.get(i + 1).map(|s| s.to_ascii_lowercase());
            if is_noise_token(&lower, next.as_deref()) {
                return false;
            }
            parse_year(t).is_none()
        })
        .map(|(_, t)| t)
        .collect();
    let title = clean_title(&kept.join(" "));
    if title.is_empty() {
        return None;
    }
    Some(SeriesInfo {
        title,
        year,
        tmdb_id,
    })
}

fn is_noise_token(lower: &str, next: Option<&str>) -> bool {
    if NOISE_TOKENS.contains(&lower) {
        return true;
    }
    // H.265 归一化后拆成 "h" + "265"，两个 token 均无标题价值。
    if lower == "h" && matches!(next, Some("265") | Some("264")) {
        return true;
    }
    // 画质/集数标签带单位或中文序号，例如 50fps、第1集、全33集。
    if lower.ends_with("fps") || lower.ends_with("bit") {
        return true;
    }
    if lower.starts_with("第") && lower.ends_with("集") {
        return true;
    }
    if lower.starts_with("全") && lower.ends_with("集") {
        return true;
    }
    // 独立短数字（码率/声道/位深，如 10、50、5、1）与单字母标签都不是片名。
    if !lower.is_empty() && lower.len() <= 3 && lower.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    if lower.len() == 1 && lower.as_bytes()[0].is_ascii_alphabetic() {
        return true;
    }
    false
}

fn normalize(input: &str) -> String {
    input.replace(['.', '_'], " ")
}

fn clean_title(input: &str) -> String {
    input
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '·')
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

fn year_from_text(text: &str) -> Option<u32> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|s| s.len() == 4)
        .filter_map(|s| s.parse::<u32>().ok())
        .find(|y| (1900..=2099).contains(y))
}

fn parse_tmdb_id(bracket: &str) -> Option<u32> {
    let lower = bracket.to_ascii_lowercase();
    let pos = lower.find("tmdb")?;
    let rest = lower[pos + 4..].trim_start_matches(|c: char| !c.is_ascii_digit());
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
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

fn parse_chinese_episode(token: &str) -> Option<u32> {
    if !token.starts_with('第') || !token.ends_with('集') {
        return None;
    }
    let digits = &token[1..token.len() - 1];
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|n| *n > 0)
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

    #[test]
    fn parses_series_directory() {
        let info = parse_series_dir("J 嫁金钗 (2026) {tmdb-300146} (全33集)").unwrap();
        assert_eq!(info.title, "嫁金钗");
        assert_eq!(info.year, Some(2026));
        assert_eq!(info.tmdb_id, Some(300146));
        assert_eq!(parse_series_dir("Season 1"), None);
        assert_eq!(parse_series_dir("Specials"), None);
    }

    #[test]
    fn parses_chinese_episode_with_noise() {
        let series = parse_series_dir("J 嫁金钗 (2026) {tmdb-300146} (全33集)");
        let p = parse_with_series(
            "嫁金钗.2026.S01E01.第1集.2160p.UHDTV.HLG.H.265.10-bit.50fps.AC3 5.1",
            series.as_ref(),
            Some("Season 1"),
            LibraryKind::Tv,
        );
        assert_eq!(p.title, "嫁金钗");
        assert_eq!(p.year, Some(2026));
        assert_eq!(p.season, Some(1));
        assert_eq!(p.episode, Some(1));
    }
}
