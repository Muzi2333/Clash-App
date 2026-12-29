use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::{core_control, updater};

/// Build the system tray. Items:
///   - 显示主界面
///   - 启动/停止内核（文本随运行状态切换）
///   - 开机自启（勾选状态与注册表同步）
///   - 检查更新
///   - 退出（先停内核再退出）
pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let autostart_on = app.autolaunch().is_enabled().unwrap_or(false);
    let core_on = core_control::core_running();

    let show = MenuItem::with_id(app, "show", "显示主界面", true, None::<&str>)?;
    let toggle = MenuItem::with_id(
        app,
        "toggle_core",
        if core_on { "停止内核" } else { "启动内核" },
        true,
        None::<&str>,
    )?;
    let autostart = CheckMenuItem::with_id(app, "autostart", "开机自启", true, autostart_on, None::<&str>)?;
    let check_update = MenuItem::with_id(app, "check_update", "检查更新", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &toggle, &autostart, &check_update, &quit])?;

    // Clone handles into the event closure so item text/check state can be updated.
    let toggle_item = toggle.clone();
    let autostart_item = autostart.clone();

    let icon = app
        .default_window_icon()
        .cloned()
        .expect("default window icon must be configured");

    let tray = TrayIconBuilder::with_id("main-tray")
        .icon(icon)
        .tooltip("Clash")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "show" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            "toggle_core" => {
                let running = core_control::core_running();
                let item = toggle_item.clone();
                // Core start may download/bootstrap and block for minutes; run off-thread.
                std::thread::spawn(move || {
                    let result = if running {
                        core_control::stop_core()
                    } else {
                        core_control::start_core()
                    };
                    if result.is_ok() {
                        let _ = item.set_text(if running { "启动内核" } else { "停止内核" });
                    } else if let Err(e) = result {
                        eprintln!("[tray] core toggle failed: {e}");
                    }
                });
            }
            "autostart" => {
                let next = !autostart_item.is_checked().unwrap_or(false);
                let result = if next {
                    app.autolaunch().enable()
                } else {
                    app.autolaunch().disable()
                };
                if result.is_ok() {
                    let _ = autostart_item.set_checked(next);
                } else if let Err(e) = result {
                    eprintln!("[tray] autostart toggle failed: {e}");
                }
            }
            "check_update" => {
                updater::check_and_install(app);
            }
            "quit" => {
                // Release the wintun adapter before the helper is killed.
                let _ = core_control::stop_core();
                // app.exit() 最终走 std::process::exit，Drop 不会执行，
                // 必须显式终止 helper/web 两个 sidecar，否则会残留孤儿 clash-core.exe。
                crate::sidecars::shutdown_all(app);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        })
        .build(app)?;

    // Keep the tray alive for the whole app lifetime; dropping it removes the icon.
    app.manage(tray);
    Ok(())
}
