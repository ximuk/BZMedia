//! WebSocket 实时事件推送：自有客户端 /api/v1/ws 与 Emby 兼容 /embywebsocket。

use crate::{server::AppState, service::access};
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Query, State,
    },
    http::{header::HeaderMap, StatusCode},
    response::IntoResponse,
    routing::get,
    Router,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::sync::broadcast;

#[derive(Clone, Debug)]
pub struct WsEvent {
    pub event: String,
    pub data: Value,
}

pub type WsBus = broadcast::Sender<WsEvent>;

pub fn channel() -> WsBus {
    let (tx, _) = broadcast::channel(256);
    tx
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/v1/ws", get(ws_v1))
        .route("/embywebsocket", get(ws_emby))
        .route("/emby/embywebsocket", get(ws_emby))
}

async fn authorize(
    state: &Arc<AppState>,
    headers: &HeaderMap,
    query: &HashMap<String, String>,
) -> Result<(), StatusCode> {
    let token = query
        .get("api_key")
        .filter(|v| !v.is_empty())
        .cloned()
        .or_else(|| access::extract_token(headers, None))
        .unwrap_or_default();
    if access::resolve_user(state, &token).is_some() {
        Ok(())
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

async fn ws_v1(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, StatusCode> {
    authorize(&state, &headers, &query).await?;
    Ok(ws.on_upgrade(move |socket| handle(socket, state, false)))
}

async fn ws_emby(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, StatusCode> {
    authorize(&state, &headers, &query).await?;
    Ok(ws.on_upgrade(move |socket| handle(socket, state, true)))
}

async fn handle(socket: WebSocket, state: Arc<AppState>, emby: bool) {
    let (mut writer, mut reader) = socket.split();
    let mut events = state.bus.subscribe();
    let hello = if emby {
        json!({"MessageType": "Connected", "Data": {"Service": "BZMedia"}})
    } else {
        json!({"event": "connected", "data": {"service": "BZMedia", "version": env!("CARGO_PKG_VERSION")}})
    };
    if writer
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return;
    }
    let mut ticker = tokio::time::interval(Duration::from_secs(30));
    loop {
        tokio::select! {
            _ = ticker.tick() => {
                if writer.send(Message::Ping(b"bzmedia".to_vec().into())).await.is_err() { break; }
            }
            recv = events.recv() => {
                match recv {
                    Ok(event) => {
                        let payload = if emby {
                            json!({"MessageType": event.event, "Data": event.data})
                        } else {
                            json!({"event": event.event, "data": event.data})
                        };
                        if writer.send(Message::Text(payload.to_string().into())).await.is_err() { break; }
                    }
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        let payload = json!({"event": "lagged", "data": {"dropped": n}});
                        if writer.send(Message::Text(payload.to_string().into())).await.is_err() { break; }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = reader.next() => {
                match incoming {
                    Some(Ok(Message::Ping(data))) => {
                        if writer.send(Message::Pong(data)).await.is_err() { break; }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(Message::Text(text))) if text.trim() == "ping" => {
                        if writer.send(Message::Text("\"pong\"".into())).await.is_err() { break; }
                    }
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}
