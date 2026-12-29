//! `clash://` 深链支持：把订阅链接交给前端确认后导入。
//!
//! 协议注册由 tauri.conf.json 的 plugins.deep-link.desktop.schemes 静态声明，
//! 由 Windows NSIS 安装器写入注册表；运行时不主动抢占用户已有的协议处理器。

use tauri::{App, AppHandle, Manager, WebviewWindow};
use tauri_plugin_deep_link::DeepLinkExt;

/// 聚焦主窗口并把 URL 列表派发为前端 CustomEvent。
pub fn dispatch(app: &AppHandle, urls: Vec<String>) {
    if urls.is_empty() {
        return;
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
        let _ = window.unminimize();
        emit_to_window(&window, &urls);
    }
}

fn emit_to_window(window: &WebviewWindow, urls: &[String]) {
    let Ok(json) = serde_json::to_string(urls) else {
        return;
    };
    // 用 eval 派发原生 CustomEvent，前端无需引入 @tauri-apps/api。
    // 字符串来自 serde_json 序列化，注入安全。
    let script = format!(
        "window.dispatchEvent(new CustomEvent('clash-deep-link', {{ detail: {json} }}));"
    );
    if let Err(error) = window.eval(script) {
        eprintln!("[deep-link] dispatch failed: {error}");
    }
}

/// 注册运行时监听与启动期 URL 检查。
pub fn setup(app: &App) {
    let handle = app.handle().clone();
    app.deep_link().on_open_url(move |event| {
        let urls: Vec<String> = event.urls().into_iter().map(|url| url.to_string()).collect();
        dispatch(&handle, urls);
    });

    // 冷启动时由深链唤起的场景；前端挂载后还会主动拉取一次 get_current 兜底。
    if let Ok(Some(urls)) = app.deep_link().get_current() {
        let urls: Vec<String> = urls.into_iter().map(|url| url.to_string()).collect();
        dispatch(app.handle(), urls);
    }
}
