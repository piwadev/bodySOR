//! Standalone GDI layered overlay window for bodySOR.
//! Uses unique window class "bodySOR_Overlay_Class" and title "bodySOR Overlay"
//! so it never collides with viseSOR's overlay window.

use crate::{debug_report, game::GameBridge, hooks};
use bodysor_core::catalog::Catalog;
use bodysor_core::render::{render_ui, Canvas};
use bodysor_core::storage::{default_state_path, load_state, save_state, try_auto_migrate_visesor};
use bodysor_core::ui::{GameCommand, MainTab, UiApp};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetSystemMetrics,
    PeekMessageW, RegisterClassW, ShowWindow, TranslateMessage, UpdateLayeredWindow, MSG,
    PM_REMOVE, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, msg, wp, lp)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct LayeredSurface {
    hwnd: HWND,
    dc: HDC,
    bmp: HBITMAP,
    bits: *mut u8,
    w: i32,
    h: i32,
}

impl LayeredSurface {
    unsafe fn new(w: i32, h: i32) -> Option<Self> {
        let hinst = GetModuleHandleW(std::ptr::null());
        let cls = wide("bodySOR_Overlay_Class");
        let title = wide("bodySOR Overlay");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: cls.as_ptr(),
        };
        RegisterClassW(&wc);

        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let hwnd = CreateWindowExW(
            ex,
            cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            w,
            h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return None;
        }

        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [std::mem::zeroed()],
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(dc);
            DestroyWindow(hwnd);
            return None;
        }
        SelectObject(dc, bmp as _);
        Some(Self {
            hwnd,
            dc,
            bmp,
            bits: bits as *mut u8,
            w,
            h,
        })
    }

    unsafe fn present(&self, rgba: &[u8]) {
        // Convert RGBA -> premultiplied BGRA for UpdateLayeredWindow
        let dst = core::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize);
        for (src_px, dst_px) in rgba.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            let a = src_px[3] as u32;
            dst_px[0] = ((src_px[2] as u32 * a) / 255) as u8;
            dst_px[1] = ((src_px[1] as u32 * a) / 255) as u8;
            dst_px[2] = ((src_px[0] as u32 * a) / 255) as u8;
            dst_px[3] = src_px[3];
        }
        let pt_dst = POINT { x: 0, y: 0 };
        let pt_src = POINT { x: 0, y: 0 };
        let sz = SIZE { cx: self.w, cy: self.h };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            self.hwnd,
            std::ptr::null_mut(),
            &pt_dst,
            &sz,
            self.dc,
            &pt_src,
            0,
            &blend,
            ULW_ALPHA,
        );
    }
}

impl Drop for LayeredSurface {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.bmp as _);
            DeleteDC(self.dc);
            DestroyWindow(self.hwnd);
        }
    }
}

pub fn run() {
    let mut catalog = Catalog::load();
    let state_path = default_state_path();
    let mut state = load_state(&state_path, &mut catalog);
    if let Some(rep) = try_auto_migrate_visesor(&mut state) {
        debug_report::log(&format!(
            "Migrated viseSOR bodyshape: jason={} lucia={}",
            rep.jason_controls, rep.lucia_controls
        ));
        let _ = save_state(&state, &state_path);
    }

    hooks::set_open_vk(state.settings.open_key);
    hooks::start_input_hook();

    let mut bridge = GameBridge::init();
    let mut ui = UiApp::new();
    let start = Instant::now();

    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1280);
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(720);
    let surface = unsafe { LayeredSurface::new(screen_w, screen_h) };
    let mut canvas = Canvas::new(screen_w as u32, screen_h as u32);

    if state.settings.auto_apply_on_enter {
        bridge.dispatch(GameCommand::ApplyWornLook, &state);
        bridge.dispatch(GameCommand::ApplyBodyAndFace, &state);
    }

    loop {
        let now_ms = start.elapsed().as_millis() as u64;

        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        if hooks::take_report_request() {
            if let Some(p) = debug_report::write_debug_report(&bridge.status_report()) {
                ui.set_toast(format!("Debug report written: {p}"), now_ms);
            }
        }

        if hooks::take_toggle_request() {
            ui.toggle_open(&state, now_ms);
            hooks::set_menu_open(ui.open);
            if let Some(ref s) = surface {
                unsafe { ShowWindow(s.hwnd, if ui.open { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
            }
        }

        if ui.open {
            for vk in hooks::drain_keys() {
                match vk {
                    0x26 => ui.move_selection(-1, &state, &catalog, now_ms), // Up
                    0x28 => ui.move_selection(1, &state, &catalog, now_ms),  // Down
                    0x25 => ui.adjust_slider(&mut state, -1.0),              // Left
                    0x27 => ui.adjust_slider(&mut state, 1.0),               // Right
                    0x0D => ui.confirm(&mut state, &mut catalog, now_ms),    // Enter
                    0x1B | 0x08 => ui.cancel_or_back(now_ms),                // Esc / Backspace
                    0x09 => {
                        // Tab cycles main categories
                        let cur = MainTab::ALL.iter().position(|&t| t == ui.tab).unwrap_or(0);
                        ui.switch_tab(MainTab::ALL[(cur + 1) % MainTab::ALL.len()]);
                    }
                    0x51 => ui.rotate_camera(-15.0, &state), // Q
                    0x45 => ui.rotate_camera(15.0, &state),  // E
                    _ => {}
                }
            }
            ui.tick(&state, now_ms);
        }

        let cmds: Vec<GameCommand> = ui.pending_commands.drain(..).collect();
        for cmd in cmds {
            if matches!(cmd, GameCommand::SaveState) {
                let _ = save_state(&state, &state_path);
            } else {
                bridge.dispatch(cmd, &state);
            }
        }

        if ui.open && ui.dirty {
            render_ui(&mut canvas, &ui, &state, &catalog, false);
            if let Some(ref s) = surface {
                unsafe { s.present(&canvas.rgba) };
            }
            ui.dirty = false;
        }

        std::thread::sleep(Duration::from_millis(16));
    }
}
