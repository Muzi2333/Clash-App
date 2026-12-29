use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use tauri_plugin_shell::process::{CommandChild, CommandEvent};
use tauri_plugin_shell::ShellExt;

pub const HELPER_ADDR: &str = "127.0.0.1:17891";
pub const WEB_ADDR: &str = "127.0.0.1:17890";

/// 单二进制双角色（`clash-core serve --role=web|helper`）共用的本地访问口令，
/// 启动时生成一次并注入两个子进程；托盘直连 helper 时也带同一 token。
static HELPER_TOKEN: OnceLock<String> = OnceLock::new();

pub fn helper_token() -> &'static str {
    HELPER_TOKEN.get().map(String::as_str).unwrap_or("")
}

fn random_token() -> String {
    let mut bytes = [0u8; 32];
    if getrandom::fill(&mut bytes).is_err() {
        // 极端兜底：Windows 正常情况下 BCryptGenRandom 不会失败。
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let mixed = nanos ^ ((std::process::id() as u128) << 64);
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = ((mixed >> ((index % 16) * 8)) & 0xff) as u8;
        }
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Handles to both spawned clash-core processes. Kept in Tauri managed state so
/// they live for the whole app lifetime and are terminated on exit.
///
/// 退出清理不能只依赖 `Drop`：Tauri 2 的 `app.exit()` / `run()` 最终走
/// `std::process::exit`，托管状态的析构不会执行，sidecar 会变成孤儿进程
/// （只能在下次启动时由 `stale_cleanup` 事后清理）。因此提供显式
/// `shutdown()`，由托盘退出与 `RunEvent::Exit` 调用，`Drop` 仅作兜底。
pub struct Sidecars {
    pub helper: Option<CommandChild>,
    pub web: Option<CommandChild>,
}

/// 托管状态是 `tauri::State<Sidecars>`（只有共享借用），内部可变性用 Mutex。
pub struct SidecarState(pub Mutex<Sidecars>);

impl Sidecars {
    /// 显式终止两个 sidecar，幂等且可重复调用（`Option::take` 保证只杀一次）。
    pub fn shutdown(&mut self) {
        for (label, child) in [
            ("web", self.web.take()),
            ("helper", self.helper.take()),
        ] {
            if let Some(child) = child {
                let pid = child.pid();
                if let Err(error) = child.kill() {
                    eprintln!("[sidecars] failed to terminate {label} (pid {pid}): {error}");
                } else {
                    eprintln!("[sidecars] terminated {label} (pid {pid})");
                }
            }
        }
    }
}

impl Drop for Sidecars {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// 按托管状态显式清理 sidecar；state 不存在（例如 setup 失败）时忽略。
/// 先停 web 再停 helper：helper 负责优雅停止托管 Mihomo 并释放 wintun。
pub fn shutdown_all(app: &AppHandle) {
    if let Some(state) = app.try_state::<SidecarState>() {
        if let Ok(mut sidecars) = state.0.lock() {
            sidecars.shutdown();
        }
    }
}

/// 数据根目录：与 Clash-Core Windows 平台默认布局对齐（%APPDATA%\Clash）。
fn data_root() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.is_empty() {
            return PathBuf::from(appdata).join("Clash");
        }
    }
    PathBuf::from(".")
}

fn data_dirs() -> (PathBuf, PathBuf, PathBuf) {
    let base = data_root();
    let etc = base.join("etc");
    let var = base.join("var");
    let _ = std::fs::create_dir_all(&etc);
    let _ = std::fs::create_dir_all(&var);
    (etc, var, base)
}

/// 探测 Tauri 在不同构建/安装布局下的资源目录。
///
/// NSIS 安装后资源实际落在 `<install_dir>/_up_/resources/<sub>`，而
/// `app.path().resource_dir()` 在不同版本下可能返回 `<install_dir>`、
/// `<install_dir>/_up_` 或 `<install_dir>/_up_/resources`。以 marker 文件
/// （`index.html` / `bundled-core.json`）为准逐个探测，避免静默落到 404。
fn find_resource_dir(app: &AppHandle, sub: &str, marker: &str) -> Option<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(dir) = app.path().resource_dir() {
        roots.push(dir);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.to_path_buf());
        }
    }
    for root in roots {
        for candidate in [
            root.join(sub),
            root.join("resources").join(sub),
            root.join("_up_").join(sub),
            root.join("_up_").join("resources").join(sub),
        ] {
            if candidate.join(marker).is_file() {
                return Some(candidate);
            }
        }
    }
    // dev: CARGO_MANIFEST_DIR is platforms/windows/src-tauri; resources live beside it.
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("resources")
        .join(sub);
    if dev.join(marker).is_file() {
        return Some(dev);
    }
    None
}

/// Copy the bundled Mihomo core archive + manifest from the app resources into
/// the writable app data dir, where the Go helper's installBundled() looks for
/// them on first launch. Skipped if the manifest is already staged.
fn stage_bundled_core(app: &AppHandle, app_dir: &PathBuf) {
    let target = app_dir.join("core");
    let target_meta = target.join("bundled-core.json");
    if target_meta.is_file() {
        return;
    }
    let Some(source) = find_resource_dir(app, "core", "bundled-core.json") else {
        eprintln!("[sidecars] bundled core resource not found");
        return;
    };
    if std::fs::create_dir_all(&target).is_err() {
        return;
    }
    let mut staged = 0;
    if let Ok(entries) = std::fs::read_dir(&source) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name == "bundled-core.json" || name.starts_with("mihomo-windows-") || name.starts_with("mihomo-linux-") {
                if std::fs::copy(&path, target.join(name.as_ref())).is_ok() {
                    staged += 1;
                }
            }
        }
    }
    eprintln!("[sidecars] staged bundled core: {staged} files from {source:?}");
}

/// Copy the bundled wintun.dll next to the Mihomo executable and into the core
/// directory on every launch. Windows TUN needs wintun.dll beside mihomo.exe
/// for LoadLibrary to resolve it.
fn stage_wintun(app: &AppHandle, app_dir: &PathBuf) {
    let Some(source) = find_resource_dir(app, "core", "bundled-core.json")
        .map(|dir| dir.join("wintun.dll")) else {
        return;
    };
    if !source.is_file() {
        return;
    }
    let targets = [
        app_dir.join("core").join("wintun.dll"),
        app_dir.join("var").join("managed-core").join("wintun.dll"),
    ];
    for target in targets {
        let needs_copy = match (std::fs::metadata(&source), std::fs::metadata(&target)) {
            (Ok(src), Ok(dst)) => src.len() != dst.len(),
            _ => true,
        };
        if !needs_copy {
            continue;
        }
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(error) = std::fs::copy(&source, &target) {
            eprintln!("[sidecars] failed to stage wintun.dll to {target:?}: {error}");
        }
    }
}

/// Clash-Core 环境变量（CORE_*）：配置 / 状态 / 应用资源根目录与 helper 访问口令。
fn env_map(etc: &PathBuf, var: &PathBuf, app_dir: &PathBuf) -> HashMap<String, String> {
    let mut env = HashMap::new();
    env.insert("CORE_CONFIG_DIR".into(), etc.to_string_lossy().into_owned());
    env.insert("CORE_STATE_DIR".into(), var.to_string_lossy().into_owned());
    env.insert("CORE_APP_DIR".into(), app_dir.to_string_lossy().into_owned());
    env.insert("CORE_HELPER_TOKEN".into(), helper_token().to_string());
    env
}

fn resolve_public_dir(app: &AppHandle, app_dir: &PathBuf) -> PathBuf {
    // Clash-Core 的 legacy 网关优先使用 CORE_PUBLIC_DIR 作为静态资源根目录。
    // NSIS 安装后 index.html 位于 <install_dir>/_up_/resources/public，
    // 必须与 dev / 其他 bundle 布局一并探测，否则 WebView 会落到 404 JSON。
    match find_resource_dir(app, "public", "index.html") {
        Some(dir) => dir,
        None => {
            eprintln!("[sidecars] FATAL: UI 静态资源目录未找到（index.html），WebView 将返回 404");
            app_dir.join("public")
        }
    }
}

/// Spawn both `clash-core` roles via the Tauri shell plugin. The sidecar is
/// bundled as `binaries/clash-core-x86_64-pc-windows-msvc.exe` and addressed by
/// its base name; helper and web are two invocations of the same binary.
pub fn spawn_sidecars(app: &AppHandle) -> tauri::Result<Sidecars> {
    let (etc, var, app_dir) = data_dirs();
    stage_bundled_core(app, &app_dir);
    stage_wintun(app, &app_dir);

    let _ = HELPER_TOKEN.set(random_token());
    let base_env = env_map(&etc, &var, &app_dir);

    // --- helper：特权角色，默认监听 127.0.0.1:17891（继承外壳的 UAC 提升令牌）---
    let (helper_rx, helper_child) = app
        .shell()
        .sidecar("clash-core")
        .map_err(|e| std::io::Error::other(e.to_string()))?
        .args(["serve", "--role=helper"])
        .envs(&base_env)
        .spawn()
        .map_err(|e| std::io::Error::other(e.to_string()))?;

    // Drain helper output so the pipe never fills and blocks the process.
    tauri::async_runtime::spawn(async move { drain_events(helper_rx, "helper").await });

    // --- web：非特权角色，回环 TCP 127.0.0.1:17890 ---
    let public_dir = resolve_public_dir(app, &app_dir);
    eprintln!(
        "[sidecars] CORE_PUBLIC_DIR={:?} exists={}",
        public_dir,
        public_dir.join("index.html").is_file()
    );
    let mut web_env = base_env;
    web_env.insert("CORE_PUBLIC_DIR".into(), public_dir.to_string_lossy().into_owned());

    let (web_rx, web_child) = app
        .shell()
        .sidecar("clash-core")
        .map_err(|e| std::io::Error::other(e.to_string()))?
        .args(["serve", "--role=web", "--listen", WEB_ADDR])
        .envs(&web_env)
        .spawn()
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    tauri::async_runtime::spawn(async move { drain_events(web_rx, "web").await });

    // Point the main WebView at the local Go service（W4 起不再注入 ?platform=windows）。
    if let Some(window) = app.get_webview_window("main") {
        if let Ok(url) = url::Url::parse(&format!("http://{WEB_ADDR}/")) {
            let _ = window.navigate(url);
        }
    }

    Ok(Sidecars {
        helper: Some(helper_child),
        web: Some(web_child),
    })
}

async fn drain_events(mut rx: tauri::async_runtime::Receiver<CommandEvent>, label: &str) {
    while let Some(event) = rx.recv().await {
        match event {
            CommandEvent::Stdout(line) => {
                let _ = line;
            }
            CommandEvent::Stderr(line) => {
                let text = String::from_utf8_lossy(&line);
                eprintln!("[clash-core {} stderr] {}", label, text.trim_end());
            }
            CommandEvent::Terminated(payload) => {
                eprintln!("[clash-core {}] exited with code {:?}", label, payload.code);
                break;
            }
            _ => {}
        }
    }
}

/// Block briefly until the local web service accepts connections, so the
/// window is shown only when it can render the real UI.
pub fn wait_for_web() {
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if std::net::TcpStream::connect(WEB_ADDR).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(150));
    }
    eprintln!("[clash-core] web service did not become ready in 15s");
}
