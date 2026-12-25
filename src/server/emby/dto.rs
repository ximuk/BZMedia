use crate::{
    media::{
        model::{ItemKind, LibraryInfo, MediaItem},
        MediaIndex,
    },
    state::LocalUser,
};
use serde_json::{json, Map, Value};

pub fn server_id() -> String {
    crate::id::stable_guid("bzmedia-server")
}

pub fn user_json(user: &LocalUser) -> Value {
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

/// 将内部媒体条目转换为 Emby Item 结构，不暴露宿主机路径。
pub fn item_json(item: &MediaItem) -> Value {
    let mut obj = Map::new();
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
    obj.insert("Container".into(), json!(item.container));
    obj.insert("LocationType".into(), json!("FileSystem"));
    obj.insert("HasPrimaryImage".into(), json!(item.has_poster));
    obj.insert("ParentId".into(), json!(item.library_id));

    if item.has_poster {
        obj.insert("ImageTags".into(), json!({ "Primary": "1" }));
        obj.insert("PrimaryImageTag".into(), json!("1"));
    }
    match item.kind {
        ItemKind::Movie => {
            if let Some(year) = item.year {
                obj.insert("ProductionYear".into(), json!(year));
            }
        }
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

/// 将媒体库转换为 Emby CollectionFolder（Views/MediaFolders）条目。
pub fn collection_folder_json(info: &LibraryInfo, server_id: &str) -> Value {
    json!({
        "Id": info.id,
        "ServerId": server_id,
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
