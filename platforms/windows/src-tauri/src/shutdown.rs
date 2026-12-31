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
//!
//! 退出顺序（所有路径统一）：关闭系统代理 → 停止托管内核/释放 TUN → 验证 → 终止 sidecar → 退出进程。
//! 清理通过全局状态机 + 条件变量保证只执行一次；并发调用方会等待同一次清理完成后再继续退出，
//! 不会出现“清理未完成就杀 helper / 退出进程”的竞态。

use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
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

const HELPER_CLEANUP_BUDGET_MS: u64 = 1400;
const CORE_FALLBACK_WAIT_MS: u64 = 1200;

static EXITING: AtomicBool = AtomicBool::new(false);
static ORIGINAL_WNDPROC: AtomicIsize = AtomicIsize::new(0);

#[derive(Clone, Copy, PartialEq, Eq)]
enum CleanupStatus {
    Idle,
    Running,
    Done,
}

static CLEANUP: OnceLock<(Mutex<CleanupStatus>, Condvar)> = OnceLock::new();

fn cleanup_state() -> &'static (Mutex<CleanupStatus>, Condvar) {
    CLEANUP.get_or_init(|| (Mutex::new(CleanupStatus::Idle), Condvar::new()))
}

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

fn proxy_server_is_loopback(server: &str) -> bool {
    let trimmed = server.trim().to_ascii_lowercase();
    trimmed.is_empty()
        || trimmed.starts_with("127.0.0.1:")
        || trimmed.starts_with("localhost:")
        || trimmed.starts_with("http://127.0.0.1:")
        || trimmed.starts_with("http://localhost:")
        || trimmed.starts_with("https://127.0.0.1:")
        || trimmed.starts_with("https://localhost:")
        || trimmed == "127.0.0.1"
        || trimmed == "localhost"
}

/// 当前系统代理是否开启且指向本机回环地址（即 Clash 托管的系统代理）。
pub fn proxy_loopback_enabled() -> bool {
    use windows_registry::CURRENT_USER;
    let Ok(key) = CURRENT_USER.open(INTERNET_SETTINGS_KEY) else {
        return false;
    };
    if key.get_u32("ProxyEnable").unwrap_or(0) != 1 {
        return false;
    }
    proxy_server_is_loopback(&key.get_string("ProxyServer").unwrap_or_default())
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
    if key.get_u32("ProxyEnable").unwrap_or(0) != 1 {
        return false;
    }
    let server = key.get_string("ProxyServer").unwrap_or_default();
    if !proxy_server_is_loopback(&server) {
        return false;
    }
    if key.set_u32("ProxyEnable", 0).is_err() {
        return false;
    }
    notify_proxy_change();
    true
}

// ---------------------------------------------------------------------------
// 进程枚举（仅匹配本安装目录 exe 与本应用托管的 mihomo）
// ---------------------------------------------------------------------------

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

fn managed_core_targets() -> Vec<Target> {
    collect_targets()
        .into_iter()
        .filter(|target| target.kind == TargetKind::Core)
        .collect()
}

fn wait_for_no_managed_core(timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if managed_core_targets().is_empty() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(80));
    }
}

fn terminate_managed_cores() -> bool {
    let targets = managed_core_targets();
    for target in &targets {
        if terminate_pid(target.pid) {
            log_line(&format!(
                "fallback terminated managed core pid={} path={}",
                target.pid, target.path
            ));
        }
    }
    wait_for_no_managed_core(Duration::from_millis(CORE_FALLBACK_WAIT_MS))
}

// ---------------------------------------------------------------------------
// 统一清理状态机
// ---------------------------------------------------------------------------

/// 真正执行一次清理：顺序为 关闭系统代理 → 停止内核/释放 TUN → 兜底强杀托管内核 → 再次确认代理关闭。
/// 返回后系统代理（若原本指向本机）与 TUN 均已关闭；helper 仍存活以便调用方随后终止 sidecar。
fn perform_cleanup() -> bool {
    let started = Instant::now();
    // 1) 先关闭系统代理：即使后续停止内核耗时或失败，系统也不会被留在“代理指向已停端口”的状态。
    let mut proxy_first = disable_system_proxy_fast();
    if !proxy_first && proxy_loopback_enabled() {
        thread::sleep(Duration::from_millis(60));
        proxy_first = disable_system_proxy_fast();
    }

    // 2) 请求 helper 关闭代理并快速停止托管内核（释放 wintun 与 TUN 路由）。
    let helper_result = core_control::shutdown_cleanup(HELPER_CLEANUP_BUDGET_MS);

    // 3) 若 helper 未能在时限内让托管内核退出，直接按托管路径强杀 mihomo，确保 TUN 不会残留。
    let mut cores_gone = wait_for_no_managed_core(Duration::from_millis(250));
    let mut fallback_used = false;
    if !cores_gone {
        fallback_used = true;
        cores_gone = terminate_managed_cores();
    }

    // 4) 最后再确认一次系统代理已关闭（helper 可能在清理中再次写入过代理状态）。
    if proxy_loopback_enabled() {
        disable_system_proxy_fast();
    }
    let proxy_ok = !proxy_loopback_enabled();
    let elapsed = started.elapsed().as_millis();
    log_line(&format!(
        "cleanup done in {elapsed}ms: proxy_first={proxy_first}, proxy_ok={proxy_ok}, helper={helper_result:?}, cores_gone={cores_gone}, fallback={fallback_used}"
    ));
    proxy_ok && cores_gone
}

/// 确保清理已完成：首次调用执行清理；并发调用方等待同一次清理完成，不会提前继续退出流程。
/// 返回 true 表示清理已执行结束（不代表每一步都成功，失败会记录日志并已尽力兜底）。
pub fn ensure_cleanup(max_wait: Duration) -> bool {
    let deadline = Instant::now() + max_wait;
    let (lock, condvar) = cleanup_state();
    let mut status = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    loop {
        match *status {
            CleanupStatus::Done => return true,
            CleanupStatus::Idle => {
                *status = CleanupStatus::Running;
                drop(status);
                let _ = perform_cleanup();
                let (lock, condvar) = cleanup_state();
                let mut status = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                *status = CleanupStatus::Done;
                condvar.notify_all();
                return true;
            }
            CleanupStatus::Running => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    log_line("cleanup wait timed out while another cleanup is running");
                    return false;
                }
                let (guard, _) = condvar
                    .wait_timeout(status, remaining)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                status = guard;
            }
        }
    }
}

/// 兼容入口：在给定预算内触发/等待清理完成（合并并发调用）。
pub fn cleanup_network(budget_ms: u64) {
    ensure_cleanup(Duration::from_millis(budget_ms.clamp(300, 5000)));
}

/// 阻塞式清理入口，用于更新器 `on_before_exit`（`std::process::exit` 之前必须同步完成）。
pub fn cleanup_network_blocking(budget_ms: u64) {
    cleanup_network(budget_ms);
}

/// 托盘退出、安装器优雅退出信号、正常退出统一走这里：先确保清理完成，再终止 sidecar 并退出。
pub fn exit_app(app: &AppHandle) {
    if EXITING.swap(true, Ordering::SeqCst) {
        return;
    }
    // 清理本身有上限（代理直写 + helper 1.4s + 兜底 1.2s），这里等待足够时间确保顺序完成。
    ensure_cleanup(Duration::from_millis(5000));
    sidecars::shutdown_all(app);
    wait_for_updater_targets_gone(Duration::from_secs(2));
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
        ensure_cleanup(Duration::from_millis(2600));
        return 1;
    }
    if message == WM_ENDSESSION && wparam != 0 {
        // 兜底：部分场景只收到 WM_ENDSESSION。
        ensure_cleanup(Duration::from_millis(1200));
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
                "force terminated kind={} pid={} path={}",
                target.kind as u8, target.pid, target.path
            ));
        }
    }
    wait_until_gone(Duration::from_millis(2500))
}

/// 退出 / 更新前调用：`CommandChild::kill()` 只发 TerminateProcess，不等待进程真正结束，
/// 若在 sidecar 句柄释放前就启动覆盖安装，NSIS 解压 `clash-core.exe` 会报文件占用。
/// 这里等待安装目录内的目标进程全部退出；超时则按精确路径兜底强杀。
pub fn wait_for_updater_targets_gone(timeout: Duration) -> bool {
    if wait_until_gone(timeout) {
        return true;
    }
    log_line("updater targets still alive after kill wait; forcing termination");
    terminate_targets()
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
        // 没有外壳在运行，只剩上次异常退出遗留的 sidecar / 内核：关闭代理后安全清理即可。
        let shell_alive = collect_targets()
            .iter()
            .any(|target| target.kind == TargetKind::Shell);
        if !shell_alive {
            let _ = disable_system_proxy_fast();
            if terminate_targets() {
                if proxy_loopback_enabled() {
                    disable_system_proxy_fast();
                }
                log_line("orphan sidecars terminated in graceful mode");
                return 0;
            }
        }
        log_line("graceful quit timed out");
        return 1;
    }
    // 强制模式：先直接关闭指向本机的系统代理，确保即使外壳已卡死也不会把代理留给系统；
    // 随后优雅信号已发出仍未退出的，再按精确路径结束进程树（先内核，再 sidecar，最后外壳）。
    let _ = disable_system_proxy_fast();
    if signalled && wait_until_gone(Duration::from_millis(1200)) {
        if proxy_loopback_enabled() {
            disable_system_proxy_fast();
        }
        return 0;
    }
    if terminate_targets() {
        if proxy_loopback_enabled() {
            disable_system_proxy_fast();
        }
        log_line("force stop completed");
        0
    } else {
        log_line("force stop failed: processes still running");
        1
    }
}
