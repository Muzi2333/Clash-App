//! In-app update skeleton.
//!
//! The updater plugin is registered in main.rs; endpoints and the signature
//! public key are read from `tauri.conf.json` → `plugins.updater`. Until the
//! release phase fills in a real endpoint + pubkey, `check()` simply fails or
//! returns None and we degrade gracefully (no crash, no blocking of the tray).
//!
//! When configured, `check_and_install` checks the endpoint and, if a newer
//! signed release is announced, downloads and installs it. Progress is logged
//! to stderr; the JS API (`@tauri-apps/plugin-updater`) is also available to
//! the front end for a richer progress UI later.

use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

/// Called from the tray "检查更新" item. Runs entirely on the async runtime so
/// the menu/UI thread never blocks on network I/O.
pub fn check_and_install(app: &AppHandle) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        match handle.updater() {
            Err(e) => {
                eprintln!("[updater] not configured: {e}");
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
                        Ok(()) => eprintln!("[updater] installed; restart to apply"),
                        Err(e) => eprintln!("[updater] install failed: {e}"),
                    }
                }
                Ok(None) => eprintln!("[updater] already up to date"),
                Err(e) => eprintln!("[updater] check failed: {e}"),
            },
        }
    });
}
