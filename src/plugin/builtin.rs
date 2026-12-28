//! 无需外部运行时的内置 Webhook 通知器。

use serde_json::Value;
use std::time::Duration;

pub const BUILTIN_WEBHOOK: &str = "builtin.webhook";

/// POST JSON 到 url；secret 非空时置于 X-BZMedia-Token 请求头。
pub fn send_webhook(url: &str, secret: Option<&str>, payload: &Value) -> Result<String, String> {
    let url = url.trim();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("Webhook 地址必须以 http:// 或 https:// 开头".to_owned());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let mut request = agent.post(url);
    if let Some(token) = secret.map(str::trim).filter(|s| !s.is_empty()) {
        request = request.header("X-BZMedia-Token", token);
    }
    match request.send_json(payload) {
        Ok(response) => {
            let status = response.status();
            if status.is_success() {
                Ok(format!("HTTP {}", status.as_u16()))
            } else {
                Err(format!("Webhook 返回 HTTP {}", status.as_u16()))
            }
        }
        Err(err) => Err(format!("Webhook 请求失败: {err}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rejects_non_http_url() {
        assert!(send_webhook("file:///etc/passwd", None, &json!({})).is_err());
    }
}
