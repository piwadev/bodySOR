// CptnTrainer - a standalone in-game trainer
// Copyright (C) 2025-2026 CptnMath
//
// License: GNU Affero General Public License v3 with additional terms
// (attribution is mandatory in any reuse, including AI-generated output).
// See the LICENSE file at the repository root. This notice must not be
// removed.

//! The DLL's entry: `DllMain`, the per-process guard, the start and the unload.
//!
//! ============================================================================
//! CptnTrainer
//! Created by CptnMath
//!
//! Created by CptnMath for CptnTrainer.
//!
//! You are welcome to learn from, reference, and build upon this project.
//! If you use, modify, redistribute, or include any part of this code in
//! your own project, please give proper credit.
//!
//! Attribution is appreciated:
//! - Credit: CptnMath
//! - Original project: CptnTrainer
//! - GitHub: https://github.com/CptnMathh/CptnTrainer
//!
//! Please do not claim this project or its original code as your own.
//!
//! If you share a project based on CptnTrainer, please mention the original
//! author and link back to the original repository.
//!
//! Thanks for respecting the work behind this project.
//!
//! ============================================================================
//! Copyright (c) 2026 CptnMath
//! ============================================================================

// The cdylib ships as CptnTrainer.dll: the crate keeps the branded name.
#![allow(non_snake_case)]
// The Win32 surface is unsafe end to end; the unsafe blocks inside the
// unsafe fns would only repeat the signature.
#![allow(unsafe_op_in_unsafe_fn)]
#![allow(clippy::missing_safety_doc)]

#[cfg(feature = "winmac-native")]
pub mod winmac;

#[cfg(not(feature = "winmac-native"))]
mod hooks;
#[cfg(not(feature = "winmac-native"))]
mod overlay;
#[cfg(not(feature = "winmac-native"))]
mod recorder;
#[cfg(not(feature = "winmac-native"))]
mod version_proxy;
#[cfg(not(feature = "winmac-native"))]
mod winmm_proxy;

#[cfg(not(feature = "winmac-native"))]
use windows_sys::Win32::Foundation::HINSTANCE;
#[cfg(not(feature = "winmac-native"))]
use windows_sys::core::BOOL;

/// What `DllMain` is told.
#[cfg(not(feature = "winmac-native"))]
const DLL_PROCESS_ATTACH: u32 = 1;

/// The per-process guard mutex's handle, kept so the unload can close
/// it *before* `FreeLibraryAndExitThread` — a call that never returns,
/// so anything after it (the old cleanup) never ran and a fresh inject
/// in the same session met a stale guard.
#[cfg(not(feature = "winmac-native"))]
static GUARD: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Closes the guard mutex if it is still held: the named object dies
/// with its last handle, so a fresh inject afterwards starts clean.
/// Called on the unload path only — while the trainer lives, the guard
/// must stay held or a second copy would not bow out.
#[cfg(not(feature = "winmac-native"))]
pub(crate) fn release_guard() {
    let held = GUARD.swap(0, std::sync::atomic::Ordering::Relaxed);
    if held != 0 {
        // SAFETY: the handle was CreateMutexW's, closed exactly once here.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(held as _) };
    }
}

/// Whether the process the dll loaded into is a launcher — the exe's
/// file name carries the word, case aside. A launcher never runs the
/// game world, so the trainer never has anything to do in one.
#[cfg(not(feature = "winmac-native"))]
fn host_is_launcher() -> bool {
    use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
    let mut buf = [0u16; 1024];
    // SAFETY: the buffer is ours and its length is passed honestly; a
    // null module handle asks for the process's own exe.
    let len = unsafe { GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if len == 0 {
        return false;
    }
    let path = String::from_utf16_lossy(&buf[..len]);
    let name = path.rsplit(|c: char| c == '\\' || c == '/').next().unwrap_or(&path).to_lowercase();
    name.contains("launcher")
}

/// The loader's entry: starts the trainer's thread and returns — everything
/// after runs there, out of the loader's lock.
/// Unique PE export marker so installers can tell bodySOR apart from viseSOR and other mods.
#[unsafe(no_mangle)]
pub extern "C" fn bodysor_mod_id() -> u32 {
    0x6253_4F52
}

/// Marker indicating this v0.11+ SOR proxy automatically loads sibling SOR mods from `mods/`.
#[unsafe(no_mangle)]
pub extern "C" fn sor_sibling_loader_v1() -> u32 {
    1
}

/// Always-on early runtime diagnostic log in `%LOCALAPPDATA%\bodySOR\runtime.log`.
pub(crate) fn runtime_log(msg: &str) {
    let dir = std::env::var_os("LOCALAPPDATA")
        .map(|d| std::path::PathBuf::from(d).join("bodySOR"))
        .unwrap_or_else(|| std::env::temp_dir().join("bodySOR"));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("runtime.log");
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        use std::io::Write;
        let _ = writeln!(f, "[{ts}] {msg}");
    }
}

/// Returns the full path of this loaded DLL module.
pub(crate) fn current_module_path() -> Option<std::path::PathBuf> {
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        GetModuleFileNameW, GetModuleHandleExW,
    };
    let mut me = std::ptr::null_mut();
    let ok = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            bodysor_mod_id as *const u16,
            &mut me,
        )
    };
    if ok == 0 || me.is_null() {
        return None;
    }
    let mut buf = [0u16; 1024];
    let len = unsafe { GetModuleFileNameW(me, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if len == 0 || len >= buf.len() {
        return None;
    }
    Some(std::path::PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

/// True if `path` is a SOR DLL (ours, viseSOR, or a legacy dual-proxy SOR build).
/// Used to prevent `*.orig.dll` proxy chain-loading from recursing into a SOR DLL.
pub(crate) fn is_any_sor_binary(path: &std::path::Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    has(b"bodysor_mod_id")
        || has(b"visesor_mod_id")
        || has(b"sor_sibling_loader_v1")
        || (has(b"timeBeginPeriod") && has(b"GetFileVersionInfoW"))
}

/// Loads sibling `mods\viseSOR.dll` if present beside the game exe so both SOR mods
/// always run when this DLL is loaded as the game's `winmm.dll` or `version.dll` proxy.
fn load_sibling_sor_mods() {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::LibraryLoader::{LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    let Some(me) = current_module_path() else {
        runtime_log("sibling: could not resolve current_module_path");
        return;
    };
    let Some(dir) = me.parent() else { return };
    // If loaded as an .asi plugin from plugins/, the ASI loader loads sibling plugins directly.
    if dir
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("plugins"))
    {
        runtime_log("sibling: loaded via plugins/ ASI loader — skipping proxy sibling load");
        return;
    }
    let game_root = if dir
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("bodySOR") || n.to_string_lossy().eq_ignore_ascii_case("mods"))
    {
        dir.parent().unwrap_or(dir)
    } else {
        dir
    };
    let sibling = game_root.join("viseSOR").join("viseSOR.dll");
    if !sibling.is_file() {
        runtime_log(&format!("sibling: {} not present", sibling.display()));
        return;
    }
    let wide: Vec<u16> = sibling
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let h = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
    if h.is_null() {
        let err = unsafe { GetLastError() };
        runtime_log(&format!("sibling: LoadLibraryExW({}) FAILED err={err}", sibling.display()));
    } else {
        runtime_log(&format!("sibling: LoadLibraryExW({}) OK handle={h:?}", sibling.display()));
    }
}

#[unsafe(no_mangle)]
#[cfg(not(feature = "winmac-native"))]
pub unsafe extern "system" fn DllMain(
    _instance: HINSTANCE,
    reason: u32,
    _reserved: *mut std::ffi::c_void,
) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        // Nothing that touches the loader may run here: the winmm face
        // resolves its forwards lazily on their first call, outside the
        // loader's lock — a LoadLibraryW in DllMain can deadlock the host.
        let _ = std::thread::Builder::new()
            .name("CptnTrainer-trainer".into())
            .spawn(|| {
                // The winmm forwards resolve here, right away, outside the
                // loader's lock: the lazy backstop in the stubs then never
                // fires in practice — the table is full long before the
                // host's first winmm call. It is a no-op when this copy is
                // not the winmm face.
                winmm_proxy::resolve();
                // A launcher is never the game: however the dll got loaded
                // here — a mods chain, a manual inject — the trainer stays
                // asleep in it. (The winmm face keeps serving its forwards:
                // they resolve lazily, the host loses nothing.)
                let pid = unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessId() };
                let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
                let dll = current_module_path().map(|p| p.display().to_string()).unwrap_or_default();
                runtime_log(&format!("startup: pid={pid} exe={exe} dll={dll}"));
                if host_is_launcher() {
                    runtime_log("host is a launcher — staying asleep");
                    overlay::log("host is a launcher — the trainer stays asleep");
                    return;
                }
                // One trainer per process: the mods-folder load and a manual
                // inject would otherwise both live in the same game — the
                // first copy holds the mutex, every later one bows out. The
                // handle is kept in GUARD and closed on the unload path,
                // just before FreeLibraryAndExitThread — never after it,
                // since that call does not return.
                use windows_sys::Win32::Foundation::GetLastError;
                use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};
                let name: Vec<u16> = format!("Local\\bodySOR-running-{}\0", unsafe {
                    GetCurrentProcessId()
                })
                .encode_utf16()
                .collect();
                let held = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
                if held.is_null() || unsafe { GetLastError() } == 183 {
                    runtime_log("guard mutex already held — backing out (sibling check still runs)");
                    load_sibling_sor_mods();
                    return;
                }
                GUARD.store(held as usize, std::sync::atomic::Ordering::Relaxed);
                runtime_log("guard mutex acquired — loading sibling SOR mods and starting overlay::run()");
                load_sibling_sor_mods();
                // This run's session in the log, before its first line.
                cptn_trainer_menu::logfile::begin_session();
                // Coexistence: bodySOR never touches viseSOR or VISE plugins.
                overlay::run();
                // The unload path never comes back here (it exits the
                // thread with the module, closing the guard just before).
                // A run that ends otherwise — the trainer staying loaded
                // inert — keeps the guard held: as long as the module is
                // resident, a second copy must not start.
            });
    }
    1
}
