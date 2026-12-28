# BZMedia

一个用 Rust 编写的轻量级个人媒体服务，面向家庭 / 局域网点播场景。
后端提供面向 React 前端的 `/api/v1` 接口，同时保持 BZMedia API（兼容 Emby REST API 核心子集）挂载于 `/emby` 与根路径，既有 Emby 客户端可以直接接入。
观影界面与管理控制台统一为一个 **React + TypeScript + Vite** 应用：视觉沿用 `design-c` 的素宣外观与设计源码，页面布局参考 Lux（通栏顶栏、居中 Hero、两列媒体库大卡、管理端固定左侧栏与状态行 / 统计 / 正在播放 / 活跃状况），不复制 Lux 源码。

## 项目定位

- **轻量**：单二进制后端 + 静态前端产物；采用嵌入式 SQLite（无独立数据库服务），转码为可选外部 ffmpeg 软件进程（未安装时自动回退原文件直连）。仅 10 个 Rust 依赖（其中 `ureq` 仅用于可选的 TMDB 在线刮削），插件以独立子进程通讯，不增加 Rust 依赖。
- **可维护**：`domain` / `service` / `api` 分层，业务规则唯一实现；`api/v1` 与 `api/emby` 只做适配与 DTO 映射。
- **可对接**：ID 为稳定 GUID，兼容常见 Emby 客户端的浏览与直连播放，同时提供 camelCase 的 `/api/v1` 接口供自有前端使用。

**明确不做**：GPU 硬件转码、音乐库、LiveTV / DLNA / Sync、弹幕、集群与独立数据库服务。元数据支持本地 `.nfo` / `.meta.json`（默认启用、零额外依赖）与可选 TMDB 在线刮削（默认关闭）。基础转码仅提供软件 Remux / 音频兼容 / H.264 三档 HLS，用于无法直接播放原文件的客户端；核心体验仍是原文件直连。

## 功能范围

- 启动时扫描媒体目录并建立内存索引，索引与运行状态持久化于嵌入式 SQLite（`data/bzmedia.db`）；`notify` 实时监听媒体目录并按防抖窗口增量更新索引，同时支持管理接口手动重扫与扫描任务/作业历史。
- Emby 兼容 UDP 7359 局域网自动发现；提供 `/api/v1/ws` 与 `/embywebsocket` WebSocket 事件推送（令牌鉴权、30 秒心跳）。
- 外挂字幕（`.srt` / `.vtt` / `.ass` / `.ssa`）列表与轨道播放；可选 ffmpeg 基础软件转码（Remux / 音频兼容 / H.264 兼容，HLS 输出、会话上限与空闲回收），未安装 ffmpeg 时自动降级为原文件直连。
- 按 `SxxExx`、发行年份和常见画质标签解析文件名，自动生成标题、季集号与年份；自动识别同目录 `poster.jpg/png/webp` 或同名封面图。
- 原文件直连播放，支持 HTTP `Range` 字节范围请求（206 / 416），浏览器可拖动进度。
- 四类媒体库（电影 / 剧集 / 混合 / 家庭视频）与单库多根路径；全新安装默认 0 个媒体库，管理员可在管理端新增、编辑、删除本地目录并浏览服务器目录，配置持久化于 `data/bzmedia.db`（SQLite），增删改同步重建索引与账号授权。
- 账号本地增删改，按账号分配可见媒体库；视图、条目、封面、流、播放上报均按当前账号校验，跨账号或跨库返回 403。扫描历史与播放记录按账号隔离，上限 `max_scan_history=200`、`max_playback_history=1000` 可配置（1–10000）。
- 元数据按 `MetadataProvider` 抽象接入：本地 `.nfo` / `.meta.json` 与同目录封面默认启用，TMDB 在线刮削可选开启并缓存于 `data_dir/metadata-cache`；扫描或管理端「立即刮削」时写入标题、年份、季集、简介与海报，可在「系统设置」运行期开关。
- 收藏、继续观看、观看历史、相似推荐、虚拟合集；收藏与播放进度统一持久化于 SQLite（首次启动自动迁移旧 `data/state.json` 与 `data/libraries.json`）。
- 管理控制台：运行时长、CPU / 内存 / 磁盘占用、健康诊断、活动与审计记录、作业状态、可启停与调周期的计划任务、媒体库与用户管理、服务器设置。
- 插件与通知：进程外 JSON 行 RPC 插件（`metadata` / `notification` 两类扩展点），支持本地目录或商店 `index.json` 安装、启停、配置、健康检查与日志；内置 Webhook 通知提供器与示例 Python 插件，管理端可配置通知目标、测试投递、轮换密语、查看投递记录与重试。
- 账号安全：修改密码后旧 AccessToken 立即失效，登录令牌带持久化随机因子，避免密码改回原值时旧令牌复活。
- React 前端沿用 `design-c` 视觉令牌，页面布局对齐 Lux：顶栏左品牌 Logo、中五项导航、右账号设置；首页通栏居中 Hero 与两列横幅媒体库卡；管理端固定左侧栏 + 服务器状态行 / 六项统计 / 正在播放 / 活跃状况。默认素宣外观。

## 目录结构

```text
BZMedia/
├── Cargo.toml                 # Rust 依赖与包信息（10 个依赖）
├── config.example.toml        # 配置模板（复制为 config.toml 后修改）
├── src/
│   ├── main.rs                # 启动、扫描、监听与优雅退出
│   ├── config.rs              # 配置加载、校验与旧库格式迁移
│   ├── error.rs               # 统一结构化错误 {error:{code,message,requestId}}
│   ├── id.rs                  # 稳定 GUID 生成
│   ├── metrics.rs             # CPU / 内存 / 磁盘采样（零新增依赖）
│   ├── state.rs               # SQLite 持久化（媒体库、账号、索引、扫描/播放历史、收藏、进度、活动、作业与通知）
│   ├── media/                 # 内存索引、扫描、文件名解析
│   │   ├── mod.rs / model.rs / naming.rs
│   ├── metadata/              # 元数据提供者抽象、本地 .nfo/.meta.json 与可选 TMDB
│   │   ├── mod.rs / local.rs / tmdb.rs
│   ├── service/               # 领域服务：access / catalog / library / playback / system / scheduler / watcher / transcode
│   │   ├── mod.rs / access.rs / catalog.rs / library.rs / playback.rs / system.rs / scheduler.rs / watcher.rs / transcode.rs
│   ├── plugin/                # 插件宿主：清单、存储、子进程 RPC、通知投递
│   │   ├── manifest.rs / store.rs / rpc.rs / host.rs / builtin.rs
│   └── server/                # 路由与适配层
│       ├── mod.rs             # 路由装配与应用状态
│       ├── discovery.rs       # Emby UDP 7359 局域网发现
│       ├── ws.rs              # WebSocket 事件总线与 /api/v1/ws、/embywebsocket
│       ├── stream.rs          # 文件直连、Range 解析与 MIME 映射
│       ├── ui.rs              # React 静态产物托管（/ 与 /admin）
│       ├── v1/                # camelCase 自有接口（React 前端使用）
│       │   ├── mod.rs / auth.rs / catalog.rs / health.rs / playback.rs / admin.rs
│       │   ├── plugins.rs / notifications.rs / transcode.rs
│       └── emby/mod.rs        # BZMedia API 兼容层（/ 与 /emby）
├── examples/plugins/webhook-notify/  # 零第三方依赖 Python 通知插件示例
├── docs/FEATURES-PLUGINS.md   # 插件协议、通知与计划任务契约
├── web/                       # React + TS + Vite 统一前端（观影 + /admin 控制台）
│   ├── index.html / package.json / vite.config.ts / tsconfig.json
│   └── src/{main.tsx,App.tsx,api.ts,endpoints.ts,types.ts,router.ts,theme.tsx,icons.tsx,
│            components/,views/,views/admin/,design/}
├── brand/                     # 「BZMedia」Logo 主文件、变体与 Web 图标
├── design/ / design-b/ / design-c/  # 界面视觉设计稿（星图 / 夜卷 / 素宣）
├── .gitignore
└── LICENSE
```

## 快速开始

要求：Rust 1.85+，Node.js 18+（构建前端时使用）。

```bash
# 1. 准备配置（全新启动默认 0 个媒体库）
cp config.example.toml config.toml

# 2. 构建 React 前端（产物输出到 web/dist，同时托管 / 与 /admin）
cd web && npm install && npm run build && cd ..

# 3. 构建并启动后端
cargo build --release
./target/release/bzmedia
```

打开 `http://127.0.0.1:8080` 使用观影界面，打开 `http://127.0.0.1:8080/admin` 使用管理控制台；
管理控制台首次登录后可在「媒体库管理」中新增本地目录并立即扫描。
自有接口位于 `http://127.0.0.1:8080/api/v1`，BZMedia 兼容接口挂载于 `/emby`（同时兼容无前缀路径）。

开发时可在 `web/` 执行 `npm run dev` 热更新，Vite 会将 `/api`、`/emby` 与 `/health` 代理到 `127.0.0.1:8080`。

## 配置说明

配置加载优先级：`--config <PATH>` > 环境变量 `BZMEDIA_CONFIG` > `./config.toml`。

| 段落 | 字段 | 说明 | 默认值 |
| --- | --- | --- | --- |
| `[server]` | `host` / `port` | 监听地址与端口 | `127.0.0.1` / `8080` |
| `[server]` | `web_dir` | React 前端静态产物目录 | `web/dist` |
| `[server]` | `admin_dir` | 预留管理端目录；若不存在 `index.html` 则回退 `web_dir` | `admin/dist` |
| `[server]` | `data_dir` | SQLite 数据库（`bzmedia.db`，含媒体库配置、索引、扫描历史、播放记录、账号、收藏、转码会话与插件状态）及缓存、插件目录的持久化目录 | `data` |
| `[server]` | `max_scan_history` | 每个账号最多保留的扫描任务历史条数（1–10000） | `200` |
| `[server]` | `max_playback_history` | 每个账号最多保留的播放记录条数（1–10000） | `1000` |
| `[auth]` | `username` / `password` | 初始管理员凭据；密码为空表示仅凭用户名登录 | `admin` / 空 |
| `[auth]` | `api_key` | 可选静态 API Key；留空时只接受登录下发的 AccessToken | 空 |
| `[[libraries]]` | `name` / `kind` / `path` / `paths` | 可选，旧配置兼容/首次初始化种子 | 默认 0 个库 |
| `[scan]` | `extensions` | 允许扫描的视频扩展名（含 `.strm` 指针文件；管理端「系统设置」可覆盖） | `mp4/mkv/webm/avi/mov/m4v/ts/strm` |
| `[scan]` | `watch` / `watch_debounce_ms` | 媒体目录实时增量监听与事件合并窗口（毫秒） | `true` / `600` |
| `[discovery]` | `enabled` / `port` | Emby 兼容 UDP 7359 局域网自动发现 | `true` / `7359` |
| `[transcode]` | `enabled` / `ffmpeg_path` / `max_sessions` | 可选 ffmpeg 软件转码；`ffmpeg_path` 留空自动探测，同时 HLS 会话上限 1–8 | `true` / 空 / `2` |
| `[metadata]` | `local_nfo` | 启用本地 `.nfo` / `.meta.json` 元数据与封面识别（运行期可切换） | `true` |
| `[metadata.tmdb]` | `enabled` / `api_key` | 启用 TMDB 在线刮削；开启时必须提供 `api_key`，否则启动报错；也可在管理端「服务器设置」页面填写密钥（保存于 `data/bzmedia.db`，不回传前端） | `false` / 空 |
| `[metadata.tmdb]` | `language` / `cache_days` | TMDB 检索语言与搜索结果缓存天数（`force` 刮削跳过缓存） | `zh-CN` / `30` |

也支持通过环境变量覆盖配置（优先级高于 `config.toml`）：`BZMEDIA_CONFIG`（指定配置文件路径）、`BZMEDIA_SERVER_HOST`、`BZMEDIA_SERVER_PORT`、`BZMEDIA_SERVER_DATA_DIR`、`BZMEDIA_AUTH_USERNAME`、`BZMEDIA_AUTH_PASSWORD`、`BZMEDIA_METADATA_LOCAL_NFO`、`BZMEDIA_METADATA_TMDB_ENABLED`、`BZMEDIA_METADATA_TMDB_API_KEY`、`BZMEDIA_METADATA_TMDB_LANGUAGE`、`BZMEDIA_SCAN_WATCH`、`BZMEDIA_DISCOVERY_ENABLED`、`BZMEDIA_TRANSCODE_ENABLED`；布尔变量接受 `true/false/1/0/yes/no/on/off`，非法值会拒绝启动。

局域网使用时请将 `host` 改为 `0.0.0.0` 并设置非空 `password` 或 `api_key`。
服务面向可信家庭网络，不提供 TLS；账号间媒体库与历史记录相互隔离，但不提供角色体系，不建议直接暴露到公网。
`/admin` 与观影端共用同一 React 应用与同一套 `/api/v1` 接口；运行状态与媒体索引持久化于 `data/bzmedia.db`（SQLite WAL 模式，迁移旧 `data/state.json` 与 `data/libraries.json`，保留原文件不删除）。
首次启动的 `[auth]` 管理员拥有全部媒体库；之后在管理端为每个账号分配可见库。静态 `api_key` 视为首个启用管理员的访问凭据。

## API 概览

### 自有接口 `/api/v1`（camelCase）

统一分页响应 `{items, total, page, pageSize}`，统一错误 `{error: {code, message, requestId}}`；认证通过 `X-Emby-Token`、`?api_key=` 或 `Authorization: Emby ..., Token="..."` 传递。

- 认证：`POST /auth/login`、`POST /auth/logout`、`GET /auth/me`
- 浏览：`GET /libraries`、`GET /libraries/{libraryId}/items`、`GET /home`、`GET /search`、`GET /collections/{collectionId}`
- 条目：`GET /items/{itemId}`、`/similar`、`/images/{imageType}`、`/stream`（Range）、`/download`
- 个人：`GET /favorites`、`PUT|DELETE /items/{itemId}/favorite`、`POST /items/{itemId}/progress`、`GET|DELETE /continue-watching`、`GET /watch-history`
- 管理（仅管理员）：`/admin/dashboard`、`/admin/health`、`/admin/activity`、`/admin/audit`、`/admin/jobs`、`/admin/scheduled-tasks`（`GET`、单任务 `GET|PUT`）、`/admin/tasks/scan`、`/admin/settings`、`/admin/users`、`/admin/libraries`、`/admin/directory-browse`、`POST /admin/metadata/scrape`（`{libraryId?, force, targetIds?}`）、`PATCH /me/password`
- 插件：`GET /admin/plugins`、`/installed`、`/notification-providers`、`/check-updates`、`/plugin-store`、`POST /admin/plugins/install`、`DELETE|PATCH /admin/plugins/{id}`、`PUT|GET /admin/plugins/{id}/config|enabled|logs|icon`、`POST /admin/plugins/{id}/check-health`
- 通知：`GET|POST /admin/notifications/destinations`、`PATCH|DELETE /admin/notifications/destinations/{id}`、`POST .../test`、`POST .../rotate-secret`、`GET .../deliveries`、`POST .../deliveries/{id}/retry`
- 字幕与转码：`GET /items/{itemId}/subtitles`、`/subtitles/{index}`、`GET /transcode/status`、`POST /items/{itemId}/transcode`、`GET /transcode/{session}/{file}`、`DELETE /transcode/{session}`
- 实时事件：`GET /ws`（需 `?api_key=`，推送 `connected`、扫描与播放等事件；兼容层 `/embywebsocket`）
- 公开探针：`GET /health`（`{status, service, version, items, uptimeMs}`）

### 兼容层（PascalCase，`/emby` 与根路径双挂载）

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/System/Info/Public`、`/System/Info` | 服务器信息 |
| GET | `/Users/Public`、`/Users`、`/Users/{UserId}` | 用户信息 |
| POST | `/Users/AuthenticateByName` | 登录，返回 `AccessToken` |
| POST | `/Users`、PUT / DELETE `/Users/{UserId}` | 本地账号增删改 |
| POST | `/Sessions/Logout` | 退出登录（204） |
| GET | `/Library/MediaFolders`、`/Library/VirtualFolders/Query`、`/Users/{UserId}/Views` | 媒体库列表 |
| GET | `/Items`、`/Users/{UserId}/Items` | 条目分页查询 |
| GET | `/Items/{Id}`、`/Users/{UserId}/Items/{Id}` | 单个条目详情 |
| GET | `/Items/{Id}/Images/{ImageType}` | 封面图 |
| GET | `/Videos/{Id}/stream`、`/Videos/{Id}/stream.{Container}`、`/Items/{Id}/Download` | 原文件直连与 Range 播放 |
| POST | `/Sessions/Playing`、`/Playing/Progress`、`/Playing/Stopped` | 播放状态上报（204，同时持久化记录） |
| POST | `/System/Scan` | 重建内存索引并记录任务历史 |
| GET / POST | `/Library/Libraries` | 查询/新增媒体库目录（多类型、多根路径 `paths`） |
| PUT / DELETE | `/Library/Libraries/{Id}` | 编辑/删除媒体库目录 |
| GET | `/System/Dashboard`、`/System/DirectoryBrowse`、`/System/Scans`、`/System/PlaybackHistory` | 管理仪表盘、目录浏览与历史查询 |

浏览器 `<video>` / `<img>` / WebSocket 无法附加自定义请求头，因此流、封面、字幕、HLS 分片与 WebSocket 使用同样支持的 `api_key` 查询参数。
所有 ID 均为稳定哈希生成的 GUID，重启后保持不变；JSON 响应不暴露宿主机文件路径。扫描不跟随符号链接；只接受由索引映射出的路径，不接收用户传入的文件路径。
媒体库 `kind` 支持 `movie` / `tv` / `mixed` / `homevideo`，`paths` 为根目录数组（兼容旧单路径 `path`）；`mixed` 与 `tv` 均按 `SxxExx` 解析剧集条目。目录浏览只读且仅管理员可用。

## 插件、通知与计划任务

完整协议与接口契约见 [docs/FEATURES-PLUGINS.md](docs/FEATURES-PLUGINS.md)。

- **插件形态**：`manifest.json`（`formatVersion=1`、`apiVersion=1`）声明能力、权限与配置字段；宿主以独立子进程启动，通过 stdin/stdout 单行 JSON 行 RPC 通讯，响应上限 4 MiB、stderr 保留最近 200 行。只内置 `metadata` 与 `notification` 两类扩展点，不开放宿主机文件系统 API。
- **安装与来源**：管理端「插件库 → 插件商店」支持本地目录安装（`POST /api/v1/admin/plugins/install` 传 `path`）与可配置的远程 `index.json` 商店（含 SHA-256 校验）；已安装插件位于 `data_dir/plugins/<id>/`，配置保存在各自目录的 `config.json` 并仅通过 `BZMEDIA_PLUGIN_CONFIG` 环境变量传给子进程。
- **随仓库示例**：`examples/plugins/webhook-notify/` 是仅依赖 Python 3 标准库的通知插件，演示 `plugin.hello` / `plugin.health` / `notification.send`；另有内置 `builtin.webhook` 提供器（请求头 `X-BZMedia-Token`），无需运行外部进程即可投递。
- **通知与事件**：8 类事件（`MEDIA_ADDED`、`MEDIA_REMOVED`、`METADATA_UPDATED`、`SCAN_COMPLETED`、`SCAN_FAILED`、`JOB_FAILED`、`PLAYBACK_STARTED`、`PLAYBACK_STOPPED`），支持目标启停、密语轮换、测试投递、投递记录查询与失败重试。
- **计划任务**：`startup-scan`（启动扫描）、`periodic-scan`（周期扫描，最小间隔 5 分钟）、`metadata-refresh`（元数据刷新）在管理端「任务与日志」可启停并调整周期；刮削作业支持 `targetIds` 定向目标与原子取消标志。

## Web 前端

单一 React + TypeScript + Vite 应用 `web/`：`src/design/` 复用 `design-c` 的全局与各屏 CSS，并由 `lux-layout.css` 覆盖页面布局对齐 Lux；组件使用同源 DOM 结构与 `MarkIcon` / `OrnamentIcon` 品牌路径，仅注入真实数据、登录态与交互。顶栏为左品牌 Logo、中五项导航（首页 / 媒体库 / 收藏 / 历史 / 搜索）、右「账号设置」；管理端为左侧竖排菜单 + 主区状态行与统计。路由采用 hash（`/ #/library #/favorites #/history #/search #/item/:id #/watch/:id #/admin`），所有视图静态引入。
视觉令牌沿用 `design-c` 的 `html[data-theme=plain|star|night]` 语义，默认 `plain`；界面不提供主题切换入口。播放弹层会按需加载外挂字幕轨道，并在检测到 ffmpeg 时提供「兼容播放」（HLS，基于 `hls.js`），关闭或切换回直连时自动释放转码会话。

## 品牌与视觉资产

「BZMedia」主图标采用方案 A「云尾播放」，以白泽瑞兽云尾负形收成播放方向，兼顾东方神兽意象与轻盈现代感。
`brand/` 提供主图标、横版文字标、小尺寸简化图标、单色/反白变体与 Web 图标；`brand/BRAND.md` 记录配色与使用规范。
设计稿用 `currentColor` 跟随主题，主色玉青 `#1D6A62`、深色深墨玉 `#0B1220`、点缀淡金 `#C9A66B`。

## 文件命名与封面

电影示例：`The.Matrix.1999.1080p.BluRay.x264.mkv` → 标题 `The Matrix`，年份 `1999`。
剧集示例：`Breaking.Bad.S01E02.720p.WEB-DL.mp4` → 标题 `S01E02`，剧名 `Breaking Bad`，S1E2。
解析规则位于 `src/media/naming.rs`，不依赖正则库；若标题为空则回退到上级目录名。
将 `poster.jpg` / `poster.png` / `poster.webp` 或 `<视频文件名>.jpg` 放在视频同目录即可显示封面。

### 扫描规则

- 启动时按当前媒体库列表递归扫描并建立内存索引（同时持久化到 SQLite，重启可直接复用）；`notify` 实时监听库目录并按 `[scan].watch_debounce_ms` 合并事件，增量更新受影响条目；新增/修改/删除媒体库或手动重扫时重建索引。
- 仅收录 `[scan].extensions` 允许的扩展名（管理端「系统设置」可覆盖），跳过点开头文件与目录，不跟随符号链接以避免循环。
- 按 `SxxExx`（剧集/混合库）、1900–2099 年份与常见画质标签解析文件名；标题为空时回退上级目录名；条目 ID 由媒体库与相对路径稳定哈希生成，重启不变。
- 剧集库会向上查找剧集目录，从目录名提取剧名、年份与 `{tmdb-123456}` 形式的 TMDB ID，并清洗中文集数、画质与编码噪声；季集条目同步输出 `seriesName`、`productionYear` 与 `tmdbId`。
- 封面优先取同目录 `poster.jpg/png/webp`，其次取与视频同名的图片；剧集目录的 `poster.jpg/png/webp` 也可作为整季海报；支持在扩展名中加入图片格式以扩展同名封面匹配。

### .strm 指针文件

`.strm` 默认纳入扫描扩展名，文件名按上述规则解析标题与季集号，内容取首个非空且非 `#` 开头的行作为目标：

- **同库本地视频**：支持绝对路径或相对路径（先按 `.strm` 所在目录解析，再按媒体库根目录解析）。目标必须位于**同一个媒体库的根目录内**、且为允许的视频扩展名（不能指向另一个 `.strm` 或文本文件）；不跟随符号链接。越界目标不索引、不播放，以保证账号间媒体库隔离。目标文件大小用于展示，播放复用原文件的 Range 流式响应。
- **远程地址**：`http://` 或 `https://` 地址在播放时返回 `302 Found` 由客户端直接访问，服务不做代理、不缓存；URL 不得包含控制字符或空白。其他协议不支持。
- 目标文件暂时不存在时仍保留条目，播放时返回 404；若 `.strm` 本身为空或目标越界，则扫描阶段跳过。

### 元数据与刮削

元数据提供者按 `MetadataProvider` trait 抽象，扫描时按「本地优先、命中即止」顺序调用，结果写入条目的 `overview` / `metadataSource` 与海报字段：

- **本地（默认启用）**：依次查找 `<视频名>.meta.json`、`<视频名>.nfo`、`movie.nfo` / `tvshow.nfo`；支持大小写不敏感的 XML 标签与 CDATA，可指定 `title` / `series_name` / `year` / `season` / `episode` / `overview` / `poster`，海报只接受同目录本地图片，不读取远程或越界路径。无需任何网络或额外依赖。
- **TMDB（默认关闭）**：在 `config.toml` 配置 `[metadata.tmdb]`、设置 `BZMEDIA_METADATA_TMDB_API_KEY` 环境变量，或直接在管理端「服务器设置 → 元数据刮削」粘贴 API Key 并点击「保存密钥」（密钥仅保存在本机 `data_dir/bzmedia.db`，不会回传前端）；开启后按标题与年份检索电影或剧集，剧集另取对应季集信息。海报与搜索结果缓存于 `data_dir/metadata-cache`，默认缓存 30 天；网络异常时降级跳过，不影响扫描与播放。
- **运行期开关与手动刮削**：管理端「服务器设置」可切换 `metadataLocalNfo` / `metadataTmdbEnabled`（开启 TMDB 需已配置 `api_key`），点击「立即刮削元数据」调用 `POST /api/v1/admin/metadata/scrape`（可选 `libraryId` 与 `force: true` 强制忽略缓存）并记录作业历史。

### 技术信息侧车与首页聚合

- 若视频或 `.strm` 同目录存在 `<文件名>-mediainfo.json`（Emby 风格媒体信息数组），扫描时读取其中 `Size`、`RunTimeTicks`、视频宽高与编码、音轨信息，用于展示真实文件大小、单集时长与分辨率（如 `4K`）；没有侧车文件时回退为 `.strm` 大小或不显示。侧车仅用于展示，不读取或暴露宿主机路径。
- `GET /api/v1/home` 在 `recentlyAdded` 之外返回 `series`：按「媒体库 + 剧名」将季集条目聚合为剧级卡片（含集数、年份、分辨率、TMDB ID 与简介），首页 Hero 与「最新更新」优先展示剧级结果，避免平铺大量单集占位卡片。

## 测试与检查

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo build --release
cd web && npm run build
```

## 许可证

MIT，详见 [LICENSE](LICENSE)。
