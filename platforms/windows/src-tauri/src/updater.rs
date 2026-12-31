//! Signed in-app update support for the Windows desktop shell.

use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

pub(crate) fn message_box(title: &str, body: &str) {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    let title: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let body: Vec<u16> = body.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { MessageBoxW(std::ptr::null_mut(), body.as_ptr(), title.as_ptr(), 0x40); }
}

#[tauri::command]
pub fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
pub async fn check_app_update(app: AppHandle) -> Result<serde_json::Value, String> {
    let current_version = app.package_info().version.to_string();
    let updater = app
        .updater()
        .map_err(|error| format!("无法初始化更新器：{error}"))?;
    match updater
        .check()
        .await
        .map_err(|error| format!("无法从发布地址获取更新信息：{error}"))?
    {
        Some(update) => Ok(serde_json::json!({
            "sourceConfigured": true,
            "currentVersion": current_version,
            "updateAvailable": true,
            "latest": {
                "tag": format!("v{}", update.version),
                "name": update.version,
                "body": update.body,
                "htmlUrl": "https://github.com/Muzi2333/Clash-App/releases/latest"
            }
        })),
        None => Ok(serde_json::json!({
            "sourceConfigured": true,
            "currentVersion": current_version,
            "updateAvailable": false
        })),
    }
}

#[tauri::command]
pub async fn install_app_update(app: AppHandle) -> Result<(), String> {
    let updater = app
        .updater()
        .map_err(|error| format!("无法初始化更新器：{error}"))?;
    let update = updater
        .check()
        .await
        .map_err(|error| format!("无法从发布地址获取更新信息：{error}"))?
        .ok_or_else(|| "当前已是最新版本".to_string())?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|error| format!("下载或安装更新失败：{error}"))?;
    app.emit("app-update-installed", ()).map_err(|error| error.to_string())?;
    app.restart();
}

/// Called from the tray "检查更新" item.
pub fn check_and_install(app: &AppHandle) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        match handle.updater() {
            Err(error) => message_box("检查更新失败", &error.to_string()),
            Ok(updater) => match updater.check().await {
                Ok(Some(update)) => {
                    let version = update.version.clone();
                    match update.download_and_install(|_, _| {}, || {}).await {
                        Ok(()) => {
                            message_box("更新完成", &format!("已安装 v{version}，应用即将重启。"));
                            handle.restart();
                        }
                        Err(error) => message_box("更新安装失败", &error.to_string()),
                    }
                }
                Ok(None) => message_box("检查更新", "当前已是最新版本。"),
                Err(error) => message_box("检查更新失败", &error.to_string()),
            },
        }
    });
}
