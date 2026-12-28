//! Emby 兼容 UDP 7359 局域网自动发现（零新增依赖）。

use crate::server::AppState;
use serde_json::{json, Value};
use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
};
use tokio::net::UdpSocket;

/// 通过路由表选择本机用于外出的 IPv4 地址，无需实际发包。
fn local_ipv4(fallback: &str) -> String {
    if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("8.8.8.8:80").is_ok() {
            if let Ok(SocketAddr::V4(addr)) = socket.local_addr() {
                let ip = *addr.ip();
                if !ip.is_unspecified() && !ip.is_loopback() {
                    return ip.to_string();
                }
            }
        }
    }
    fallback
        .parse::<IpAddr>()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_owned())
}

fn build_reply(state: &AppState) -> Value {
    let host = local_ipv4(&state.config.server.host);
    let port = state.config.server.port;
    let id = crate::service::catalog::server_id();
    json!({
        "Address": host,
        "Address2": host,
        "Port": port,
        "HttpPort": port,
        "Name": "BZMedia",
        "Id": id,
        "Version": "1.0.0.0",
        "OperatingSystem": std::env::consts::OS,
        "IPv6Support": false,
    })
}

/// 持续响应 Emby 客户端的 UDP 发现广播；端口占用时仅打印提示，不影响主服务。
pub async fn serve(state: Arc<AppState>) -> std::io::Result<()> {
    if !state.config.discovery.enabled {
        return Ok(());
    }
    let bind = format!("0.0.0.0:{}", state.config.discovery.port);
    let socket = match UdpSocket::bind(&bind).await {
        Ok(socket) => socket,
        Err(err) => {
            eprintln!("[warn] UDP 发现端口 {bind} 不可用，已跳过自动发现：{err}");
            return Ok(());
        }
    };
    println!("局域网发现已启用：UDP {bind}");
    let mut buf = [0u8; 2048];
    loop {
        let (len, peer) = match socket.recv_from(&mut buf).await {
            Ok(v) => v,
            Err(err) => {
                eprintln!("[warn] UDP 发现接收失败：{err}");
                continue;
            }
        };
        let request = String::from_utf8_lossy(&buf[..len]);
        let is_probe = request.contains("Who is EmbyServer?")
            || request.contains("Who is JellyfinServer?")
            || request.trim_start().starts_with('{')
            || request.trim().is_empty();
        if !is_probe {
            continue;
        }
        let reply = build_reply(&state).to_string();
        let bytes = reply.as_bytes();
        if let Err(err) = socket.send_to(bytes, peer).await {
            eprintln!("[warn] UDP 发现回复 {peer} 失败：{err}");
        }
        if let Ok(value) = serde_json::from_str::<Value>(&request) {
            if let Some(port) = value.get("Port").and_then(|v| v.as_u64()) {
                if (1..=65535).contains(&port) {
                    let target = SocketAddr::new(peer.ip(), port as u16);
                    let _ = socket.send_to(bytes, target).await;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_ip_never_empty() {
        assert!(!local_ipv4("127.0.0.1").is_empty());
    }
}
