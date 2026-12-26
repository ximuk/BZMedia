//! 登录、登出与当前账号信息。

use crate::{
    error::AppError,
    server::{v1, AppState},
    service::access::Auth,
    state::{ActivityEvent, LocalUser},
};
use axum::{extract::State, http::StatusCode, Json};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(Debug, Default, Deserialize)]
pub struct LoginBody {
    #[serde(alias = "username", default)]
    pub username: Option<String>,
    #[serde(alias = "password", alias = "pw", default)]
    pub password: Option<String>,
}

pub async fn login(
    State(state): State<Arc<AppState>>,
    Json(body): Json<LoginBody>,
) -> Result<Json<Value>, AppError> {
    let username = body.username.unwrap_or_default();
    let password = body.password.unwrap_or_default();
    let user: LocalUser = state
        .runtime
        .find_user_by_name(username.trim())
        .map_err(AppError::Internal)?
        .filter(|u| !u.is_disabled)
        .ok_or_else(|| AppError::Unauthorized("用户名或密码错误".to_owned()))?;
    if !user.password.is_empty() && password != user.password {
        return Err(AppError::Unauthorized("用户名或密码错误".to_owned()));
    }
    let access_token = user.access_token(&state.config.auth.api_key);
    let _ = state.runtime.push_event(ActivityEvent {
        id: crate::id::stable_guid(&format!(
            "event:login:{}:{}",
            user.id,
            crate::state::now_ms()
        )),
        kind: "login".to_owned(),
        at: crate::state::now_ms(),
        user_id: user.id.clone(),
        user_name: user.name.clone(),
        item_id: None,
        item_name: None,
        ok: true,
        message: format!("{} 登录", user.name),
    });
    Ok(Json(json!({
        "accessToken": access_token,
        "user": v1::user_dto(&user),
    })))
}

pub async fn logout(
    auth: Auth,
    State(state): State<Arc<AppState>>,
) -> Result<StatusCode, AppError> {
    let _ = state.runtime.push_event(ActivityEvent {
        id: crate::id::stable_guid(&format!(
            "event:logout:{}:{}",
            auth.user_id(),
            crate::state::now_ms()
        )),
        kind: "logout".to_owned(),
        at: crate::state::now_ms(),
        user_id: auth.user_id().to_owned(),
        user_name: auth.user.name.clone(),
        item_id: None,
        item_name: None,
        ok: true,
        message: format!("{} 退出登录", auth.user.name),
    });
    Ok(StatusCode::NO_CONTENT)
}

pub async fn me(auth: Auth) -> Json<Value> {
    Json(v1::user_dto(&auth.user))
}
