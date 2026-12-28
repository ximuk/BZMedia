# 上游来源与修改说明（FORK-NOTICES）

## 上游来源

- 上游项目：[Qoo-330ml/Lux](https://github.com/Qoo-330ml/Lux)
- 上游提交：`c9092feaab166fb20ee6965538c0fbff123c5593`
- 上游版权：版权所有 © 2026 Lux 项目贡献者及其许可人（完整声明见 [`LICENSE`](LICENSE)）
- 第三方组件声明：[`docs/THIRD-PARTY-NOTICES.md`](docs/THIRD-PARTY-NOTICES.md)

## 许可证与义务

本项目为上游 Lux 的非官方衍生分支，完整源码公开于 [`github.com/ximuk/BZMedia`](https://github.com/ximuk/BZMedia)，全部代码（含本分支自有修改与新增文件）均以 **`LUX-NCSAL 1.0`（Lux 非商业源码公开许可证）** 发布，不更换、不弱化、不拆分规避该许可证。

- 本许可证**不是** OSI 认可的开源许可证；仅限源码审查、安全审计、教育、测试、非商业研究及非商业项目使用，**严禁商业使用**（完整条款见 [`LICENSE`](LICENSE)）。
- 任何使用或再分发本项目代码的项目，均须遵守第 3 条：公开完整源码、以本许可证发布自有代码、保留许可证与版权声明及本修改说明。
- 依据第 5 条，本分支不获得上游商标、品牌名称、产品名称或标识的使用权；已移除上游图形标志与官方入口，且本分支与上游官方无隶属或背书关系。

## 本分支修改清单

1. 将 `logo.svg`、`assets/logo-white.svg`、`assets/logo-black.svg`、`site/assets/logo-white.svg` 替换为中性 `BZ` 文字标，移除上游图形标志。
2. 将默认服务端名称（`src/application/admin_dashboard.rs`、`src/discovery.rs`）由 `Lux Server` 改为 `BZMedia`，浏览器标题（`web/index.html`、`LuxShell.tsx`、`LibraryPage.tsx`）改为 `BZMedia Server - BZMedia`，并同步相应测试断言。
3. 将 Web 与静态站点外显品牌文案、官方 Docker Hub / Telegram / 原生客户端分发入口改为本分支说明或上游来源署名。
4. 将 `compose.yaml`、README 与 `docs/DEPLOYMENT.md` 中的容器镜像指向 `ghcr.io/ximuk/bzmedia:latest`，容器/服务名改为 `bzmedia`，镜像 LABEL 标题改为 `BZMedia`。
5. 将上游 Docker Hub 发布工作流替换为 GitHub Actions 的 GHCR 发布工作流 `.github/workflows/ghcr.yml`，使用内置 `GITHUB_TOKEN` 推送至 `ghcr.io/ximuk/bzmedia`。
6. 不携带上游仓库的 `AGENTS.md` / `CLAUDE.md` 工作区指令文件，避免覆盖所在工作区的协作规则。

## 保留未改部分

为保持与上游功能、协议和测试完全一致（不作功能改动），以下内容按上游原样保留：源码中的内部标识符、Cargo 工作区与二进制名（`luxd`）、`LUX_*` 环境变量、Emby 兼容契约、内部技术文档与测试文案、全部版权与许可声明。上述内容属于技术实现与来源署名，不代表本分支获得上游商标使用权。

## 构建与镜像

- 本地镜像：`docker buildx bake --load --set app.tags=ghcr.io/ximuk/bzmedia:latest app`
- 发布镜像：`ghcr.io/ximuk/bzmedia:latest`（由 `.github/workflows/ghcr.yml` 在推送 `main` 时构建发布）
- 运行方式：`docker compose up -d`（详见 [`README.md`](README.md)）
