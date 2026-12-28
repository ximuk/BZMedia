# BZMedia 功能对齐与插件系统设计契约

> 本文是「对齐 Lux 功能 + 插件系统」的实施契约，仅学习 Lux 的架构、接口形态与交互设计（LUX-NCSAL 1.0），不复制其源码或文档文本。BZMedia 保持 MIT、单二进制 + 静态前端、无外部数据库、无转码。

## 1 范围决策

- **补齐**：插件系统（进程外 JSON 行 RPC + manifest + 商店/已安装管理）、通知（内置 Webhook + 插件通知器、目标与投递记录）、真实计划任务调度与可中断扫描、定向元数据刮削、账号自助改密与令牌撤销。
- **明确不做**：服务端转码/HLS、PostgreSQL/数据库迁移、89 条 Emby 全兼容、WebSocket、弹幕/片头片尾/人物图谱、ADR-055 v2 全量 Host API 与商店生态。
- **依赖约束**：Cargo.toml 保持现有 7 个依赖（axum/serde/serde_json/tokio/tokio-util/toml/ureq），插件协议基于 std::process + serde_json 实现，零新增 Rust 依赖。

## 2 插件系统（MVP）

### 2.1 目录与 manifest
- 插件目录：`[server] data_dir/plugins/<id>/`，内含 `manifest.json`、入口脚本/可执行文件与可选 `assets/icon.png`；服务启动时自动发现已启用插件。
- `manifest.json`（formatVersion=1, apiVersion=1）：`id`、`name`、`description`、`version`、`category`（媒体/刮削器/通知/工具/网络/迁移）、`type`（`metadata` | `notification` | `general`）、`runtime: { kind: "process", command: "python"|"node"|"./bin", args: [...] }`、`entrypoint`、`capabilities: string[]`、`configFields: [{key,label,type,required,default,options?,sensitive?}]`、`permissions: {network?,filesystem?,hostApi?}`。
- 插件只通过环境变量 `BZMEDIA_PLUGIN_CONFIG` 获得自身专属 JSON 配置文件路径；`permissions.hostApi` 默认关闭，MVP 不向插件开放宿主数据库或媒体根目录。

### 2.2 进程 RPC 协议
- 子进程 stdin/stdout 逐行 JSON：`{"id":"<uuid>","method":"...","params":{...}}` → 单行 `{"id":"<uuid>","result":{...}}` 或 `{"id":"<uuid>","error":{"code":"...","message":"..."}}`。
- 生命周期：`plugin.hello` → `{name,version,capabilities}`；`plugin.health` → `{ok,message}`；`plugin.shutdown`（500ms 宽限后 kill）。
- 功能方法：`metadata.search` / `metadata.get`（参数 `{query, year?, id?, config}`），`notification.send`（参数 `{event, at, server, data, config}`），`general.invoke`（参数 `{method, params, config}`）。
- 超时：hello/health 5s、metadata 8s、notification 10s；stdout 响应上限 4MiB；stderr 按行采集，环形缓冲保留最近 200 行供日志查询。失败静默降级并写审计事件，不影响主流程。

### 2.3 商店与持久化
- 商店来源 `GET/PUT /api/v1/admin/plugin-store`：`{url, enabled}`，默认为空（仅本地目录安装）；可指向本地 `plugins/index.json` 或 HTTPS `index.json`，条目含 `{id,name,description,version,category,type,author,downloadUrl?,localPath?,sha256?}`。
- 安装来源：`POST /api/v1/admin/plugins/install` 接受 `{path?}`（本地插件目录或单文件 + 同名 `.manifest.json`）或 `{id?, url?}`（从商店条目下载单文件/复制本地目录）；校验 id 合法性（小写字母数字与 `-_.`）、SHA-256（若提供）、manifest 必填字段与 apiVersion，复制到 `data/plugins/<id>/`。
- 插件状态 `plugins: Vec<PluginState>` 持久化到 `data/bzmedia.db` 的 `state_rows` 表：`{id,version,enabled,config,installedAt,lastHealth,lastError,source}`；启停、配置、安装、卸载均写 `ActivityEvent` 审计。
- 示例插件随仓库提供：`examples/plugins/webhook-notify/`（Python 3 单文件 + manifest.json，实现 `plugin.hello/health/shutdown/notification.send`），以及无需外部运行时的内置 `builtin.webhook` 通知器。

### 2.4 与核心流程集成
- 元数据：`MetadataService` 装配已启用的 `metadata` 插件，作为本地 NFO/TMDB 之后的补充 provider；扫描/刮削调用 `metadata.search`/`metadata.get`，超时或异常降级。
- 通知：扫描完成/失败、作业失败、播放开始/停止、媒体增删触发事件分发到已启用通知目标（内置 Webhook 或 `notification` 插件），生成投递记录；失败标记 `failed` 可重试。

## 3 新增 REST API（全部 camelCase，管理员鉴权；除登录/改密）

### 3.1 插件
| 方法与路径 | 请求 | 响应 |
|---|---|---|
| GET /api/v1/admin/plugins?q=&page=&pageSize= | - | `{items: PluginDto[], total, page, pageSize}` |
| GET /api/v1/admin/plugins/installed | - | `{items: PluginDto[], total}` |
| GET /api/v1/admin/plugins/notification-providers | - | `{items: [{id,name,description,enabled,configured}], total}` |
| GET /api/v1/admin/plugin-store / PUT | `{url?, enabled?}` | `{url, enabled}` |
| POST /api/v1/admin/plugins/install | `{path?, id?, url?, sha256?}` | `{plugin: PluginDto}` |
| DELETE /api/v1/admin/plugins/{id} | - | `{ok: true}` |
| PATCH /api/v1/admin/plugins/{id}/enabled | `{enabled: boolean}` | `{plugin: PluginDto}` |
| PUT /api/v1/admin/plugins/{id}/config | `{config: object}` | `{plugin: PluginDto}` |
| GET /api/v1/admin/plugins/{id}/logs?limit=100 | - | `{lines: string[], total}` |
| POST /api/v1/admin/plugins/{id}/check-health | - | `{ok, message, latencyMs}` |
| POST /api/v1/admin/plugins/check-updates | - | `{items: [{id,currentVersion,latestVersion,updateAvailable}], total}` |

`PluginDto`：`{id,name,description,version,category,type,author,installed,enabled,configured,available,hasUpdate,latestVersion,capabilities,configFields,permissions,iconUrl?}`。

### 3.2 通知
| 方法与路径 | 请求 | 响应 |
|---|---|---|
| GET /api/v1/admin/notifications/destinations | - | `{items: DestinationDto[], total}` |
| POST /api/v1/admin/notifications/destinations | `{name, provider:"builtin.webhook"|<plugin-id>, url?, secret?, events:string[], enabled?}` | `{destination: DestinationDto}` |
| PATCH /api/v1/admin/notifications/destinations/{id} | 同创建的部分字段 | `{destination: DestinationDto}` |
| DELETE /api/v1/admin/notifications/destinations/{id} | - | `{ok:true}` |
| POST /api/v1/admin/notifications/destinations/{id}/test | - | `{ok, message, delivery: DeliveryDto}` |
| POST /api/v1/admin/notifications/destinations/{id}/rotate-secret | - | `{secret}` |
| GET /api/v1/admin/notifications/deliveries?page=&pageSize= | - | `{items: DeliveryDto[], total, page, pageSize}` |
| POST /api/v1/admin/notifications/deliveries/{id}/retry | - | `{delivery: DeliveryDto}` |

`DestinationDto`：`{id,name,provider,url?,secret?,events:string[],enabled,createdAt,lastStatus?}`；`DeliveryDto`：`{id,destinationId,destinationName,event,status:"ok"|"failed",message,at}`。内置 Webhook 以 POST JSON `{event,at,server,data}` 发送，`secret` 非空时置于 `X-BZMedia-Token` 头（可信局域网校验，不做加密签名）。
事件枚举：`MEDIA_ADDED`、`MEDIA_REMOVED`、`METADATA_UPDATED`、`SCAN_COMPLETED`、`SCAN_FAILED`、`JOB_FAILED`、`PLAYBACK_STARTED`、`PLAYBACK_STOPPED`。

### 3.3 调度、作业、账号自助
- `GET/PUT /api/v1/admin/scheduled-tasks/{id}`（`{enabled, intervalMinutes}`）：三项真实计划 `startup-scan`（启动时）、`periodic-scan`（周期全量扫描，默认关闭、最小 5 分钟）、`metadata-refresh`（周期元数据刷新，默认关闭）；由 tokio 后台任务按间隔触发，写 JobRecord。
- `POST /api/v1/admin/jobs/{jobId}/cancel`：原子取消标志使正在执行的扫描/刮削提前结束；`POST /api/v1/admin/metadata/scrape` 支持 `targetIds: string[]` 定向更新指定条目元数据。
- `PATCH /api/v1/me/password` `{oldPassword,newPassword}`；登录令牌增加服务端撤销集合，登出后当前令牌立即失效。

## 4 前端新增与视觉约束

- 管理端侧栏 `NAV` 增加「插件库」`#/admin/plugins`、「通知」`#/admin/notifications`（沿用 Lux 左侧栏顺序：仪表盘、媒体库、插件库、通知、用户与权限、任务与日志、活动记录、服务器设置）。顶栏（左 Logo、中五项、右账号设置）保持不变。
- `PluginsView`：顶右「检查更新 / 插件商店来源」，胶囊「插件商店 N / 已安装管理 N」，两列卡片网格（图标、名称、版本、分类徽标、描述、安装/已安装 + 配置/启停/日志/卸载），配置表单由 `configFields` 渲染，诊断弹窗展示 health 与日志。
- `NotificationsView`：胶囊「通知目标 N / 投递记录」，概览（已配置通知/运行中渠道/可用通知器），状态筛选 + 搜索 + 新建通知弹窗，投递记录表支持重试。
- 视觉遵循 `web/src/design/lux-layout.css` 与 `tokens-themes.css` 现有变量，不引入新前端依赖；1280×800 与 390×844 双视口零横向溢出、零 console error。

## 5 实施写域分工

- 后端：`BZMedia/src/**`、`BZMedia/Cargo.toml`（仅在不新增依赖时调整）、`BZMedia/examples/plugins/**`、`BZMedia/config.example.toml`。
- 前端：`BZMedia/web/src/**`。
- 文档与最终验收：由主代理统一修改 `README.md`、`docs/**` 并执行构建/双视口/接口冒烟。
