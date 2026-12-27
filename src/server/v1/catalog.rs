use crate::{
    error::AppError,
    media::{library_id, strm},
    server::{stream, v1, AppState},
    service::{access::Auth, catalog as domain},
};
use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::Response,
    Json,
};
use serde_json::{json, Value};
use std::sync::Arc;

fn item_dto_value(
    item: &crate::media::model::MediaItem,
    auth: &Auth,
    state: &Arc<AppState>,
) -> Value {
    v1::item_value(auth, state, item)
}

fn visible_items<'a, 'b>(
    auth: &'b Auth,
    index: &'a crate::media::MediaIndex,
) -> impl Iterator<Item = &'a crate::media::model::IndexedItem> + use<'a, 'b> {
    index
        .all_items()
        .filter(|i| auth.can_see_library(&i.item.library_id))
}

fn find_item(
    auth: &Auth,
    state: &Arc<AppState>,
    id: &str,
) -> Result<crate::media::model::IndexedItem, AppError> {
    let index = state
        .index
        .read()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    let indexed = index
        .get(id)
        .ok_or_else(|| AppError::NotFound("媒体条目不存在".to_owned()))?;
    domain::ensure_library_access(auth, &indexed.item.library_id)?;
    Ok(crate::media::model::IndexedItem {
        item: indexed.item.clone(),
        path: indexed.path.clone(),
        poster_path: indexed.poster_path.clone(),
    })
}

pub async fn libraries(auth: Auth, State(state): State<Arc<AppState>>) -> Json<Value> {
    let index = state.index.read();
    let infos = index.as_ref().map(|i| i.library_info()).unwrap_or_default();
    drop(index);
    let items: Vec<Value> = infos
        .into_iter()
        .filter(|info| auth.can_see_library(&info.id))
        .map(|info| v1::view_dto(&info, &domain::server_id()))
        .collect();
    let total = items.len();
    Json(v1::paged(items, total, &v1::PageQuery::default()))
}

pub async fn library_items(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(library_id): Path<String>,
    Query(query): Query<v1::PageQuery>,
) -> Result<Json<Value>, AppError> {
    domain::ensure_library_access(&auth, &library_id)?;
    let index = state
        .index
        .read()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    let items = index
        .get_library(&library_id)
        .map(|lib| lib.items.iter().map(|i| i.item.clone()).collect::<Vec<_>>())
        .unwrap_or_default();
    drop(index);
    let total = items.len();
    let page: Vec<Value> = items
        .iter()
        .skip(query.offset())
        .take(query.page_size())
        .map(|i| item_dto_value(i, &auth, &state))
        .collect();
    Ok(Json(v1::paged(page, total, &query)))
}

pub async fn home(auth: Auth, State(state): State<Arc<AppState>>) -> Json<Value> {
    let api_key = auth.user.access_token(&state.config.auth.api_key);
    let index = state.index.read();
    let infos = index.as_ref().map(|i| i.library_info()).unwrap_or_default();
    let libraries: Vec<Value> = infos
        .iter()
        .filter(|info| auth.can_see_library(&info.id))
        .map(|info| v1::view_dto(info, &domain::server_id()))
        .collect();
    let visible: Vec<&crate::media::model::IndexedItem> = index
        .as_ref()
        .map(|i| visible_items(&auth, i).collect())
        .unwrap_or_default();
    let recent: Vec<Value> = visible
        .iter()
        .take(24)
        .map(|indexed| item_dto_value(&indexed.item, &auth, &state))
        .collect();
    let series = group_series(&visible, &api_key);
    drop(index);
    let favorites: Vec<Value> = state
        .runtime
        .favorites(auth.user_id())
        .iter()
        .filter_map(|f| find_item(&auth, &state, &f.item_id).ok())
        .map(|indexed| item_dto_value(&indexed.item, &auth, &state))
        .collect();
    Json(json!({
        "libraries": libraries,
        "recentlyAdded": recent,
        "series": series,
        "favorites": favorites,
    }))
}

/// 将剧集按「媒体库 + 剧名」聚合为剧级卡片，电影保持单条；保持首次出现顺序。
fn group_series(visible: &[&crate::media::model::IndexedItem], api_key: &str) -> Vec<Value> {
    use crate::media::model::ItemKind;
    let mut keys: Vec<String> = Vec::new();
    let mut groups: std::collections::HashMap<String, Vec<&crate::media::model::IndexedItem>> =
        std::collections::HashMap::new();
    for indexed in visible {
        let key = match indexed.item.kind {
            ItemKind::Episode => format!(
                "series:{}:{}",
                indexed.item.library_id,
                indexed
                    .item
                    .series_name
                    .as_deref()
                    .unwrap_or(&indexed.item.title)
            ),
            ItemKind::Movie => format!("movie:{}", indexed.item.id),
        };
        if !groups.contains_key(&key) {
            keys.push(key.clone());
        }
        groups.entry(key).or_default().push(indexed);
    }

    keys.into_iter()
        .take(24)
        .filter_map(|key| {
            let group = groups.get(&key)?;
            let first = *group.first()?;
            let is_series = first.item.kind == ItemKind::Episode;
            let poster = group
                .iter()
                .find(|i| i.item.has_poster)
                .and_then(|i| i.poster_path.as_ref().map(|_| i.item.id.clone()));
            let find_str = |f: fn(&crate::media::model::MediaItem) -> Option<String>| {
                group.iter().find_map(|i| f(&i.item))
            };
            let mut obj = serde_json::Map::new();
            obj.insert("id".into(), json!(first.item.id));
            obj.insert(
                "groupId".into(),
                json!(crate::id::stable_guid(&format!("bzmedia-group:{key}"))),
            );
            obj.insert(
                "type".into(),
                json!(if is_series { "Series" } else { "Movie" }),
            );
            obj.insert(
                "name".into(),
                json!(if is_series {
                    first
                        .item
                        .series_name
                        .as_deref()
                        .unwrap_or(&first.item.title)
                } else {
                    &first.item.title
                }),
            );
            obj.insert("libraryId".into(), json!(first.item.library_id));
            obj.insert("libraryName".into(), json!(first.item.library_name));
            obj.insert(
                "childCount".into(),
                json!(if is_series { group.len() } else { 1 }),
            );
            obj.insert("size".into(), json!(first.item.size));
            obj.insert("hasPrimaryImage".into(), json!(poster.is_some()));
            if let Some(id) = poster {
                obj.insert(
                    "imageUrl".into(),
                    json!(format!(
                        "/api/v1/items/{id}/images/primary?api_key={api_key}"
                    )),
                );
            }
            if let Some(year) = group.iter().find_map(|i| i.item.year) {
                obj.insert("productionYear".into(), json!(year));
            }
            if let Some(overview) = find_str(|i| i.overview.clone()) {
                obj.insert("overview".into(), json!(overview));
            }
            if let Some(source) = find_str(|i| i.metadata_source.clone()) {
                obj.insert("metadataSource".into(), json!(source));
            }
            if let Some(tmdb_id) = group.iter().find_map(|i| i.item.tmdb_id) {
                obj.insert("tmdbId".into(), json!(tmdb_id));
            }
            if let Some(resolution) = find_str(|i| i.resolution.clone()) {
                obj.insert("resolution".into(), json!(resolution));
            }
            if let Some(ticks) = group.iter().find_map(|i| i.item.run_time_ticks) {
                obj.insert("runTimeTicks".into(), json!(ticks));
            }
            Some(Value::Object(obj))
        })
        .collect()
}

pub async fn search(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Query(query): Query<v1::PageQuery>,
) -> Json<Value> {
    let needle = query.q.as_deref().unwrap_or("").trim().to_ascii_lowercase();
    let index = state.index.read();
    let items: Vec<crate::media::model::MediaItem> = index
        .as_ref()
        .map(|i| {
            visible_items(&auth, i)
                .filter(|indexed| {
                    let title = indexed.item.title.to_ascii_lowercase();
                    let file = indexed.item.file_name.to_ascii_lowercase();
                    let series = indexed
                        .item
                        .series_name
                        .as_deref()
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let lib_ok = query
                        .libraryId
                        .as_deref()
                        .is_none_or(|id| id == indexed.item.library_id);
                    let kind_ok =
                        query
                            .kind
                            .as_deref()
                            .or(query.type_.as_deref())
                            .is_none_or(|k| {
                                let want = k.to_ascii_lowercase();
                                want == "movie"
                                    && indexed.item.kind == crate::media::model::ItemKind::Movie
                                    || want == "episode"
                                        && indexed.item.kind
                                            == crate::media::model::ItemKind::Episode
                            });
                    lib_ok
                        && kind_ok
                        && (needle.is_empty()
                            || title.contains(&needle)
                            || file.contains(&needle)
                            || series.contains(&needle))
                })
                .map(|indexed| indexed.item.clone())
                .collect()
        })
        .unwrap_or_default();
    drop(index);
    let total = items.len();
    let page: Vec<Value> = items
        .iter()
        .skip(query.offset())
        .take(query.page_size())
        .map(|i| item_dto_value(i, &auth, &state))
        .collect();
    Json(v1::paged(page, total, &query))
}

pub async fn favorites(auth: Auth, State(state): State<Arc<AppState>>) -> Json<Value> {
    let items: Vec<Value> = state
        .runtime
        .favorites(auth.user_id())
        .iter()
        .filter_map(|f| find_item(&auth, &state, &f.item_id).ok())
        .map(|indexed| item_dto_value(&indexed.item, &auth, &state))
        .collect();
    let total = items.len();
    Json(v1::paged(items, total, &v1::PageQuery::default()))
}

pub async fn collection(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(collection_id): Path<String>,
    Query(query): Query<v1::PageQuery>,
) -> Result<Json<Value>, AppError> {
    let index = state
        .index
        .read()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    let items: Vec<crate::media::model::MediaItem> = visible_items(&auth, &index)
        .filter(|indexed| {
            indexed.item.library_id == collection_id
                || indexed
                    .item
                    .series_name
                    .as_deref()
                    .is_some_and(|s| s == collection_id)
        })
        .map(|indexed| indexed.item.clone())
        .collect();
    drop(index);
    let total = items.len();
    let page: Vec<Value> = items
        .iter()
        .skip(query.offset())
        .take(query.page_size())
        .map(|i| item_dto_value(i, &auth, &state))
        .collect();
    Ok(Json(json!({
        "id": collection_id,
        "items": page,
        "total": total,
    })))
}

pub async fn item(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    let indexed = find_item(&auth, &state, &id)?;
    let mut value = item_dto_value(&indexed.item, &auth, &state);
    let progress = state
        .runtime
        .progress(auth.user_id())
        .into_iter()
        .find(|p| p.item_id == id);
    if let Some(p) = progress {
        value["playbackProgress"] = json!({
            "positionTicks": p.position_ticks,
            "isPaused": p.is_paused,
            "updatedAt": p.updated_at,
        });
    }
    Ok(Json(value))
}

pub async fn similar(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(query): Query<v1::PageQuery>,
) -> Result<Json<Value>, AppError> {
    let target = find_item(&auth, &state, &id)?;
    let index = state
        .index
        .read()
        .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
    let items: Vec<crate::media::model::MediaItem> = visible_items(&auth, &index)
        .filter(|indexed| {
            indexed.item.id != id
                && (indexed.item.library_id == target.item.library_id
                    || indexed.item.kind == target.item.kind
                    || indexed.item.year == target.item.year)
        })
        .take(query.page_size().max(1))
        .map(|indexed| indexed.item.clone())
        .collect();
    drop(index);
    let total = items.len();
    let page: Vec<Value> = items
        .iter()
        .map(|i| item_dto_value(i, &auth, &state))
        .collect();
    Ok(Json(v1::paged(page, total, &query)))
}

pub async fn image(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path((id, image_type)): Path<(String, String)>,
) -> Result<Response, AppError> {
    let kind = image_type.to_ascii_lowercase();
    if !matches!(kind.as_str(), "primary" | "backdrop" | "thumb") {
        return Err(AppError::NotFound("不支持的图片类型".to_owned()));
    }
    let indexed = find_item(&auth, &state, &id)?;
    let path = indexed
        .poster_path
        .ok_or_else(|| AppError::NotFound("封面不存在".to_owned()))?;
    stream::image_response(path).await
}

pub async fn stream(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let path = v1::library_path(&state, &auth, &id)?;
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("strm"))
    {
        let lib_id = {
            let index = state
                .index
                .read()
                .map_err(|_| AppError::Internal("媒体索引锁已损坏".to_owned()))?;
            index
                .get(&id)
                .map(|indexed| indexed.item.library_id.clone())
                .ok_or_else(|| AppError::NotFound("媒体条目不存在".to_owned()))?
        };
        let roots = state
            .runtime
            .libraries()
            .map_err(AppError::Internal)?
            .into_iter()
            .find(|lib| library_id(lib) == lib_id)
            .map(|lib| lib.paths)
            .unwrap_or_default();
        let extensions = state.scan_config().scan.extensions;
        return match strm::resolve(&path, &roots, &extensions) {
            Some(strm::StrmTarget::Local(target)) => stream::file_response(target, range).await,
            Some(strm::StrmTarget::Remote(url)) => {
                let location = HeaderValue::from_str(&url)
                    .map_err(|_| AppError::BadRequest("STRM 远程地址无效".to_owned()))?;
                Response::builder()
                    .status(StatusCode::FOUND)
                    .header(header::LOCATION, location)
                    .body(Body::empty())
                    .map_err(|e| AppError::Internal(e.to_string()))
            }
            None => Err(AppError::NotFound(
                "STRM 目标不可用或超出媒体库范围".to_owned(),
            )),
        };
    }
    stream::file_response(path, range).await
}

pub async fn download(
    auth: Auth,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    stream(auth, State(state), Path(id), headers).await
}
