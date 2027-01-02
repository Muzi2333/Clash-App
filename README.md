# Clash-App

**Clash 多平台客户端外壳** —— 以 [Clash-Core](https://github.com/Muzixy/Clash-Core) 为唯一业务核心，为各平台做「系统能力对接 + 打包发布」的特化层；所有平台共用同一份 Vue 3 SPA 界面，保证 UI 与交互完全一致。

> 状态：**P1 Windows 已交付，P2 Android 开发中**。共享 SPA 在 `ui/` 并改为 capability 驱动；Windows 壳在 `platforms/windows`（sidecar 为 `clash-core` 双角色），Windows Release 可产出 NSIS 安装包 `Clash-Setup-<ver>-win-x64.exe`；Android 壳在 `platforms/android`，嵌入式 Core 与 VPN 基础链路已验证，但 SAF 复验、9 页移动适配、应用内更新与 Android Release CI 尚未完成。本仓库包含设计文档、`ui/`、`platforms/windows/`、`platforms/android/`、`build/`、`VERSION`、`CHANGELOG.md` 与许可证；其余平台按 `docs/05` 门控顺序推进。
>
> **免责声明**：本项目是独立开源项目，与 Clash 原作者（Dreamacro）及 MetaCubeX 官方无关；上游致谢见文末。

## 定位

| 项目 | 职责 |
|---|---|
| [Clash-Core](https://github.com/Muzixy/Clash-Core) | 无 UI 能力平台：业务内核 + 平台 SPI + 特权 Helper + `/api/v1` 接口 |
| **Clash-App**（本仓库） | 多平台外壳：统一 UI、系统对接、打包发布（Windows / Linux / fnOS / Android / macOS / iOS） |

## 平台现状

| 平台 | 壳技术 | 交付顺序 | 状态 |
|---|---|---|---|
| Windows | Tauri（WebView2，常驻） | **P1（已交付）** | **W5 A1 已收编**：`platforms/windows/src-tauri` 拉起 `clash-core serve --role=web\|helper`，托盘/深链/自启/单实例/更新已接通 |
| Android | Kotlin + 系统 WebView + VpnService + 进程内 Mihomo | P2 | **实现进行中**：真机 VPN/代理与断开恢复已验证；SAF 配置导入回传待复验，9 页移动适配、签名更新与 Release CI 未完成 |
| fnOS | FPK 包 + Web 服务 | P3 | 已在 `Clash-for-fnos` 验证（生命周期、旁路由、应用中心更新） |
| Linux | GTK4 + WebKitGTK | P4 | 规划 |
| macOS | Swift + WKWebView + NE | 暂缓 | 规划 |
| iOS | Swift + WKWebView + NE 扩展 | 暂缓 | 规划（库模式，受扩展内存限制） |

> 交付顺序为强制门控：一个平台经用户实地测验通过后，才启动下一个平台（见 `docs/05-实施计划与里程碑.md` §2）。

## 设计文档

| 文档 | 内容 |
|---|---|
| [docs/00-总览与路线图.md](docs/00-总览与路线图.md) | 两个项目的关系、现有三仓库源码去向、五条设计原则、Phase 0–7 路线图 |
| [docs/01-Clash-Core-设计文档.md](docs/01-Clash-Core-设计文档.md) | 核心平台设计（Clash-Core 仓库同名文档） |
| [docs/02-Clash-App-设计文档.md](docs/02-Clash-App-设计文档.md) | 多平台外壳与平台特化设计：共享 SPA、各端壳、职责边界、打包 |
| [docs/03-UI统一样式保障方案.md](docs/03-UI统一样式保障方案.md) | 所有平台统一样式的四道闸门：唯一 UI 源、引擎统一、样式契约、双引擎视觉回归 |
| [docs/04-命名与构建发布规范.md](docs/04-命名与构建发布规范.md) | 仓库形态（双仓 + 平台分目录：`platforms/<os>/`）、品牌显示名、纯 CI 构建、Actions 骨架 |
| [docs/05-实施计划与里程碑.md](docs/05-实施计划与里程碑.md) | 平台交付顺序与门控、每平台 DoD 与用户测验清单、P1 Windows WBS（W1–W7） |
| [docs/09-Android平台适配规划.md](docs/09-Android平台适配规划.md) | Android Core/VpnService、SAF、9 页移动适配、更新发布与验收清单 |

## 目录结构

```
ui/                        共享 SPA 唯一 UI 源（Vue 3 + TypeScript + Vite，含 305 项单测与视觉基线）
  src/services/runtime.ts  唯一平台适配层：capabilities 驱动 + 文案适配
  src/locales/             中英词表（zh 值等于键；npm run i18n:check 校验）
  scripts/                 检查脚本（Node 版本、i18n 键集与源码覆盖、硬编码色基线）
build/build-windows.sh      Windows 壳构建：UI → 资源暂存 → clash-core sidecar → Tauri NSIS
build/bump-core.sh          生成 build/core.lock（从 Clash-Core Release 读 SHA256SUMS + tag commit）
build/core.lock             锁定的 Clash-Core 版本、commit 与五平台产物 sha256
VERSION                     App 独立版本（SemVer，如 0.1.0-dev）
platforms/windows/src-tauri/  Tauri 2 Rust 壳（sidecar 拉起 clash-core web/helper，托盘/深链/自启）
platforms/android/             Kotlin + WebView + VpnService 壳（进程内 Core/Mihomo；发布链路待完成）
platforms/windows/resources/  内核资产（bundled-core.json + wintun.dll；mihomo zip 按校验下载）
docs/                       设计文档 00–05、09（与 Clash-Core、Clash-Next 同步）
CHANGELOG.md                更新日志（ChangelogModal 内嵌展示）
```

## 构建与发布

- 本地验证编译：`bash build/build-windows.sh`（需 Node/Rust；默认 `cargo build` 只验编译）。
- 本地出安装包：`TAURI_BUILD=1 TAURI_CLI="npx --yes @tauri-apps/cli@2" TAURI_BUILD_ARGS="--bundles nsis" bash build/build-windows.sh`（需 Go 或用 `CORE_BIN` 指定现成 `clash-core.exe`）。
- 发布（CI）：先 `bash build/bump-core.sh <core-tag>` 生成并提交 `build/core.lock`，再打 App tag `v<ver>`（或 `gh workflow run release.yml -f version=<ver>`）触发 `.github/workflows/release.yml`；Windows job 按 `core.lock` 下载并校验 Core 产物 → 构建 UI/资源 → Tauri NSIS → 产出 `Clash-Setup-<ver>-win-x64.exe` + `.sha256` + `SHA256SUMS.txt` 挂到 Release（版本含 `-` 自动标 prerelease）。
- Android 本地调试（未入 Release CI）：准备 JDK 21、Gradle 8.13、Android SDK/NDK，按 Clash-Core 仓库 README 的 gomobile 命令生成 `platforms/android/app/libs/clash-core.aar`，再在 `platforms/android` 执行 `gradle assembleDebug`，产物为 `app/build/outputs/apk/debug/app-debug.apk`。

前端检查：`cd ui && npm run check`（i18n:check + vue-tsc + vitest + vite build）；契约门禁由 `.github/workflows/ci.yml` 的 `contracts` 任务执行（禁止平台条件分支 / 平台显示名硬编码 / 平台 CSS 选择器）。

## 核心约束

- **唯一 UI 源**：`ui/` 是全部平台界面的唯一来源，壳层禁止写平台 CSS、禁止覆盖样式。
- **能力驱动**：前端只读 `/api/v1/runtime` 的 `capabilities` 决定功能显隐，不写 `if (isAndroid)` 一类平台分支。
- **壳只做三件事**：拉起 Core、注入系统能力、打包签名分发。业务逻辑一律回到 Core。
- **显示名统一 `Clash`**：系统显示名/品牌名在所有平台一致；平台差异只出现在包 ID、进程名、产物文件名（见 `04` 文档 §2）。测试版/商店版用 `Clash Dev` / `Clash Beta` 后缀。
- **`core.lock` 锁版本**：壳按锁定的 Core 版本构建，避免 UI 与核心契约漂移。
- **发布状态按平台区分**：Windows Release CI 已实装；Android Debug APK 可本机构建，但 Android Release CI、签名 APK/AAB 与应用内更新安装流程尚未完成。

## 许可证

[GPL-3.0](LICENSE)。Mihomo 内核与其他第三方组件遵循各自许可证。

## 致谢

- [MetaCubeX/mihomo](https://github.com/MetaCubeX/mihomo) — Mihomo Core
- [chenpingonline/Clash-Manager](https://github.com/chenpingonline/Clash-Manager) — 公共 Vue / Go 实现与设计基础
- [chenpingonline/Clash-for-fnos](https://github.com/chenpingonline/Clash-for-fnos) — fnOS 宿主集成
