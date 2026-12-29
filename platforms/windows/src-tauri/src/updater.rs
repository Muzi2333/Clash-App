//! In-app update skeleton.
//!
//! The updater plugin is registered in main.rs; endpoints and the signature
//! public key are read from `tauri.conf.json` → `plugins.updater`. Until the
//! release phase fills in a real endpoint + pubkey, `check()` fails or returns
//! None; the tray "检查更新" item surfaces a clear message box instead of
//! silently writing to stderr (W7 checklist #13).
//!
//! When configured, `check_and_install` checks the endpoint and, if a newer
//! signed release is announced, downloads and installs it.

use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

/// 显示一条 Windows 原生信息弹窗（MB_ICONINFORMATION）。
///
/// 使用系统 user32 而非新增 crate 依赖，避免在托盘回调里静默失败；
/// 调用发生在 async runtime 的独立线程上，不阻塞主 UI 线程。
fn message_box(title: &str, body: &str) {
    use std::ffi::c_void;

    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(
            hwnd: *mut c_void,
            text: *const u16,
            caption: *const u16,
            kind: u32,
        ) -> i32;
    }
    let title: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let body: Vec<u16> = body.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        MessageBoxW(std::ptr::null_mut(), body.as_ptr(), title.as_ptr(), 0x40);
    }
}

/// Called from the tray "检查更新" item. Runs entirely on the async runtime so
/// the menu/UI thread never blocks on network I/O.
pub fn check_and_install(app: &AppHandle) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        match handle.updater() {
            Err(e) => {
                eprintln!("[updater] not configured: {e}");
                message_box(
                    "检查更新暂不可用",
                    "当前为未签名预发布构建，尚未配置更新源与签名密钥。\n如需升级，请从 GitHub Releases 手动下载安装包。",
                );
                return;
            }
            Ok(updater) => match updater.check().await {
                Ok(Some(update)) => {
                    eprintln!(
                        "[updater] update available: {} -> {}",
                        update.current_version, update.version
                    );
                    let mut last_pct = 0u32;
                    let result = update
                        .download_and_install(
                            |chunk_len, content_len| {
                                if let Some(total) = content_len {
                                    let pct = (chunk_len as u64 * 100 / total.max(1)) as u32;
                                    if pct / 10 != last_pct / 10 {
                                        last_pct = pct;
                                        eprintln!("[updater] downloading {pct}%");
                                    }
                                }
                            },
                            || eprintln!("[updater] download finished, installing…"),
                        )
                        .await;
                    match result {
                        Ok(()) => {
                            eprintln!("[updater] installed; restart to apply");
                            message_box("检查更新", "更新已安装，重启 Clash 后生效。");
                        }
                        Err(e) => {
                            eprintln!("[updater] install failed: {e}");
                            message_box("更新安装失败", &format!("安装更新失败：{e}"));
                        }
                    }
                }
                Ok(None) => {
                    eprintln!("[updater] already up to date");
                    message_box("检查更新", "当前已是最新版本。");
                }
                Err(e) => {
                    eprintln!("[updater] check failed: {e}");
                    message_box("检查更新失败", &format!("无法连接更新源：{e}"));
                }
            },
        }
    });
}
