use crate::{
    error::AppError,
    server::{
        auth::{parse_client_header, Auth},
        emby::dto,
        AppState,
    },
};
use axum::{
    extract::{Path, State},
    http::HeaderMap,
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(Debug, Default, Deserialize)]
pub struct AuthenticateBody {
    #[serde(alias = "Username", default)]
    pub username: Option<String>,
    #[serde(alias = "Pw", alias = "Password", default)]
    pub pw: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct CreateUserBody {
    #[serde(alias = "Name", alias = "Username", default)]
    pub name: Option<String>,
    #[serde(alias = "Pw", alias = "Password", default)]
    pub pw: Option<String>,
    #[serde(alias = "IsAdministrator", default)]
    pub is_administrator: Option<bool>,
    #[serde(alias = "LibraryIds", default)]
    pub library_ids: Option<Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
pub struct UpdateUserBody {
    #[serde(alias = "Name", alias = "Username", default)]
    pub name: Option<String>,
    #[serde(alias = "Pw", alias = "Password", default)]
    pub pw: Option<String>,
    #[serde(alias = "IsDisabled", default)]
    pub is_disabled: Option<bool>,
    #[serde(alias = "IsAdministrator", default)]
    pub is_administrator: Option<bool>,
    #[serde(alias = "LibraryIds", default)]
    pub library_ids: Option<Vec<String>>,
}

fn users_json(state: &Arc<AppState>) -> Result<Json<Value>, AppError> {
    let users = state.runtime.users().map_err(AppError::Internal)?;
    let values: Vec<Value> = users.iter().map(dto::user_json).collect();
    Ok(Json(Value::Array(values)))
}

/// 仅返回当前账号可见的用户条目；管理员可查看全部账号，普通账号仅可查看自身。
fn visible_users(auth: &Auth, state: &Arc<AppState>) -> Result<Vec<Value>, AppError> {
    let users = state.runtime.users().map_err(AppError::Internal)?;
    Ok(users
        .iter()
        .filter(|u| auth.user.is_administrator || u.id == auth.user_id())
        .map(dto::user_json)
        .collect())
}

/// 校验库 ID 均存在且在当前管理员可见范围内，去重并保持配置顺序。
fn check_library_ids(auth: &Auth, ids: &[String]) -> Result<Vec<String>, AppError> {
    let mut allowed = Vec::new();
    for id in ids {
        if !auth.user.can_see_library(id) {
            return Err(AppError::Forbidden(
                "不能分配未授权给自己的媒体库".to_owned(),
            ));
        }
        if !allowed.contains(id) {
            allowed.push(id.clone());
        }
    }
    Ok(allowed)
}

fn ensure_admin(auth: &Auth) -> Result<(), AppError> {
    if auth.user.is_administrator {
        Ok(())
    } else {
        Err(AppError::Forbidden("只有管理员可以管理账号".to_owned()))
    }
}

pub async fn public(State(state): State<Arc<AppState>>) -> Result<Json<Value>, AppError> {
    users_json(&state)
}

pub async fn all(auth: Auth, State(state): State<Arc<AppState>>) -> Result<Json<Value>, AppError> {
    Ok(Json(Value::Array(visible_users(&auth, &state)?)))
}

pub async fn by_id(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
) -> Result<Json<Value>, AppError> {
    if !auth.user.is_administrator && user_id != auth.user_id() {
        return Err(AppError::Forbidden("不能查看其他账号".to_owned()));
    }
    match state
        .runtime
        .find_user(&user_id)
        .map_err(AppError::Internal)?
    {
        Some(user) => Ok(Json(dto::user_json(&user))),
        None => Err(AppError::NotFound("用户不存在".to_owned())),
    }
}

pub async fn authenticate(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<AuthenticateBody>,
) -> Result<Json<Value>, AppError> {
    let username = body.username.unwrap_or_default();
    let password = body.pw.unwrap_or_default();
    let user = state
        .runtime
        .find_user_by_name(username.trim())
        .map_err(AppError::Internal)?
        .filter(|u| !u.is_disabled);
    let Some(user) = user else {
        return Err(AppError::Unauthorized("用户名或密码错误".to_owned()));
    };
    if !user.password.is_empty() && password != user.password {
        return Err(AppError::Unauthorized("用户名或密码错误".to_owned()));
    }
    let client = parse_client_header(
        headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok()),
    );
    Ok(Json(json!({
        "User": dto::user_json(&user),
        "AccessToken": user.access_token(&state.config.auth.api_key),
        "SessionInfo": {
            "Id": crate::id::stable_guid(&format!("session:{}:{}", client.client, client.device_id)),
            "UserId": user.id,
            "Client": client.client,
            "DeviceId": client.device_id,
            "IsActive": true,
        }
    })))
}

/// BZMedia 管理扩展：新增本地账号并指定其可见媒体库；仅管理员可调用。
pub async fn create(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Json(body): Json<CreateUserBody>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let name = body
        .name
        .ok_or_else(|| AppError::BadRequest("用户名不能为空".to_owned()))?;
    let library_ids = check_library_ids(&auth, body.library_ids.as_deref().unwrap_or(&[]))?;
    let user = state
        .runtime
        .add_user(
            &name,
            body.pw.as_deref().unwrap_or(""),
            body.is_administrator.unwrap_or(false),
            library_ids,
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(dto::user_json(&user)))
}

/// BZMedia 管理扩展：修改用户名、密码、启用状态或可见媒体库；仅管理员可调用。
pub async fn update(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
    Json(body): Json<UpdateUserBody>,
) -> Result<Json<Value>, AppError> {
    ensure_admin(&auth)?;
    let library_ids = match body.library_ids.as_deref() {
        Some(ids) => Some(check_library_ids(&auth, ids)?),
        None => None,
    };
    let user = state
        .runtime
        .update_user(
            &user_id,
            body.name.as_deref(),
            body.pw.as_deref(),
            body.is_disabled,
            body.is_administrator,
            library_ids,
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(dto::user_json(&user)))
}

/// BZMedia 管理扩展：删除本地账号；仅管理员可调用。
pub async fn delete(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
) -> Result<axum::http::StatusCode, AppError> {
    ensure_admin(&auth)?;
    state
        .runtime
        .delete_user(&user_id)
        .map_err(AppError::BadRequest)?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}
