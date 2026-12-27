//! 媒体条目与媒体库视图检索，统一按账号可见库过滤。

use crate::{
    error::AppError,
    media::{model::ItemKind, MediaIndex},
    server::AppState,
    service::access::Auth,
};
use serde_json::{json, Value};
use std::sync::Arc;

pub fn server_id() -> String {
    crate::id::stable_guid("bzmedia-server")
}

pub fn user_json(user: &crate::state::LocalUser) -> Value {
    json!({
        "Id": user.id,
        "Name": user.name,
        "HasPassword": !user.password.is_empty(),
        "IsAdministrator": user.is_administrator,
        "IsHidden": false,
        "IsDisabled": user.is_disabled,
        "LibraryIds": user.library_ids,
        "Configuration": {},
    })
}

/// 将内部媒体条目转换为兼容 DTO，不暴露宿主机路径。
pub fn item_json(item: &crate::media::model::MediaItem) -> Value {
    let mut obj = serde_json::Map::new();
    obj.insert("Id".into(), json!(item.id));
    obj.insert("ServerId".into(), json!(server_id()));
    obj.insert(
        "Type".into(),
        json!(match item.kind {
            ItemKind::Movie => "Movie",
            ItemKind::Episode => "Episode",
        }),
    );
    obj.insert("Name".into(), json!(item.title));
    obj.insert("MediaType".into(), json!("Video"));
    obj.insert("IsFolder".into(), json!(false));
    obj.insert("Size".into(), json!(item.size));
    if let Some(tmdb_id) = item.tmdb_id {
        obj.insert("TmdbId".into(), json!(tmdb_id));
    }
    if let Some(ticks) = item.run_time_ticks {
        obj.insert("RunTimeTicks".into(), json!(ticks));
    }
    if let Some(resolution) = &item.resolution {
        obj.insert("Resolution".into(), json!(resolution));
    }
    obj.insert("Container".into(), json!(item.container));
    obj.insert("LocationType".into(), json!("FileSystem"));
    obj.insert("HasPrimaryImage".into(), json!(item.has_poster));
    obj.insert("ParentId".into(), json!(item.library_id));
    if item.has_poster {
        obj.insert("ImageTags".into(), json!({ "Primary": "1" }));
        obj.insert("PrimaryImageTag".into(), json!("1"));
    }
    if let Some(year) = item.year {
        obj.insert("ProductionYear".into(), json!(year));
    }
    match item.kind {
        ItemKind::Movie => {}
        ItemKind::Episode => {
            if let Some(series) = &item.series_name {
                obj.insert("SeriesName".into(), json!(series));
            }
            if let Some(season) = item.season {
                obj.insert("ParentIndexNumber".into(), json!(season));
            }
            if let Some(episode) = item.episode {
                obj.insert("IndexNumber".into(), json!(episode));
            }
        }
    }
    Value::Object(obj)
}

pub fn collection_folder_json(info: &crate::media::model::LibraryInfo, sid: &str) -> Value {
    json!({
        "Id": info.id,
        "ServerId": sid,
        "Name": info.name,
        "Type": "CollectionFolder",
        "IsFolder": true,
        "CollectionType": info.kind.collection_type(),
        "ChildCount": info.item_count,
    })
}

pub fn items_result(items: Vec<Value>, total: usize, start_index: usize, limit: usize) -> Value {
    json!({
        "Items": items,
        "TotalRecordCount": total,
        "StartingIndex": start_index,
        "RequestedLimit": limit,
    })
}

pub fn views_for(index: &MediaIndex, allowed: &[String]) -> Value {
    let sid = server_id();
    let items: Vec<Value> = index
        .library_info()
        .into_iter()
        .filter(|info| allowed.iter().any(|id| id == &info.id))
        .map(|info| collection_folder_json(&info, &sid))
        .collect();
    let total = items.len();
    items_result(items, total, 0, total.max(1))
}

pub fn ensure_library_access(auth: &Auth, library_id: &str) -> Result<(), AppError> {
    if auth.can_see_library(library_id) {
        Ok(())
    } else {
        Err(AppError::Forbidden("无权访问该媒体库".to_owned()))
    }
}

#[allow(clippy::too_many_arguments)]
pub fn query_items(
    auth: &Auth,
    state: &Arc<AppState>,
    parent_id: Option<&str>,
    search_term: Option<&str>,
    include_types: Option<&str>,
    sort_by: Option<&str>,
    start_index: usize,
    limit: usize,
) -> Result<Value, AppError> {
    if let Some(parent) = parent_id {
        ensure_library_access(auth, parent)?;
    }
    let index = state
        .index
        .read()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    let mut items: Vec<crate::media::model::MediaItem> = match parent_id {
        Some(id) => index
            .get_library(id)
            .map(|lib| lib.items.iter().map(|i| i.item.clone()).collect())
            .unwrap_or_default(),
        None => index.all_items().map(|i| i.item.clone()).collect(),
    };
    items.retain(|item| auth.can_see_library(&item.library_id));
    if let Some(term) = search_term.map(str::trim).filter(|s| !s.is_empty()) {
        let needle = term.to_lowercase();
        items.retain(|item| {
            item.title.to_lowercase().contains(&needle)
                || item.file_name.to_lowercase().contains(&needle)
                || item
                    .series_name
                    .as_deref()
                    .is_some_and(|s| s.to_lowercase().contains(&needle))
        });
    }
    if let Some(types) = include_types {
        let wanted: Vec<&str> = types.split(',').map(str::trim).collect();
        items.retain(|item| {
            wanted.iter().any(|t| {
                t.eq_ignore_ascii_case("movie") && item.kind == ItemKind::Movie
                    || t.eq_ignore_ascii_case("episode") && item.kind == ItemKind::Episode
            })
        });
    }
    match sort_by.unwrap_or("").to_ascii_lowercase().as_str() {
        "datecreated" | "premieredate" => {
            items.sort_by(|a, b| b.year.cmp(&a.year).then(a.title.cmp(&b.title)))
        }
        "size" => items.sort_by(|a, b| b.size.cmp(&a.size).then(a.title.cmp(&b.title))),
        _ => items.sort_by(|a, b| {
            a.title
                .to_lowercase()
                .cmp(&b.title.to_lowercase())
                .then(a.year.cmp(&b.year))
        }),
    }
    let total = items.len();
    let page: Vec<Value> = items
        .into_iter()
        .skip(start_index)
        .take(limit)
        .map(|i| item_json(&i))
        .collect();
    Ok(items_result(page, total, start_index, limit))
}

pub fn item_by_id(auth: &Auth, state: &Arc<AppState>, id: &str) -> Result<Value, AppError> {
    let index = state
        .index
        .read()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    if let Some(indexed) = index.get(id) {
        ensure_library_access(auth, &indexed.item.library_id)?;
        return Ok(item_json(&indexed.item));
    }
    if let Some(lib) = index.get_library(id) {
        ensure_library_access(auth, &lib.info.id)?;
        return Ok(collection_folder_json(&lib.info, &server_id()));
    }
    Err(AppError::NotFound("媒体条目不存在".to_owned()))
}
