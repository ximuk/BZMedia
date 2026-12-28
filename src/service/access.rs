//! 账号身份与权限边界。所有业务查询以当前账号可见媒体库为边界。

use crate::{error::AppError, server::AppState, state::LocalUser};
use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts, HeaderMap},
};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct Auth {
    pub user: LocalUser,
}

impl Auth {
    pub fn user_id(&self) -> &str {
        &self.user.id
    }

    pub fn can_see_library(&self, library_id: &str) -> bool {
        self.user.can_see_library(library_id)
    }
}

impl FromRequestParts<Arc<AppState>> for Auth {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let token = extract_token(&parts.headers, parts.uri.query());
        resolve_user(state, token.as_deref().unwrap_or(""))
            .map(|user| Auth { user })
            .ok_or_else(|| AppError::Unauthorized("请先登录或提供有效的访问令牌".to_owned()))
    }
}

/// 静态 API Key 映射到首个启用中的管理员账号；其余按确定性 AccessToken 匹配。
pub fn resolve_user(state: &Arc<AppState>, token: &str) -> Option<LocalUser> {
    if token.is_empty() {
        return None;
    }
    let users = state.runtime.users().ok()?;
    if !state.config.auth.api_key.is_empty() && token == state.config.auth.api_key {
        return users
            .iter()
            .find(|u| u.is_administrator && !u.is_disabled)
            .or_else(|| users.iter().find(|u| !u.is_disabled))
            .cloned();
    }
    if state.runtime.is_token_revoked(token) {
        return None;
    }
    users
        .iter()
        .find(|u| !u.is_disabled && token == u.access_token(&state.config.auth.api_key))
        .cloned()
}

/// 按兼容规范提取访问令牌：X-Emby-Token > ?api_key= > Authorization。
pub fn extract_token(headers: &HeaderMap, query: Option<&str>) -> Option<String> {
    if let Some(value) = headers.get("x-emby-token").and_then(|v| v.to_str().ok()) {
        return Some(value.trim().to_owned());
    }
    if let Some(query) = query {
        for pair in query.split('&') {
            if let Some(value) = pair.strip_prefix("api_key=") {
                if !value.is_empty() {
                    return Some(value.to_owned());
                }
            }
        }
    }
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    parse_client_header(Some(raw)).token
}

#[derive(Debug, Default)]
pub struct ClientInfo {
    pub token: Option<String>,
    pub client: String,
    pub device_id: String,
}

/// 解析形如 Emby UserId="...", Client="...", DeviceId="...", Token="..." 的鉴权头。
pub fn parse_client_header(value: Option<&str>) -> ClientInfo {
    let mut info = ClientInfo::default();
    let Some(value) = value else { return info };
    let Some(rest) = value.trim().strip_prefix("Emby ") else {
        return info;
    };
    for pair in rest.split(',') {
        let Some((key, val)) = pair.split_once('=') else {
            continue;
        };
        let val = val.trim().trim_matches('"');
        match key.trim() {
            "Client" => info.client = val.to_owned(),
            "DeviceId" => info.device_id = val.to_owned(),
            "Token" if !val.is_empty() => info.token = Some(val.to_owned()),
            _ => {}
        }
    }
    info
}

pub fn ensure_admin(auth: &Auth) -> Result<(), AppError> {
    if auth.user.is_administrator {
        Ok(())
    } else {
        Err(AppError::Forbidden("只有管理员可以执行此操作".to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_client_authorization_header() {
        let info = parse_client_header(Some(
            "Emby UserId=\"u1\", Client=\"Android\", DeviceId=\"dev-1\", Token=\"tok\"",
        ));
        assert_eq!(info.client, "Android");
        assert_eq!(info.device_id, "dev-1");
        assert_eq!(info.token.as_deref(), Some("tok"));
    }
}
