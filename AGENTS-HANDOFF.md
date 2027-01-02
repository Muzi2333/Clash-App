# Agent Handoff — Clash App / Core

Updated: 2027-01-01 21:00 +08:00
工作区总览见 `../AGENTS-HANDOFF.md`（目录地图、发布流程、环境与清理记录）。

## Workspace

- App repository：`C:/Users/17604/WorkBuddy/Clash/Clash-App`（`Muzixy/Clash-App`，branch `main`，本地顶 `1d12395`，领先 origin 3 个提交）
- Core repository：`C:/Users/17604/WorkBuddy/Clash/Clash-Core`（`Muzixy/Clash-Core`，branch `main`，本地顶 `4fc6e47`）
- 当前两仓都有未提交改动（App 24 项含未跟踪，Core 22 项含未跟踪），**本轮不提交、不推送、不发布**。
- 发布基线：**App `v0.1.9` / Core `v0.1.9` 同号**；本地 `VERSION` 均为 `0.1.9`，未因 Android 开发改动升版。
- 文档同步基线：`Clash-App/docs` 与 `Clash-Next/`、`Clash-Core/docs/` 的 `00/04/05/09` 已对齐；`09` 当前状态见 §6.1。

## 当前主任务：P2 Android（进行中，未关门）

### 已完成（本地工作树 + 已提交历史）

1. **Core Android 嵌入**
   - `Clash-Core/platform/android`：SPI（capabilities 对齐 `01` §5.3 / `spi.go`；`filesDir/etc|var|run`；嵌入 Process；Proxy 不支持；Tun fd 注入）。
   - `Clash-Core/mobile`：gomobile 入口（`StartWeb`/`StopWeb`、VpnFd、SocketProtector、路径/能力 JSON）；进程内 `internal/helper.Server` + `privileged.Client.Handler` 内存传输，不监听 helper socket。
   - `platform/android/kernel.go`：以库形态运行 Mihomo，消费 `VpnService` fd，`SocketProtector` → Kotlin `VpnService.protect()`；gvisor 栈；`AutoRoute=false`、`AutoRedirect=false`、`AutoDetectInterface=false`；配置应用走 deferred-restart + 壳重启 VPN；GEO 资产预下载与 mmdb 校验；`config/effective` 在嵌入模式读取 `filesDir/etc/config.yaml`。
   - 已知排障：上游 mihomo v1.19.36 `sing_tun.New` 失败路径 nil Close 会吞真实错误，本地 fork + go.mod replace 的定位方法记录在 `Clash-Core/platform/android/patches/README.md`。
2. **App Android 壳**
   - `platforms/android`：Kotlin + 系统 WebView + `ClashVpnService` + `ClashForegroundService` + `MainActivity`（WebView、`ClashAndroid` Bridge、外链 `ACTION_VIEW`、深链、SAF picker）+ `ClashCoreController` + `ClashApplication`。
   - 共享 SPA 由 Gradle `syncWebAssets` 同步进 `assets/public`，首启解压到 `filesDir/public`。
   - 调试连接入口：设置 `--ez auto-connect true` 或界面连接；App 自身流量 `addDisallowedApplication(packageName)` 排除，避免自流量回环。
3. **已验证的链路**
   - 模拟器 `Pixel_6_Pro_API_36` 与真机 **小米 23113RKC6C / Android 17**：连接 VPN → `tun0(fd)` gvisor → 应用默认订阅（10s）→ 重启加载 33 节点 → 代理访问返回 204（经 🇺🇸美国08）→ 强制停止后网络恢复 0.8s。
   - AAR 109,283,165 B（2027-01-01 21:12 重建，包含 Core `status.go` 的 `h.kernel != nil` 嵌入式状态/启动配置修复）；最新 Debug APK `app-debug.apk` 409,005,985 B（2027-01-01 21:12 构建；早期版本曾为 97 MB / 329 MB / 390 MiB）。
   - vivo V2245A 复验：未连 VPN 时仪表盘正确提示「VPN 未连接，请先启动 VPN」；连接后 `tun0`、`/api/status` 正常，`/api/config/effective` 返回 `200 /data/user/0/com.muzixy.clash/files/etc/config.yaml (managed, 457169 B)`，配置页显示当前生效配置内容。
4. **SAF 导入（2027-01-01 晚 vivo V2245A 真机复验通过）**
   - `MainActivity.openConfigDocumentPicker()`：`ACTION_OPEN_DOCUMENT` + `CATEGORY_OPENABLE`，后台线程读取 `content://`，限制 12 MiB；结果经 `clash-config-file-selected` 事件与 `consumeConfigImportResult()` 交给前端。
   - 修复 1：原生侧保留 `pendingConfigImportResult`（事件已派发也不立即清空）；`ui/src/services/android-vpn.ts` 在打开 picker 后每 250 ms 轮询 `consumeConfigImportResult()`，配合事件主通道与 120 s 超时；`ProfilesPage.vue` 包装为 `File` 复用 `/api/profiles/import`。
   - 修复 2（真机复验发现的阻塞）：从 DocumentsUI 返回触发 `MainActivity.onWindowFocusChanged(true)` → `publishCurrentVpnState()` 派发 `clash-vpn-state-changed` → `App.vue` 500ms 后 `refreshActivePage()` 因 `ProfilesPage` 未暴露 `refreshPage` 而执行 `refreshKey += 1`，页面组件被销毁重建，导入弹窗关闭、已选文件丢失。修复：`lastPublishedVpnState` 状态去重；`ProfilesPage`/`ProxiesPage` 新增 `defineExpose({ refreshPage })`；`importFile` 成功后重置 `selectedFile`/`fileName`。
   - 真机复验（全部通过）：选文件回传（弹窗保持，显示 `saf-smoke.yaml` / `115 B`，名称 `saf-smoke`）、导入成功（列表新增 `saf-smoke`、toast「已导入」）、取消选择（弹窗保持、无报错）、13 MiB 文件被拒（「配置文件超过 12 MiB 限制」、弹窗保持）。复验时 VPN 保持连接，测试配置与设备测试文件已清理；细节见 `../Clash-Next/spikes/S-A1.md` §2.7。

### 阻塞 / 未完成

- ~~vivo V2245A 安装挂起 / SAF 未复验~~ → **已解决（2027-01-01 晚）**：可靠安装方式为 `adb push <apk> /data/local/tmp/app-debug.apk` + `adb shell pm install -r /data/local/tmp/app-debug.apk`（`adb install -r` 与 `--no-streaming` 均可能挂起）；SAF 全链路真机通过。
- **A-U1 主体与细项已实现，IME 复验待收尾**：已落地 `< 768px` 断点、`viewport-fit=cover` + 安全区 token、底部菜单栏 6 入口（5 高频 +「更多」按钮开底部抽屉，顶栏「更多」已移除）、44px 触达与 16px 输入；原生 VPN 按钮配色 2027-01-02 调整为主题面板背景 `#232425`（描边 `#383A3D`、12dp 圆角）+ 状态文字色（连接绿 `#43D17B`、断开橙 `#FFBF5B`），按下/悬停 `#2F3033`（旧状态背景色方案已废弃）。Dashboard 标题栏 2027-01-02 定型：主行与节点摘要 `flex:1 1 0%; width:0`、标题↔摘要↔刷新各 10px、刷新槽 44px、芯片/名称自适应；样式快照备份 `.tmp/titlebar-backup-202701021230/`（备注「目前阶段最满意的样式-202701021230」）。360×640 与 390×844 两档九页 CDP 审计 `hOverflow=0`、`smallInput=0`。`BaseModal` 已改移动端贴底全宽抽屉、92dvh 上限、安全区与内部滚动，聚焦输入时滚动最近可滚动容器并监听 VisualViewport；确认弹窗已覆盖关闭全部连接、删除配置、Core 重启、清理不确定更新记录；Android 仪表盘隐藏独立 TUN 开关（VpnService 作为 TUN 生命周期入口）。此前真机抽屉显示与 VPN 连接正常。23:09 定位并修复根滚动冲突（`.main` 超屏 + body/#app overflow hidden 使 `.content` 无滚动范围），并将标题栏改为主标题行 + 可横滑工具行；前端检查全绿。最终 APK 409,011,516 B（23:39）已在 vivo 安装启动；360px 真机基础复验通过：Dashboard/代理/订阅实际手势滚动生效，配置/规则/连接表格/日志专用滚动容器正常，标题工具按钮均在屏幕边界内。390×844、IME 与危险确认仍待复测；中文输入法/外链/徽标逐项验收与视觉基线仍待补。
- **A-U2 新增功能**：APK 下载/进度/签名校验/安装、`useApkUpdate`、Android 平台设置、更新通道泛化未完成；SAF 已完成桥接并真机复验通过。
- **A-R1 发布**：无签名 APK/AAB、Android Release CI（`.github/workflows/release.yml` 的 Android 仍为占位）、Release Catalog `.apk/.aab` 归类、SHA256SUMS 与用户全量验收未完成。
- **稳定性**：前台服务通知/锁屏存活 ≥30 分钟、通知/电池优化/VPN 权限拒绝引导、厂商 ROM 矩阵与崩溃日志脱敏未验证。
- **S-A1 归档**：A/B 内存/冷启动/稳定性指标与正式书面结论、节点延迟显示记录、撤销 VPN/卸载恢复验收待补（详见 `../Clash-Next/spikes/S-A1.md` §4）。

## 其他遗留（非本轮阻塞）

- Windows：覆盖安装桌面额外文件尚未定位复现；更高版本端到端自动更新未实测；已停用托管默认订阅的手工 update/activate/apply 语义待决定；Authenticode 签名未配置（updater 签名已配且 Release 有 `.exe.sig`/`latest.json`）。
- 未跟踪磁盘残留（**不要提交**）：`build/SHA256SUMS.txt`、`build/core-lock-update/`、`build/release-check/`。
- 旧文档/知识库中 `Muzi2333/*` 链接为迁移前地址，canonical 为 `Muzixy/Clash-App` 与 `Muzixy/Clash-Core`；本轮已更新 README、handoff 与三份 00/04/05/09 中的相关链接。

## 本机构建与验证

- UI 检查：`npm --prefix "C:/Users/17604/WorkBuddy/Clash/Clash-App/ui" run check`（本轮通过：i18n 2393 条、vue-tsc、stylelint/colors、49 个测试文件 / 305 项测试、Vite build；仅 >500 kB chunk warning）。
- Android 构建：JDK 21（`C:/Users/17604/.jdks/jbr-21.0.13.1`）+ Gradle 8.13（`~/.gradle/wrapper/dists/gradle-8.13-bin/.../gradle-8.13/bin/gradle.bat`）+ Android SDK/NDK（27.2.12479018）；`assembleDebug` 于 2027-01-01 21:12 产出 `app-debug.apk`（409,005,985 B）。AAR 构建命令见 `../Clash-Next/spikes/S-A1.md` §2.1/§3；本机 `gomobile.exe` 在 `C:/Users/17604/go/bin`（`GOPATH=C:/Users/17604/go`），PATH 用 `/c/...` 并含 `$JAVA_HOME/bin`，**GOCACHE 用默认 `%LOCALAPPDATA%\go-build`**（`toolchain-gocache` 存在 `Access is denied` 缓存项）；改 Core Go 代码后必须重建 AAR 再重建 APK。
- 设备：`adb devices` 可见 `10ACCL1LLZ000YN`（vivo V2245A / Android 15）；`/sdcard/Download/saf-smoke.yaml` 与 `saf-oversize.yaml` 在复验后已清理（需要复测时可重新 push）。
- 本机 Go 工具链与测试隔离约定见 `../AGENTS-HANDOFF.md`。
- 本轮（2027-01-01 晚）实际修改了代码：`Clash-App/platforms/android/app/src/main/java/com/muzixy/clash/MainActivity.kt`（VPN 状态去重）、`Clash-App/ui/src/pages/ProfilesPage.vue`（`refreshPage`、导入后重置）、`Clash-App/ui/src/pages/ProxiesPage.vue`（`refreshPage`）；并重建了 `ui/dist` 与 Debug APK。此前的文档同步只动 Markdown。

## 下一步（按优先级）

1. ~~解决 vivo V2245A 的 `adb install` 挂起并复验 SAF~~ → 已完成（2027-01-01 晚，用 `adb push` + `pm install -r` 安装；SAF 4 项通过，见 §4）。
2. 完成 9 页移动端 UI 与底部导航/安全区/设置二级页；在真机做 360×640、390×844 回归并补视觉基线。
3. 实现 Android 应用内更新（下载/进度/SHA256/签名校验/FileProvider 安装）与 Android Release CI + 签名 APK/AAB；将 Android 纳入 Release 资产与 `release_catalog.go`（`.aab` 归类）。
4. 保活 30 分钟与跨 ROM/权限拒绝矩阵；补齐 S-A1 A/B 指标报告与撤销授权/卸载清理验证。
5. 全部通过后按 `05` §2 门控启动 P3 FnOS。

## fnOS MCP / CLI state

- `fnos-cli` 曾验证 `app --help`/`system info`；app-center 需保存会话，尚未执行任何 fnOS 应用操作。P3 前再确认授权状态。
- **小米复验通过（2027-01-02 14:03）**：标题栏最终定版与 VPN 按钮新配色在小米 23113RKC6C 上复验成功。
- **签名与 Release CI（2027-01-02 15:02）**：release 密钥库 `C:\Users\17604\android-keys\clash-app.jks`（alias `clash-app`，CN=Muzi, O=Muzi, C=CN）；本地签名 APK 已验证（pksigner verify 证书一致）；GitHub Secrets 4 条已配。elease.yml 签名改由 CI 写入 ~/.gradle/gradle.properties 注入 signingConfigs，并加 --no-daemon + SDK aapt2 覆盖；uild.gradle.kts 支持 clash.release.*/CLASH_RELEASE_* 属性（未配置时 unsigned，Debug 不受影响）。签名 release 包与 Debug 包签名不同，安装需先卸载 Debug（清数据）。