//! Windows per-user startup registration (HKCU Run key).
//!
//! Implemented directly instead of relying on the autostart plugin's dynamic
//! HKLM-first path so toggling never requires elevation and always reflects the
//! actual registry state.

use tauri::{AppHandle, Manager};
use windows_registry::{Type, CURRENT_USER};

const APP_NAME: &str = "Clash";
const RUN_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_KEY: &str =
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const APPROVED_ENABLED: [u8; 12] = [
    0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];
const ERROR_FILE_NOT_FOUND: i32 = 0x80070002_u32 as i32;

fn current_exe_path() -> Result<String, String> {
    std::env::current_exe()
        .map(|path| path.display().to_string())
        .map_err(|error| format!("无法获取程序路径：{error}"))
}

fn command_matches(command: &str, exe: &str) -> bool {
    let trimmed = command.trim();
    let cleaned = trimmed
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(trimmed);
    cleaned.eq_ignore_ascii_case(exe)
}

fn startup_approved_enabled() -> bool {
    match CURRENT_USER
        .open(APPROVED_KEY)
        .and_then(|key| key.get_value(APP_NAME))
    {
        Ok(value) => value.len() >= 8 && value[value.len() - 8..].iter().all(|byte| *byte == 0),
        Err(_) => true,
    }
}

pub fn is_enabled() -> bool {
    let Ok(exe) = current_exe_path() else {
        return false;
    };
    let Ok(command) = CURRENT_USER
        .open(RUN_KEY)
        .and_then(|key| key.get_string(APP_NAME))
    else {
        return false;
    };
    command_matches(&command, &exe) && startup_approved_enabled()
}

fn apply_enabled(enabled: bool) -> Result<(), String> {
    if enabled {
        let exe = current_exe_path()?;
        let command = format!("\"{exe}\"");
        let key = CURRENT_USER
            .create(RUN_KEY)
            .map_err(|error| format!("写入开机启动注册表失败：{error}"))?;
        key.set_string(APP_NAME, command)
            .map_err(|error| format!("写入开机启动项失败：{error}"))?;
        if let Ok(approved) = CURRENT_USER.options().write().open(APPROVED_KEY) {
            let _ = approved.set_bytes(APP_NAME, Type::Bytes, &APPROVED_ENABLED);
        }
    } else {
        match CURRENT_USER
            .options()
            .write()
            .open(RUN_KEY)
            .and_then(|key| key.remove_value(APP_NAME))
        {
            Ok(()) => {}
            Err(error) if error.code().0 == ERROR_FILE_NOT_FOUND => {}
            Err(error) => return Err(format!("移除开机启动项失败：{error}")),
        }
        if let Ok(approved) = CURRENT_USER.options().write().open(APPROVED_KEY) {
            let _ = approved.remove_value(APP_NAME);
        }
    }
    Ok(())
}

fn notify_frontend(app: &AppHandle, enabled: bool) {
    if let Some(window) = app.get_webview_window("main") {
        let payload = if enabled { "true" } else { "false" };
        let script = format!(
            "window.dispatchEvent(new CustomEvent('clash-autostart-changed', {{ detail: {payload} }}));"
        );
        let _ = window.eval(script);
    }
}

pub fn set_enabled(app: &AppHandle, enabled: bool) -> Result<bool, String> {
    let result = apply_enabled(enabled);
    let actual = is_enabled();
    crate::tray::sync_autostart_checked(app, actual);
    notify_frontend(app, actual);
    match result {
        Err(error) => Err(error),
        Ok(()) if actual == enabled => Ok(actual),
        Ok(()) => Err(format!(
            "开机自启状态未生效：期望 {}，实际 {}",
            enabled, actual
        )),
    }
}

#[tauri::command]
pub fn get_autostart_enabled() -> bool {
    is_enabled()
}

#[tauri::command]
pub fn set_autostart_enabled(app: AppHandle, enabled: bool) -> Result<bool, String> {
    set_enabled(&app, enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_match_handles_quotes_and_case() {
        let exe = r"C:\Program Files\Clash\Clash.exe";
        assert!(command_matches(
            r#""C:\Program Files\Clash\Clash.exe""#,
            exe
        ));
        assert!(command_matches(r"C:\Program Files\Clash\Clash.exe", exe));
        assert!(command_matches(
            r#""c:\program files\clash\clash.exe""#,
            exe
        ));
        assert!(!command_matches(r#""C:\Other\Clash.exe""#, exe));
    }
}
