#![cfg(windows)]

//! Terminate orphan clash-core processes left behind by a previous shell
//! instance before spawning fresh ones, so a second launch never fails with
//! `bind: Only one usage of each socket address` on 17890/17891/9090.

use std::ffi::c_void;
use std::net::TcpListener;
use std::os::windows::ffi::OsStringExt;
use std::thread;
use std::time::{Duration, Instant};

const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
const PROCESS_TERMINATE: u32 = 0x0001;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const INVALID_HANDLE_VALUE: *mut c_void = -1isize as *mut c_void;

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
    fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> *mut c_void;
    fn Process32FirstW(h_snapshot: *mut c_void, lp_entry: *mut ProcessEntry32W) -> i32;
    fn Process32NextW(h_snapshot: *mut c_void, lp_entry: *mut ProcessEntry32W) -> i32;
    fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> *mut c_void;
    fn QueryFullProcessImageNameW(
        h_process: *mut c_void,
        dw_flags: u32,
        lp_exe_name: *mut u16,
        lpdw_size: *mut u32,
    ) -> i32;
    fn TerminateProcess(h_process: *mut c_void, u_exit_code: u32) -> i32;
    fn CloseHandle(h_object: *mut c_void) -> i32;
    fn GetCurrentProcessId() -> u32;
}

fn process_path(pid: u32) -> Option<String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut buf = [0u16; 1024];
    let mut size = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size)
    };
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

fn terminate(pid: u32) -> bool {
    let handle = unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return false;
    }
    let ok = unsafe { TerminateProcess(handle, 0) };
    unsafe { CloseHandle(handle) };
    ok != 0
}

/// Clarify the narrow whitelist before termination:
/// - `clash-core.exe` is our single binary (web + helper roles both use it);
///   any surviving instance from a previous run is an orphan.
/// - Old `clash-manager-helper.exe` / `clash-manager-web.exe` (Clash-Win era)
///   are cleaned up too during the transition.
/// - `mihomo.exe` is shared with other Clash clients, so only terminate the one
///   under our managed-core data directory.
fn should_terminate(name_lower: &str, path: Option<&str>) -> bool {
    match name_lower {
        "clash-core.exe" | "clash-manager-helper.exe" | "clash-manager-web.exe" => true,
        "mihomo.exe" => path
            .map(|p| {
                let lower = p.to_lowercase();
                lower.contains("managed-core")
                    && (lower.contains("\\clash\\var\\") || lower.contains("com.clashmanager.desktop"))
            })
            .unwrap_or(false),
        _ => false,
    }
}

pub fn cleanup_stale_sidecars() {
    let self_pid = unsafe { GetCurrentProcessId() };
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot.is_null() || snapshot == INVALID_HANDLE_VALUE {
        return;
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

    let mut killed = 0usize;
    let mut ok = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
    while ok {
        if entry.th32_process_id != self_pid {
            let nul = entry.sz_exe_file.iter().position(|&c| c == 0).unwrap_or(260);
            let name = String::from_utf16_lossy(&entry.sz_exe_file[..nul]).to_lowercase();
            if should_terminate(&name, process_path(entry.th32_process_id).as_deref())
                && terminate(entry.th32_process_id)
            {
                killed += 1;
                eprintln!(
                    "[stale-cleanup] terminated orphan {} (pid {})",
                    name, entry.th32_process_id
                );
            }
        }
        ok = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
    }
    unsafe { CloseHandle(snapshot) };

    if killed > 0 {
        // Give the OS a moment to release the listening sockets.
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if TcpListener::bind("127.0.0.1:17890").is_ok()
                && TcpListener::bind("127.0.0.1:17891").is_ok()
            {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        eprintln!("[stale-cleanup] cleared {killed} orphan process(es)");
    }
}
