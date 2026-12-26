//! 公开健康探针，无需认证。

use crate::{server::AppState, service::system};
use axum::{extract::State, Json};
use serde_json::{json, Value};
use std::sync::Arc;

pub async fn probe(State(state): State<Arc<AppState>>) -> Json<Value> {
    let indexed = state
        .index
        .read()
        .map(|i| i.all_items().count())
        .unwrap_or(0);
    Json(json!({
        "status": "ok",
        "service": "BZMedia",
        "version": env!("CARGO_PKG_VERSION"),
        "items": indexed,
        "uptimeMs": system::now_uptime_ms(),
    }))
}
