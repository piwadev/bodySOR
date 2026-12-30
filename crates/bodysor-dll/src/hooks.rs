//! Coexistence-safe input hooks for bodySOR.
//! - Uses WH_KEYBOARD_LL / WH_MOUSE_LL which natively chain via CallNextHookEx.
//! - Only swallows input while bodySOR's own menu is open (never blocks viseSOR's F4).
//! - IAT patching saves the PREVIOUS slot value (not GetProcAddress), so if viseSOR
//!   already patched GetAsyncKeyState / XInputGetState / SetCursorPos, bodySOR chains
//!   through viseSOR's detour instead of bypassing it!

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HC_ACTION, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

static MENU_OPEN: AtomicBool = AtomicBool::new(false);
static OPEN_VK: AtomicUsize = AtomicUsize::new(0x72); // VK_F3
static TOGGLE_REQUESTED: AtomicBool = AtomicBool::new(false);
static REPORT_REQUESTED: AtomicBool = AtomicBool::new(false);
static HOOK_THREAD_ID: AtomicUsize = AtomicUsize::new(0);
static KB_HOOK: AtomicUsize = AtomicUsize::new(0);
static KEY_QUEUE: Mutex<Vec<u32>> = Mutex::new(Vec::new());

pub fn set_menu_open(open: bool) {
    MENU_OPEN.store(open, Ordering::Relaxed);
}

pub fn set_open_vk(vk: u32) {
    OPEN_VK.store(vk as usize, Ordering::Relaxed);
}

pub fn take_toggle_request() -> bool {
    TOGGLE_REQUESTED.swap(false, Ordering::Relaxed)
}

pub fn take_report_request() -> bool {
    REPORT_REQUESTED.swap(false, Ordering::Relaxed)
}

pub fn drain_keys() -> Vec<u32> {
    if let Ok(mut q) = KEY_QUEUE.lock() {
        std::mem::take(&mut *q)
    } else {
        Vec::new()
    }
}

unsafe extern "system" fn kb_ll_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && (wparam == WM_KEYDOWN as usize || wparam == WM_SYSKEYDOWN as usize) {
        let info = &*(lparam as *const KBDLLHOOKSTRUCT);
        let vk = info.vkCode;
        let open_vk = OPEN_VK.load(Ordering::Relaxed) as u32;

        // Ctrl+Shift+F9 -> bodySOR debug report (never clashes with viseSOR's Ctrl+Shift+F10)
        if vk == 0x78 {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
            let ctrl = (GetAsyncKeyState(0x11) as u16 & 0x8000) != 0;
            let shift = (GetAsyncKeyState(0x10) as u16 & 0x8000) != 0;
            if ctrl && shift {
                REPORT_REQUESTED.store(true, Ordering::Relaxed);
                return 1;
            }
        }

        if vk == open_vk {
            TOGGLE_REQUESTED.store(true, Ordering::Relaxed);
            return 1;
        }

        if MENU_OPEN.load(Ordering::Relaxed) {
            // Only swallow bodySOR navigation keys while bodySOR is open.
            // Never swallow F4 (viseSOR default) so viseSOR can still toggle cleanly.
            let is_nav = matches!(
                vk,
                0x0D | 0x1B | 0x08 | 0x09 | 0x25..=0x28 | 0x51 | 0x45 | 0x21 | 0x22
            );
            if is_nav {
                if let Ok(mut q) = KEY_QUEUE.lock() {
                    if q.len() < 64 {
                        q.push(vk);
                    }
                }
                return 1;
            }
        }
    }
    CallNextHookEx(KB_HOOK.load(Ordering::Relaxed) as _, code, wparam, lparam)
}

pub fn start_input_hook() {
    let _ = std::thread::Builder::new()
        .name("bodySOR-input".into())
        .spawn(|| unsafe {
            use windows_sys::Win32::System::Threading::GetCurrentThreadId;
            HOOK_THREAD_ID.store(GetCurrentThreadId() as usize, Ordering::Relaxed);
            let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_ll_proc), std::ptr::null_mut(), 0);
            KB_HOOK.store(h as usize, Ordering::Relaxed);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if !h.is_null() {
                UnhookWindowsHookEx(h);
            }
            KB_HOOK.store(0, Ordering::Relaxed);
        });
}

pub fn stop_input_hook() {
    let tid = HOOK_THREAD_ID.swap(0, Ordering::Relaxed) as u32;
    if tid != 0 {
        unsafe { PostThreadMessageW(tid, WM_QUIT, 0, 0) };
    }
}
