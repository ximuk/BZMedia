# BZMedia

一个用 Rust 编写的轻量级个人媒体服务，面向家庭 / 局域网点播场景。
后端实现 BZMedia API（兼容 Emby REST API 核心子集），既有 Emby 客户端可以直接接入；
内置观影前端使用 Vue 3 + Vite 构建并直接复用 `design-c` 设计源码，独立管理界面使用 Vue 3 + TypeScript + Vite + Naive UI，
两者均调用同一套后端接口，不维护第二套业务接口。

## 项目定位

- **轻量**：单二进制后端 + 静态前端产物，无外部数据库、无转码进程、无插件系统；仅 6 个 Rust 依赖。
- **可维护**：模块化目录，核心逻辑都有单元测试；观影前端与管理界面各自独立，互不耦合。
- **可对接**：ID 为稳定 GUID，接口字段遵循 BZMedia API 约定，兼容常见 Emby 客户端的浏览与直连播放。

**明确不做**：视频转码、在线刮削、字幕与音乐库、多用户角色与细粒度权限体系、LiveTV / DLNA / Sync、WebSocket、插件。
这些功能会显著增加复杂度，与「个人轻量点播」的定位冲突；架构上保留了后续按需扩展的空间。

## 功能范围

- 启动时扫描媒体目录并建立内存索引；可通过管理接口手动重扫，并记录扫描任务历史。
- 按 `SxxExx`、发行年份和常见画质标签解析文件名，自动生成标题、季集号与年份。
- 自动识别同目录 `poster.jpg/png/webp` 或同名封面图。
- 原文件直连播放，支持 HTTP `Range` 字节范围请求（206 / 416），浏览器可拖动进度。
- 账号认证，支持 BZMedia 登录流程与 `X-Emby-Token` / `api_key` 令牌传递（兼容 Emby 客户端）；支持本地账号增删改，并按账号分配可见媒体库，隔离媒体浏览、扫描历史与播放记录。
- 播放状态上报在返回 204 的同时持久化，管理端仅查询当前账号的播放记录，可按条目与动作筛选。
- 内置中文 Web 观影界面：空媒体库空态、媒体库筛选、搜索、重新扫描、观看记录查询、卡片列表与 HTML5 播放；支持素宣 / 星图 / 夜卷三套外观。
- 独立管理端 `/admin`：左侧栏控制台布局（在线状态、版本、运行时长、CPU/内存/磁盘占用、可见媒体库/电影/剧集/账号统计、最近播放与活跃状况）、媒体库目录增删改（含只读服务器目录浏览）、扫描任务历史、播放记录查询、用户增删改；支持素宣 / 星图 / 夜卷三套外观。

## 目录结构

```text
BZMedia/
├── Cargo.toml                 # Rust 依赖与包信息
├── config.example.toml        # 配置模板（复制为 config.toml 后修改）
├── src/
│   ├── main.rs                # 启动、扫描、监听与优雅退出
│   ├── config.rs              # 配置加载与默认值
│   ├── error.rs               # 统一错误响应
│   ├── id.rs                  # 稳定 GUID 生成
│   ├── state.rs               # 媒体库配置、扫描历史、播放记录与本地账号持久化
│   ├── media/
│   │   ├── mod.rs             # 内存索引、扫描与查询
│   │   ├── model.rs           # 内部媒体数据结构
│   │   └── naming.rs          # 文件名解析
│   └── server/
│       ├── mod.rs             # 路由装配与应用状态
│       ├── auth.rs            # 令牌提取与认证提取器
│       ├── stream.rs          # 文件直连、Range 解析与 MIME 映射
│       ├── ui.rs              # 观影与管理端静态产物托管
│       └── emby/              # BZMedia API 兼容层
│           ├── mod.rs         # 路由表
│           ├── dto.rs         # API JSON 字段映射
│           ├── system.rs      # 系统信息、重扫、扫描历史与播放记录查询
│           ├── admin.rs       # 管理仪表盘与只读目录浏览
│           └── libraries.rs   # 媒体库目录增删改与持久化
│           ├── users.rs       # 用户与登录、增删改
│           ├── library.rs     # 媒体库与视图
│           ├── items.rs       # 媒体条目与分页查询
│           ├── images.rs      # 封面图片
│           ├── videos.rs      # 视频流
│           └── sessions.rs    # 播放会话上报与持久化
├── web/                       # Vue 3 + Vite 观影前端
│   ├── index.html
│   ├── vite.config.js
│   └── src/{main.js,theme.js,App.vue,api.js,design/,components/}
├── admin/                     # Vue 3 + TS + Vite + Naive UI 管理端
│   ├── index.html / package.json / vite.config.ts / tsconfig.json
│   └── src/{main.ts,App.vue,api.ts,theme.ts,styles/,components/DirectoryPicker.vue,views/}
├── brand/                     # 「BZMedia」Logo 主文件、变体与 Web 图标
├── design/ / design-b/ / design-c/  # 界面视觉设计稿（星图 / 夜卷 / 素宣）
├── .gitignore
└── LICENSE
```

## 快速开始

要求：Rust 1.85+，Node.js 18+（构建前端时使用）。

```bash
# 1. 准备配置
cp config.example.toml config.toml
# 全新启动默认 0 个媒体库；在管理端「媒体库管理」中填写本地目录并保存
# （如需兼容旧配置，可在 config.toml 中填写 [[libraries]] 作为首次初始化种子）

# 2. 构建 Web 前端（产物输出到 web/dist）
cd web && npm install && npm run build && cd ..

# 3. 构建管理端（产物输出到 admin/dist）
cd admin && npm install && npm run build && cd ..

# 4. 构建并启动后端
cargo build --release
./target/release/bzmedia
```

打开 `http://127.0.0.1:8080` 使用观影界面，打开 `http://127.0.0.1:8080/admin` 使用管理界面；
BZMedia API 挂载在 `http://127.0.0.1:8080/emby`（同时兼容无前缀路径）。

开发时可在 `web/` 执行 `npm run dev`、在 `admin/` 执行 `npm run dev`，Vite 会将 `/emby` 与 `/health` 代理到 `127.0.0.1:8080`。

## 配置说明

配置加载优先级：`--config <PATH>` > 环境变量 `BZMEDIA_CONFIG` > `./config.toml`。

| 段落 | 字段 | 说明 | 默认值 |
| --- | --- | --- | --- |
| `[server]` | `host` / `port` | 监听地址与端口 | `127.0.0.1` / `8080` |
| `[server]` | `web_dir` | 观影前端静态产物目录 | `web/dist` |
| `[server]` | `admin_dir` | 管理端静态产物目录 | `admin/dist` |
| `[server]` | `data_dir` | 媒体库配置、扫描历史、播放记录与账号持久化目录 | `data` |
| `[server]` | `max_scan_history` | 每个账号最多保留的扫描任务历史条数（1–10000） | `200` |
| `[server]` | `max_playback_history` | 每个账号最多保留的播放记录条数（1–10000） | `1000` |
| `[auth]` | `username` / `password` | 初始管理员凭据；密码为空表示仅凭用户名登录 | `admin` / 空 |
| `[auth]` | `api_key` | 可选静态 API Key；留空时只接受登录下发的 AccessToken | 空 |
| `[[libraries]]` | `name` / `kind` / `path` | 可选，旧配置兼容/首次初始化种子；库名称、类型（`movie` 或 `tv`）、目录路径 | 默认 0 个库 |
| `[scan]` | `extensions` | 允许扫描的视频扩展名 | `mp4/mkv/webm/avi/mov/m4v/ts` |

在局域网使用时，请将 `host` 改为 `0.0.0.0` 并设置非空 `password` 或 `api_key`。
本服务面向可信家庭网络，不提供 TLS；账号间媒体库与历史记录相互隔离，但不提供角色体系，不建议直接暴露到公网。
全新安装默认创建 0 个媒体库，不自动挂载示例目录或测试媒体。管理员在管理端「媒体库管理」新增本地目录后，服务端立即重建索引并同步；编辑或删除目录时同样同步索引与账号授权。媒体库配置持久化于 `data/libraries.json`，重启后保持一致。支持电影、剧集、混合与家庭视频四类内容，每个库可绑定多个本地根路径；旧配置中的单路径 `path` 会自动迁移为 `paths` 数组。管理仪表盘同时展示 CPU、内存与磁盘占用（Linux 读取 `/proc`，Windows 调用系统自带 PowerShell，零新增依赖）。`config.toml` 中的 `[[libraries]]` 仅在首次无 `libraries.json` 时作为迁移种子。首次启动的 `[auth]` 管理员拥有全部媒体库；之后在管理端为每个账号分配可见库。静态 `api_key` 视为首个启用管理员的访问凭据。

## BZMedia API 兼容范围

以下为核心子集，字段采用 PascalCase 命名；路径同时支持 `/emby` 前缀与无前缀，兼容常见 Emby 客户端。
带「BZMedia 扩展」标记的接口是为管理端补充的能力，不冲突标准路由。

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/System/Info/Public`、`/System/Info` | 服务器信息 |
| GET | `/Users/Public`、`/Users`、`/Users/{UserId}` | 用户信息 |
| POST | `/Users/AuthenticateByName` | 登录，返回 `AccessToken` |
| POST | `/Users`、PUT / DELETE `/Users/{UserId}` | BZMedia 扩展：本地账号增删改 |
| POST | `/Sessions/Logout` | 退出登录（204） |
| GET | `/Library/MediaFolders`、`/Library/VirtualFolders/Query`、`/Users/{UserId}/Views` | 媒体库列表 |
| GET | `/Items`、`/Users/{UserId}/Items` | 条目分页查询，支持 `ParentId`、`SearchTerm`、`IncludeItemTypes`、`StartIndex`、`Limit` |
| GET | `/Items/{Id}`、`/Users/{UserId}/Items/{Id}` | 单个条目详情 |
| GET | `/Items/{Id}/Images/{ImageType}` | 封面图（支持 Primary / Backdrop / Thumb） |
| GET | `/Videos/{Id}/stream`、`/Videos/{Id}/stream.{Container}`、`/Items/{Id}/Download` | 原文件直连与 Range 播放 |
| POST | `/Sessions/Playing`、`/Sessions/Playing/Progress`、`/Sessions/Playing/Stopped` | 播放状态上报（204，同时持久化记录） |
| POST | `/System/Scan` | BZMedia 扩展：重建内存索引并记录任务历史 |
| GET / POST | `/Library/Libraries` | BZMedia 扩展：查询/新增媒体库目录（多类型、多根路径 `paths`，仅管理员可写） |
| PUT / DELETE | `/Library/Libraries/{Id}` | BZMedia 扩展：编辑/删除媒体库目录，索引与账号授权同步更新 |
| GET | `/System/Dashboard` | BZMedia 扩展：管理员仪表盘统计、资源占用（CPU/内存/磁盘）、最近播放与活跃状况 |
| GET | `/System/DirectoryBrowse` | BZMedia 扩展：只读列举服务器子目录（仅管理员，`?path=` 可省略） |
| GET | `/System/Scans` | BZMedia 扩展：查询当前账号的扫描任务历史（上限由 `max_scan_history` 配置） |
| GET | `/System/PlaybackHistory` | BZMedia 扩展：查询当前账号的播放记录，支持 `ItemId` / `Action` / `StartIndex` / `Limit`（上限由 `max_playback_history` 配置） |
| GET | `/health` | BZMedia 健康检查 |

认证流程兼容 Emby 客户端：先 `GET /Users/Public` 获取用户名，
随后携带 `Authorization: Emby Client="...", Device="...", DeviceId="...", Version="..."`
调用 `POST /Users/AuthenticateByName`（JSON 字段 `Username` 与 `Pw`），
后续请求通过 `X-Emby-Token` 或 `?api_key=` 传递令牌。
浏览器中的 `<video>` / `<img>` 标签无法附加自定义请求头，因此使用同样支持的 `api_key` 查询参数。

所有 ID 均为基于稳定哈希生成的 GUID，重启后保持不变；JSON 响应不暴露宿主机文件路径。
扫描不跟随符号链接，避免目录循环；只接受由索引映射出的路径，不接收用户传入的文件路径。媒体库 `kind` 支持 `movie` / `tv` / `mixed` / `homevideo`，`paths` 为根目录数组（同时保留 `path` 兼容字段）；`mixed` 与 `tv` 均按 SxxExx 解析剧集条目。
管理端仪表盘与目录浏览仅管理员可调用，返回 403 给普通用户；目录浏览不跟随符号链接、不暴露文件列表以外的宿主信息。
管理端状态持久化于 `data/state.json`（原子替换），重启后保留扫描历史、播放记录与账号列表；媒体库目录持久化于 `data/libraries.json`，同样使用原子写入。
账号的 `LibraryIds` 决定其可见/可操作媒体库：视图、条目、封面、视频流、扫描与播放上报均按当前令牌对应账号校验，跨账号路径或越权库 ID 返回 403；媒体库目录增删改仅管理员可用，普通用户访问返回 403。管理员新增用户时只能分配自己可见的媒体库；扫描任务历史与播放记录仅返回当前账号的数据。

## Web 前端选型

- 观影前端 `web/`：**Vue 3 + Vite**（无组件库、无路由库、无状态管理库）。`src/design/` 原样复用 `design-c` 的全局 CSS 与各屏内联样式，Vue 组件沿用设计稿 DOM 结构，仅注入真实数据、登录态与交互；沿用素宣 / 星图 / 夜卷三套外观与切换口径（localStorage 键 `bzmedia-theme`），由后端直接托管。
- 管理界面 `admin/`：**Vue 3 + TypeScript + Vite + Naive UI**。表格、表单、弹窗与分页由组件库承担，页面布局与素宣 / 星图 / 夜卷三套外观沿用 `design-c` 设计令牌与切换口径（localStorage 键 `bzmedia-theme`）。
- 两端统一通过 `/emby` 调用后端，不维护第二套业务接口。

## 品牌与视觉资产

「BZMedia」主图标采用方案 A「云尾播放」，以白泽瑞兽云尾负形收成播放方向，兼顾东方神兽意象与轻盈现代感。
`brand/` 提供主图标、横版文字标、小尺寸简化图标、单色/反白变体与 Web 图标（Favicon / Apple Touch / PWA）；
`brand/BRAND.md` 记录配色与使用规范。设计稿用 `currentColor` 跟随主题，主色玉青 `#1D6A62`、深色深墨玉 `#0B1220`、点缀淡金 `#C9A66B`。

## 文件命名与封面

电影示例：`The.Matrix.1999.1080p.BluRay.x264.mkv` → 标题 `The Matrix`，年份 `1999`。
剧集示例：`Breaking.Bad.S01E02.720p.WEB-DL.mp4` → 标题 `S01E02`，剧名 `Breaking Bad`，S1E2。
解析规则位于 `src/media/naming.rs`，不依赖正则库；若标题为空则回退到上级目录名。
将 `poster.jpg` / `poster.png` / `poster.webp` 或 `<视频文件名>.jpg` 放在视频同目录即可显示封面。

## 测试与检查

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo build --release
cd web && npm run build
cd ../admin && npm run build
```

## 许可证

MIT，详见 [LICENSE](LICENSE)。