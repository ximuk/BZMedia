#!/usr/bin/env python3
"""BZMedia 通知插件示例：stdin/stdout 逐行 JSON RPC，仅依赖 Python 3 标准库。

环境变量 BZMEDIA_PLUGIN_CONFIG 指向本插件专属 config.json；所有诊断输出写 stderr，
stdout 只输出与请求 id 对应的单行结果，避免破坏宿主协议解析。
"""

import json
import os
import sys
import urllib.error
import urllib.request

PLUGIN_NAME = "webhook-notify"
PLUGIN_VERSION = "1.0.0"
CAPABILITIES = [
    "plugin.hello",
    "plugin.health",
    "plugin.shutdown",
    "notification.send",
]


def load_config():
    path = os.environ.get("BZMEDIA_PLUGIN_CONFIG", "")
    if not path:
        return {}
    try:
        with open(path, "r", encoding="utf-8") as handle:
            data = json.load(handle)
        return data if isinstance(data, dict) else {}
    except (OSError, ValueError) as err:
        print(f"[config] 读取配置失败: {err}", file=sys.stderr)
        return {}


def send_notification(config, params):
    config = effective_config(config, params)
    target = str(config.get("targetUrl") or "").strip()
    if not (target.startswith("http://") or target.startswith("https://")):
        return False, "插件配置 targetUrl 必须是 http(s) 地址"

    payload = {
        "event": params.get("event"),
        "at": params.get("at"),
        "server": params.get("server"),
        "data": params.get("data", {}),
    }
    headers = {"Content-Type": "application/json"}
    token = str(config.get("token") or "").strip()
    if token:
        headers["Authorization"] = "Bearer " + token

    request = urllib.request.Request(
        target,
        data=json.dumps(payload, ensure_ascii=False).encode("utf-8"),
        headers=headers,
        method="POST",
    )
    try:
        with urllib.request.urlopen(request, timeout=8) as response:
            status = getattr(response, "status", 200)
            if 200 <= status < 300:
                return True, f"转发成功 (HTTP {status})"
            return False, f"目标返回 HTTP {status}"
    except urllib.error.HTTPError as err:
        return False, f"目标返回 HTTP {err.code}"
    except (urllib.error.URLError, OSError, ValueError) as err:
        return False, f"转发失败: {err}"


def effective_config(config, params=None):
    """优先使用宿主随 RPC 下发的 config，缺省回退到 BZMEDIA_PLUGIN_CONFIG 文件。"""
    merged = dict(config)
    if isinstance(params, dict) and isinstance(params.get("config"), dict):
        merged.update(params["config"])
    return merged


def handle(envelope):
    request_id = envelope.get("id")
    method = envelope.get("method")
    params = envelope.get("params") or {}
    if not isinstance(params, dict):
        params = {}

    if method == "plugin.hello":
        result = {
            "ok": True,
            "name": PLUGIN_NAME,
            "version": PLUGIN_VERSION,
            "capabilities": CAPABILITIES,
        }
    elif method == "plugin.health":
        config = load_config()
        config = effective_config(config, params)
        target = str(config.get("targetUrl") or "").strip()
        ok = target.startswith("http://") or target.startswith("https://")
        result = {
            "ok": ok,
            "message": "配置有效" if ok else "尚未配置有效的 targetUrl",
        }
    elif method == "plugin.shutdown":
        result = {"ok": True, "message": "bye"}
    elif method == "notification.send":
        config = load_config()
        ok, message = send_notification(config, params)
        result = {"ok": ok, "message": message}
    else:
        return {
            "id": request_id,
            "error": {"code": "E_METHOD_NOT_FOUND", "message": f"未知方法: {method}"},
        }
    return {"id": request_id, "result": result}


def main():
    # Windows 默认控制台编码可能是 GBK；RPC 协议统一使用 UTF-8。
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            envelope = json.loads(line)
        except ValueError:
            print("[rpc] 忽略非法 JSON 请求行", file=sys.stderr)
            continue
        if not isinstance(envelope, dict) or "id" not in envelope:
            continue
        try:
            response = handle(envelope)
        except Exception as err:  # noqa: BLE001 - 单个请求异常不得终止插件进程
            print(f"[rpc] 处理异常: {err}", file=sys.stderr)
            response = {
                "id": envelope.get("id"),
                "error": {"code": "E_INTERNAL", "message": str(err)},
            }
        sys.stdout.write(json.dumps(response, ensure_ascii=True) + "\n")
        sys.stdout.flush()
        if envelope.get("method") == "plugin.shutdown":
            break


if __name__ == "__main__":
    main()
