//! 在 Windows WebView 中把外部链接交给系统默认浏览器。
//!
//! WebView2 对 `target="_blank"` 的外链不会自动拉起系统浏览器，因此前端统一调用
//! 本命令；只允许 http/https，避免把任意协议交给 `ShellExecute`。

use tauri::AppHandle;
use tauri_plugin_shell::ShellExt;
use url::Url;

#[tauri::command]
#[allow(deprecated)]
pub fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    let parsed = Url::parse(url.trim()).map_err(|_| "无效的链接地址".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err("仅支持打开 http/https 链接".to_string());
    }
    app.shell()
        .open(parsed.as_str(), None)
        .map_err(|error| format!("无法打开系统浏览器：{error}"))
}
