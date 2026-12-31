#![cfg(windows)]

//! 快速关闭系统代理 / TUN，以及安装器安全退出协议。
//!
//! 包含三条链路：
//! 1. 程序正常退出、托盘退出、更新重启前：通知 helper 关闭系统代理并停止托管内核（释放 TUN），
//!    同时在本进程直接兜底关闭指向本机的系统代理；
//! 2. Windows 关机 / 注销：子类化主窗口 WndProc，在 `WM_QUERYENDSESSION` 阶段同步执行同样的
//!    快速清理，避免系统直接结束进程后系统代理仍指向已失效的本地端口；
//! 3. 安装器 / 卸载器覆盖文件前：`clash.exe --clash-installer-stop=graceful|force` 子命令。
//!    安装器通过命名事件请求正在运行的实例优雅退出（会先关闭代理与 TUN），超时后由用户确认
//!    再进入 force 模式按安装目录精确结束残留进程。

use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};

use crate::{core_control, sidecars};

const EVENT_NAME: &str = "Local\\ClashApp.GracefulQuit";
const INSTALLER_FLAG: &str = "--clash-installer-stop=";
const INTERNET_SETTINGS_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

const EVENT_MODIFY_STATE: u32 = 0x0002;
const WAIT_OBJECT_0: u32 = 0;
const GWLP_WNDPROC: i32 = -4;
const WM_QUERYENDSESSION: u32 = 0x0011;
const WM_ENDSESSION: u32 = 0x0016;
const INTERNET_OPTION_SETTINGS_CHANGED: u32 = 39;
const INTERNET_OPTION_REFRESH: u32 = 37;

const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
const PROCESS_TERMINATE: u32 = 0x0001;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const INVALID_HANDLE_VALUE: *mut c_void = -1isize as *mut c_void;

static CLEANUP_DONE: AtomicBool = AtomicBool::new(false);
static EXITING: AtomicBool = AtomicBool::new(false);
static ORIGINAL_WNDPROC: AtomicIsize = AtomicIsize::new(0);

#[repr(C)]
struct ProcessEntry32W {
    dw_size: u32,
    cnt_usage: u32,
    th32_process_id: u32,
    th32_default_heap_id: usize,
    th32_module_id: u32,
    cnt_threads: u32,
    th32_parent_process_id: u32,
    pc_pri_class_base: i32,
    dw_flags: u32,
    sz_exe_file: [u16; 260],
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateEventW(
        attributes: *mut c_void,
        manual_reset: i32,
        initial_state: i32,
        name: *const u16,
    ) -> *mut c_void;
    fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> *mut c_void;
    fn SetEvent(event: *mut c_void) -> i32;
    fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn GetCurrentProcessId() -> u32;
    fn CreateToolhelp32Snapshot(flags: u32, process_id: u32) -> *mut c_void;
    fn Process32FirstW(snapshot: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
    fn Process32NextW(snapshot: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
    fn OpenProcess(access: u32, inherit: i32, process_id: u32) -> *mut c_void;
    fn QueryFullProcessImageNameW(
        process: *mut c_void,
        flags: u32,
        exe_name: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn TerminateProcess(process: *mut c_void, exit_code: u32) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn SetWindowLongPtrW(hwnd: *mut c_void, index: i32, new_long: isize) -> isize;
    fn CallWindowProcW(
        previous: isize,
        hwnd: *mut c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize;
}

#[link(name = "wininet")]
extern "system" {
    fn InternetSetOptionW(
        session: *mut c_void,
        option: u32,
        buffer: *mut c_void,
        length: u32,
    ) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    std::ffi::OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn log_line(message: &str) {
    let path = std::env::temp_dir().join("clash-shutdown.log");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[{}] {message}", std::process::id());
    }
}

fn notify_proxy_change() {
    unsafe {
        InternetSetOptionW(std::ptr::null_mut(), INTERNET_OPTION_SETTINGS_CHANGED, std::ptr::null_mut(), 0);
        InternetSetOptionW(std::ptr::null_mut(), INTERNET_OPTION_REFRESH, std::ptr::null_mut(), 0);
    }
}

/// 仅当当前系统代理指向本机回环地址时才关闭 ProxyEnable，避免误关用户自己的外部代理。
/// 不修改 proxy-environment.json，下次启动 helper 会按用户原设置重新开启代理。
pub fn disable_system_proxy_fast() -> bool {
    use windows_registry::CURRENT_USER;
    let Ok(key) = CURRENT_USER
        .options()
        .write()
        .open(INTERNET_SETTINGS_KEY)
    else {
        return false;
    };
    let enabled = key.get_u32("ProxyEnable").unwrap_or(0) == 1;
    if !enabled {
        return false;
    }
    let server = key.get_string("ProxyServer").unwrap_or_default();
    let trimmed = server.trim();
    let loopback = trimmed.is_empty()
        || trimmed.starts_with("127.0.0.1:")
        || trimmed.starts_with("localhost:")
        || trimmed.starts_with("http://127.0.0.1:")
        || trimmed.starts_with("http://localhost:");
    if !loopback {
        return false;
    }
    if key.set_u32("ProxyEnable", 0).is_err() {
        return false;
    }
    notify_proxy_change();
    true
}

/// 关闭系统代理并停止托管内核（释放 TUN）。幂等；任何一步失败都不影响另一条兜底路径。
pub fn cleanup_network(budget_ms: u64) {
    if CLEANUP_DONE.swap(true, Ordering::SeqCst) {
        return;
    }
    let proxy_off = disable_system_proxy_fast();
    let result = core_control::shutdown_cleanup(budget_ms);
    log_line(&format!(
        "network cleanup: proxy_off={proxy_off}, helper={result:?}"
    ));
}

/// 托盘退出、更新重启、安装器优雅退出信号统一走这里。
pub fn exit_app(app: &AppHandle) {
    if EXITING.swap(true, Ordering::SeqCst) {
        return;
    }
    cleanup_network(1500);
    sidecars::shutdown_all(app);
    app.exit(0);
}

unsafe extern "system" fn main_window_proc(
    hwnd: *mut c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == WM_QUERYENDSESSION {
        // 关机/注销：同步、快速地把系统代理和 TUN 关掉，再放行关机。
        cleanup_network(1200);
        return 1;
    }
    if message == WM_ENDSESSION && wparam != 0 {
        // 兜底：部分场景只收到 WM_ENDSESSION。
        cleanup_network(600);
    }
    let previous = ORIGINAL_WNDPROC.load(Ordering::SeqCst);
    if previous != 0 {
        CallWindowProcW(previous, hwnd, message, wparam, lparam)
    } else {
        0
    }
}

/// 在 setup 中调用：创建优雅退出事件并监听；同时子类化主窗口捕获关机消息。
pub fn install(app: &AppHandle) {
    let name = wide(EVENT_NAME);
    let event = unsafe { CreateEventW(std::ptr::null_mut(), 1, 0, name.as_ptr()) };
    if event.is_null() || event == INVALID_HANDLE_VALUE {
        log_line("failed to create graceful quit event");
    } else {
        let handle = event as isize;
        let app_handle = app.clone();
        thread::spawn(move || {
            let wait = unsafe { WaitForSingleObject(handle as *mut c_void, u32::MAX) };
            if wait == WAIT_OBJECT_0 {
                log_line("graceful quit event received");
                exit_app(&app_handle);
            }
        });
    }

    if let Some(window) = app.get_webview_window("main") {
        if let Ok(hwnd) = window.hwnd() {
            let raw = hwnd.0 as *mut c_void;
            let previous = unsafe {
                SetWindowLongPtrW(
                    raw,
                    GWLP_WNDPROC,
                    main_window_proc as *const () as usize as isize,
                )
            };
            if previous != 0 {
                ORIGINAL_WNDPROC.store(previous, Ordering::SeqCst);
            } else {
                log_line("failed to subclass main window for shutdown handling");
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 安装器 / 卸载器子命令：clash.exe --clash-installer-stop=graceful|force
// ---------------------------------------------------------------------------

pub enum InstallerStopMode {
    Graceful,
    Force,
}

/// 解析安装器停止参数；非该模式返回 None，程序继续正常启动。
pub fn installer_stop_mode() -> Option<InstallerStopMode> {
    for arg in std::env::args().skip(1) {
        if let Some(value) = arg.strip_prefix(INSTALLER_FLAG) {
            return match value.trim().to_ascii_lowercase().as_str() {
                "force" => Some(InstallerStopMode::Force),
                "graceful" => Some(InstallerStopMode::Graceful),
                _ => None,
            };
        }
    }
    None
}

fn normalize(path: &str) -> String {
    let trimmed = path.trim();
    let trimmed = trimmed.strip_prefix(r"\\?\").unwrap_or(trimmed);
    trimmed.replace('/', "\\").to_ascii_lowercase()
}

fn process_path(pid: u32) -> Option<String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut buf = [0u16; 1024];
    let mut size = buf.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size) };
    unsafe { CloseHandle(handle) };
    if ok == 0 {
        return None;
    }
    Some(
        std::ffi::OsString::from_wide(&buf[..size as usize])
            .to_string_lossy()
            .into_owned(),
    )
}

fn terminate_pid(pid: u32) -> bool {
    let handle = unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return false;
    }
    let ok = unsafe { TerminateProcess(handle, 0) };
    unsafe { CloseHandle(handle) };
    ok != 0
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetKind {
    Core,
    Sidecar,
    Shell,
}

struct Target {
    pid: u32,
    kind: TargetKind,
    path: String,
}

/// 只匹配本安装目录的 clash.exe / clash-core.exe，以及本应用数据目录下托管的 mihomo.exe，
/// 不会影响同名的其他程序或其他 Clash 客户端。
fn collect_targets() -> Vec<Target> {
    let self_pid = unsafe { GetCurrentProcessId() };
    let exe = std::env::current_exe().ok();
    let install_dir = exe
        .as_ref()
        .and_then(|path| path.parent())
        .map(|dir| normalize(&dir.to_string_lossy()))
        .unwrap_or_default();
    let shell_path = format!("{install_dir}\\clash.exe");
    let sidecar_path = format!("{install_dir}\\clash-core.exe");

    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot.is_null() || snapshot == INVALID_HANDLE_VALUE {
        return Vec::new();
    }
    let mut entry = ProcessEntry32W {
        dw_size: std::mem::size_of::<ProcessEntry32W>() as u32,
        cnt_usage: 0,
        th32_process_id: 0,
        th32_default_heap_id: 0,
        th32_module_id: 0,
        cnt_threads: 0,
        th32_parent_process_id: 0,
        pc_pri_class_base: 0,
        dw_flags: 0,
        sz_exe_file: [0; 260],
    };
    let mut targets = Vec::new();
    let mut ok = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
    while ok {
        let pid = entry.th32_process_id;
        if pid != self_pid && pid > 4 {
            let nul = entry.sz_exe_file.iter().position(|&c| c == 0).unwrap_or(260);
            let name = String::from_utf16_lossy(&entry.sz_exe_file[..nul]).to_ascii_lowercase();
            if matches!(name.as_str(), "clash.exe" | "clash-core.exe" | "mihomo.exe") {
                if let Some(path) = process_path(pid) {
                    let lower = normalize(&path);
                    let kind = if lower == shell_path {
                        Some(TargetKind::Shell)
                    } else if lower == sidecar_path {
                        Some(TargetKind::Sidecar)
                    } else if name == "mihomo.exe"
                        && lower.contains("managed-core")
                        && (lower.contains("\\clash\\var\\")
                            || lower.contains("com.clashmanager.desktop"))
                    {
                        Some(TargetKind::Core)
                    } else {
                        None
                    };
                    if let Some(kind) = kind {
                        targets.push(Target {
                            pid,
                            kind,
                            path,
                        });
                    }
                }
            }
        }
        ok = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
    }
    unsafe { CloseHandle(snapshot) };
    // 先结束内核，再结束 helper，最后结束外壳，避免 helper 重启已停止的内核。
    targets.sort_by_key(|target| match target.kind {
        TargetKind::Core => 0,
        TargetKind::Sidecar => 1,
        TargetKind::Shell => 2,
    });
    targets
}

fn signal_graceful_quit() -> bool {
    let name = wide(EVENT_NAME);
    let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) };
    if event.is_null() || event == INVALID_HANDLE_VALUE {
        return false;
    }
    let signalled = unsafe { SetEvent(event) } != 0;
    unsafe { CloseHandle(event) };
    signalled
}

fn wait_until_gone(timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if collect_targets().is_empty() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn terminate_targets() -> bool {
    for target in collect_targets() {
        if terminate_pid(target.pid) {
            log_line(&format!(
                "force terminated {:?} pid={} path={}",
                target.kind as u8, target.pid, target.path
            ));
        }
    }
    wait_until_gone(Duration::from_millis(2500))
}

/// 由安装器 / 卸载器通过 nsExec 调用；返回 0 表示目标进程已全部退出。
pub fn run_installer_stop(mode: InstallerStopMode) -> i32 {
    let targets = collect_targets();
    if targets.is_empty() {
        return 0;
    }
    log_line(&format!(
        "installer stop mode={} targets={}",
        match mode {
            InstallerStopMode::Graceful => "graceful",
            InstallerStopMode::Force => "force",
        },
        targets
            .iter()
            .map(|target| format!("{}({})", target.path, target.pid))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    let signalled = signal_graceful_quit();
    if signalled && wait_until_gone(Duration::from_millis(9000)) {
        log_line("graceful quit completed");
        return 0;
    }
    if !matches!(mode, InstallerStopMode::Force) {
        // 没有外壳在运行，只剩上次异常退出遗留的 sidecar / 内核：安全清理即可。
        let shell_alive = collect_targets()
            .iter()
            .any(|target| target.kind == TargetKind::Shell);
        if !shell_alive {
            let _ = disable_system_proxy_fast();
            if terminate_targets() {
                log_line("orphan sidecars terminated in graceful mode");
                return 0;
            }
        }
        log_line("graceful quit timed out");
        return 1;
    }
    // 强制模式：先直接关闭指向本机的系统代理，确保即使外壳已卡死也不会把代理留给下次开机的系统；
    // 随后优雅信号已发出仍未退出的，再按精确路径结束进程树。
    let _ = disable_system_proxy_fast();
    if signalled && wait_until_gone(Duration::from_millis(1200)) {
        return 0;
    }
    if terminate_targets() {
        log_line("force stop completed");
        0
    } else {
        log_line("force stop failed: processes still running");
        1
    }
}
