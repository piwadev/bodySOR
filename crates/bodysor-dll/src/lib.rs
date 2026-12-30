//! bodySOR.dll entry point: DllMain, unique per-process guard mutex,
//! launcher check, coexistence-safe input & script-thread hooks, and overlay lifecycle.

#![allow(non_snake_case)]
#![allow(unsafe_op_in_unsafe_fn)]

#[cfg(windows)]
mod debug_report;
#[cfg(windows)]
mod game;
#[cfg(windows)]
mod hooks;
#[cfg(windows)]
mod overlay;

#[cfg(windows)]
use std::sync::atomic::{AtomicUsize, Ordering};
#[cfg(windows)]
use windows_sys::core::BOOL;
#[cfg(windows)]
use windows_sys::Win32::Foundation::{CloseHandle, HINSTANCE};

#[cfg(windows)]
const DLL_PROCESS_ATTACH: u32 = 1;
#[cfg(windows)]
static GUARD: AtomicUsize = AtomicUsize::new(0);
#[cfg(windows)]
static MODULE_HANDLE: AtomicUsize = AtomicUsize::new(0);

#[cfg(windows)]
pub(crate) fn release_guard() {
    let held = GUARD.swap(0, Ordering::Relaxed);
    if held != 0 {
        unsafe { CloseHandle(held as _) };
    }
}

#[cfg(windows)]
fn host_is_launcher() -> bool {
    use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
    let mut buf = [0u16; 1024];
    let len = unsafe { GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if len == 0 {
        return false;
    }
    let path = String::from_utf16_lossy(&buf[..len]).to_ascii_lowercase();
    path.contains("launcher")
}

#[cfg(windows)]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(module: HINSTANCE, reason: u32, _reserved: *mut core::ffi::c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        MODULE_HANDLE.store(module as usize, Ordering::Relaxed);
        let _ = std::thread::Builder::new()
            .name("bodySOR-main".into())
            .spawn(move || {
                if host_is_launcher() {
                    debug_report::log("host is a launcher; bodySOR staying asleep");
                    return;
                }
                use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
                use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};
                let name: Vec<u16> = format!("Local\\bodySOR-running-{}\0", unsafe { GetCurrentProcessId() })
                    .encode_utf16()
                    .collect();
                let held = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
                if held.is_null() {
                    return;
                }
                if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                    unsafe { CloseHandle(held) };
                    debug_report::log("bodySOR already running in this process; bowing out");
                    return;
                }
                GUARD.store(held as usize, Ordering::Relaxed);
                debug_report::log("bodySOR v0.01 starting (coexistence mode active)");
                overlay::run();
                release_guard();
            });
    }
    1
}
