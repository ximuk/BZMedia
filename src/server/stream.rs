use crate::error::AppError;
use axum::{
    body::Body,
    http::{header, HeaderValue, StatusCode},
    response::Response,
};
use std::{io::SeekFrom, path::PathBuf};
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncSeekExt},
};
use tokio_util::io::ReaderStream;

/// 以 Range 兼容方式流式返回媒体文件，不整文件读入内存。
pub async fn file_response(path: PathBuf, raw_range: Option<&str>) -> Result<Response, AppError> {
    let size = tokio::fs::metadata(&path)
        .await
        .map_err(|_| AppError::NotFound("媒体文件已不存在".to_owned()))?
        .len();
    let range = parse_range(raw_range, size)?;

    let (status, start, end) = match range {
        Some((start, end)) => (StatusCode::PARTIAL_CONTENT, start, end),
        None => (StatusCode::OK, 0, size.saturating_sub(1)),
    };
    let length = if size == 0 { 0 } else { end - start + 1 };

    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime_for(&path))
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, length.to_string());
    if range.is_some() {
        builder = builder.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{size}"));
    }

    if length == 0 {
        return builder.body(Body::empty()).map_err(internal);
    }

    let mut file = File::open(&path)
        .await
        .map_err(|_| AppError::NotFound("无法打开媒体文件".to_owned()))?;
    file.seek(SeekFrom::Start(start)).await.map_err(internal)?;
    let body = Body::from_stream(ReaderStream::new(file.take(length)));
    builder.body(body).map_err(internal)
}

/// 返回封面图片。
pub async fn image_response(path: PathBuf) -> Result<Response, AppError> {
    let data = tokio::fs::read(&path)
        .await
        .map_err(|_| AppError::NotFound("无法读取封面文件".to_owned()))?;
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime_for(&path))
        .header(header::CONTENT_LENGTH, data.len().to_string())
        .body(Body::from(data))
        .map_err(internal)
}

/// 解析单段字节范围；返回 None 表示全量请求。
pub fn parse_range(header: Option<&str>, size: u64) -> Result<Option<(u64, u64)>, AppError> {
    let Some(value) = header else { return Ok(None) };
    let Some(spec) = value.trim().strip_prefix("bytes=") else {
        return Err(AppError::RangeNotSatisfiable);
    };
    if spec.contains(',') {
        return Err(AppError::RangeNotSatisfiable);
    }
    let Some((start_str, end_str)) = spec.split_once('-') else {
        return Err(AppError::RangeNotSatisfiable);
    };
    if size == 0 {
        return Err(AppError::RangeNotSatisfiable);
    }

    if start_str.is_empty() {
        let suffix: u64 = end_str.parse().map_err(|_| AppError::RangeNotSatisfiable)?;
        if suffix == 0 {
            return Err(AppError::RangeNotSatisfiable);
        }
        let start = size.saturating_sub(suffix);
        return Ok(Some((start, size - 1)));
    }

    let start: u64 = start_str
        .parse()
        .map_err(|_| AppError::RangeNotSatisfiable)?;
    if start >= size {
        return Err(AppError::RangeNotSatisfiable);
    }
    let end = if end_str.is_empty() {
        size - 1
    } else {
        let requested: u64 = end_str.parse().map_err(|_| AppError::RangeNotSatisfiable)?;
        if requested < start {
            return Err(AppError::RangeNotSatisfiable);
        }
        requested.min(size - 1)
    };
    Ok(Some((start, end)))
}

/// 根据扩展名返回常见媒体与静态资源的 Content-Type。
pub fn mime_for(path: &std::path::Path) -> HeaderValue {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mime = match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "mov" => "video/quicktime",
        "ts" => "video/mp2t",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    };
    HeaderValue::from_static(mime)
}

fn internal(e: impl std::fmt::Display) -> AppError {
    AppError::Internal(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_open_ended_and_bounded_ranges() {
        assert_eq!(parse_range(Some("bytes=0-99"), 1000), Ok(Some((0, 99))));
        assert_eq!(parse_range(Some("bytes=500-"), 1000), Ok(Some((500, 999))));
        assert_eq!(parse_range(Some("bytes=-128"), 1000), Ok(Some((872, 999))));
        assert_eq!(
            parse_range(Some("bytes=900-2000"), 1000),
            Ok(Some((900, 999)))
        );
        assert_eq!(parse_range(None, 1000), Ok(None));
    }

    #[test]
    fn rejects_invalid_ranges() {
        assert!(parse_range(Some("bytes=1000-"), 1000).is_err());
        assert!(parse_range(Some("bytes=50-10"), 1000).is_err());
        assert!(parse_range(Some("bytes=0-1,2-3"), 1000).is_err());
        assert!(parse_range(Some("items=0-1"), 1000).is_err());
    }
}
