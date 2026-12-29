use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;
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
pub struct Sidecars {
    pub helper: Option<CommandChild>,
    pub web: Option<CommandChild>,
}

impl Drop for Sidecars {
    fn drop(&mut self) {
        if let Some(child) = self.helper.take() {
            let _ = child.kill();
        }
        if let Some(child) = self.web.take() {
            let _ = child.kill();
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

/// Copy the bundled Mihomo core archive + manifest from the app resources into
/// the writable app data dir, where the Go helper's installBundled() looks for
/// them on first launch. Skipped if the manifest is already staged.
fn stage_bundled_core(app: &AppHandle, app_dir: &PathBuf) {
    let target = app_dir.join("core");
    let target_meta = target.join("bundled-core.json");
    if target_meta.is_file() {
        return;
    }
    let candidates = [
        // dev: CARGO_MANIFEST_DIR is platforms/windows/src-tauri; resources live beside it.
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("resources")
            .join("core"),
        // bundle layouts
        app.path()
            .resource_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("core"),
        app.path()
            .resource_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("resources")
            .join("core"),
    ];
    let source = candidates.iter().find(|p| p.join("bundled-core.json").is_file());
    let Some(source) = source else { return };
    if std::fs::create_dir_all(&target).is_err() {
        return;
    }
    let mut staged = 0;
    if let Ok(entries) = std::fs::read_dir(source) {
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
    let resource_dir = app
        .path()
        .resource_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    let candidates = [
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("resources")
            .join("core")
            .join("wintun.dll"),
        resource_dir.join("core").join("wintun.dll"),
        resource_dir.join("resources").join("core").join("wintun.dll"),
    ];
    let Some(source) = candidates.iter().find(|p| p.is_file()) else {
        return;
    };
    let targets = [
        app_dir.join("core").join("wintun.dll"),
        app_dir.join("var").join("managed-core").join("wintun.dll"),
    ];
    for target in targets {
        let needs_copy = match (std::fs::metadata(source), std::fs::metadata(&target)) {
            (Ok(src), Ok(dst)) => src.len() != dst.len(),
            _ => true,
        };
        if !needs_copy {
            continue;
        }
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(error) = std::fs::copy(source, &target) {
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

fn resolve_public_dir(app: &AppHandle) -> PathBuf {
    // Clash-Core 的 legacy 网关优先使用 CORE_PUBLIC_DIR 作为静态资源根目录。
    // dev: ui/dist staged into platforms/windows/resources/public by build script.
    let resource_dir = app
        .path()
        .resource_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    let candidates = [
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("resources")
            .join("public"),
        // bundle layouts (resources glob may or may not preserve the folder name)
        resource_dir.join("resources").join("public"),
        resource_dir.join("public"),
    ];
    candidates
        .iter()
        .find(|p| p.join("index.html").is_file())
        .cloned()
        .unwrap_or_else(|| candidates[0].clone())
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
    let public_dir = resolve_public_dir(app);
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
