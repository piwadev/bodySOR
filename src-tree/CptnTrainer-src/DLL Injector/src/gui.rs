// bodySOR — standalone Windows trainer loader (built on CptnTrainer, Copyright (C) 2025-2026 CptnMath, AGPL-3.0).
//! Single-page custom-drawn Win32 loader: Installation + Changelog + smart Update banner.

use super::*;
use crate::changelog::{self, Entry, LineKind};
use crate::lang::{self, Lang};
use crate::update;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush,
    DEFAULT_CHARSET, DEFAULT_GUI_FONT, DeleteDC, DeleteObject, EndPaint, FillRect, GetStockObject,
    HDC, HGDIOBJ, InvalidateRect, PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor, SRCCOPY,
    TRANSPARENT, TextOutW, UpdateWindow,
};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[repr(C)]
struct TRACKMOUSEEVENT {
    cbSize: u32,
    dwFlags: u32,
    hwndTrack: HWND,
    dwHoverTime: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn TrackMouseEvent(lpEventTrack: *mut TRACKMOUSEEVENT) -> i32;
}

const WM_MOUSELEAVE: u32 = 0x02A3;

// ---------------------------------------------------------------------
// Layout — logical pixels, scaled by app.scale at paint time.
// ---------------------------------------------------------------------

const W: i32 = 720;
const H: i32 = 680;
const PAD: i32 = 24;

// Header controls
const LANG_X: i32 = PAD;
const LANG_Y: i32 = 22;
const LANG_W: i32 = 82;
const LANG_H: i32 = 30;
const DROP_W: i32 = 160;
const DROP_ROW: i32 = 32;
const DROP_PAD: i32 = 4;
const DROP_TOP: i32 = LANG_Y + LANG_H + 6;

const CHECK_W: i32 = 138;
const CHECK_H: i32 = 30;
const CHECK_X: i32 = W - PAD - CHECK_W;
const CHECK_Y: i32 = 22;

const DBG_W: i32 = 86;
const DBG_H: i32 = 30;
const DBG_X: i32 = CHECK_X - 8 - DBG_W;
const DBG_Y: i32 = 22;

const ZIP_W: i32 = 114;
const ZIP_H: i32 = 30;
const ZIP_X: i32 = DBG_X - 8 - ZIP_W;
const ZIP_Y: i32 = 22;

// Dynamic Update Banner (only shown when a newer release is available)
const UPD_CARD_Y: i32 = 96;
const UPD_CARD_H: i32 = 96;

// Installation card
const INST_CARD_H: i32 = 176;

// Palette (GDI COLORREF is 0x00BBGGRR)
const fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    r | (g << 8) | (b << 16)
}

const WHITE: COLORREF = rgb(244, 248, 252);
const SOFT: COLORREF = rgb(186, 202, 220);
const MUTED: COLORREF = rgb(116, 136, 158);
const CYAN: COLORREF = rgb(34, 211, 238);
const BLUE: COLORREF = rgb(56, 168, 255);
const GREEN: COLORREF = rgb(44, 232, 152);
const AMBER: COLORREF = rgb(248, 194, 72);
const RED: COLORREF = rgb(248, 102, 118);

const SEMI: i32 = 600;
const BOLD: i32 = 700;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Neutral,
    Ok,
    Err,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hover {
    None,
    Lang,
    Drop(usize),
    DebugBtn,
    CheckBtn,
    ZipBtn,
    UpdateBigBtn,
    InstallBtn,
    BrowseBtn,
    UninstallBtn,
}

const FADE_COUNT: usize = 7;
const FADE_LANG: usize = 0;
const FADE_DEBUG: usize = 1;
const FADE_CHECK: usize = 2;
const FADE_ZIP: usize = 3;
const FADE_UPDATE_BIG: usize = 4;
const FADE_INSTALL: usize = 5;
const FADE_UNINSTALL: usize = 6;

enum Updated {
    Checked(Result<update::Found, String>),
    Installed(Result<std::path::PathBuf, String>),
}

enum InstallMsg {
    Done {
        auto_refresh: bool,
        result: Result<String, String>,
    },
}

struct App {
    hwnd: HWND,
    scale: f32,
    lang_open: bool,
    hover: Hover,
    tracking: bool,
    fades: [f32; FADE_COUNT],
    // Installation state
    install_dir: Option<std::path::PathBuf>,
    outdated: bool,
    install_busy: bool,
    install_status: String,
    install_tone: Tone,
    install_rx: Option<std::sync::mpsc::Receiver<InstallMsg>>,
    // Update state
    update_rx: Option<std::sync::mpsc::Receiver<Updated>>,
    update_ready: Option<update::Release>,
    update_manual_tag: Option<String>,
    update_checked_ok: bool,
    update_status_short: String,
    online_changelog: Option<Entry>,
    // Changelog scroll
    changelog_scroll: usize,
    // Preview override for synthetic update banner
    preview_update_tag: Option<String>,
    preview_update_notes: Vec<String>,
}

impl App {
    fn has_update_banner(&self) -> bool {
        self.update_ready.is_some()
            || self.update_manual_tag.is_some()
            || self.preview_update_tag.is_some()
    }

    fn inst_card_y(&self) -> i32 {
        if self.has_update_banner() {
            UPD_CARD_Y + UPD_CARD_H + 12
        } else {
            96
        }
    }

    fn changelog_card_y(&self) -> i32 {
        self.inst_card_y() + INST_CARD_H + 12
    }

    fn changelog_card_h(&self) -> i32 {
        (H - 18 - self.changelog_card_y()).max(140)
    }

    fn update_big_rect(&self) -> (i32, i32, i32, i32) {
        let bw = 204;
        let bh = 44;
        let bx = W - PAD - 16 - bw;
        let by = UPD_CARD_Y + (UPD_CARD_H - bh) / 2;
        (bx, by, bw, bh)
    }

    fn inst_btn_rects(&self) -> ((i32, i32, i32, i32), (i32, i32, i32, i32), (i32, i32, i32, i32)) {
        let y = self.inst_card_y() + 92;
        let h = 44;
        let x1 = PAD + 16;
        let w1 = 264;
        let x2 = x1 + w1 + 12;
        let w2 = 164;
        let x3 = x2 + w2 + 12;
        let w3 = (W - PAD - 16) - x3;
        ((x1, y, w1, h), (x2, y, w2, h), (x3, y, w3, h))
    }
}

// ---------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------

pub fn run() {
    update::cleanup();
    unsafe {
        let instance = GetModuleHandleW(null_mut());
        let class_name = wide("bodySOR_Loader_v1");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: LoadIconW(instance, 1 as *const u16),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null_mut(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let scale = screen_scale();
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: px(scale, W),
            bottom: px(scale, H),
        };
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        AdjustWindowRect(&mut rect, style, 0);
        let win_w = rect.right - rect.left;
        let win_h = rect.bottom - rect.top;
        let sx = (GetSystemMetrics(SM_CXSCREEN) - win_w) / 2;
        let sy = (GetSystemMetrics(SM_CYSCREEN) - win_h) / 2;

        let dir = installed_dir();
        let outdated = dir.as_deref().is_some_and(install_outdated);
        let mut app = Box::new(App {
            hwnd: null_mut(),
            scale,
            lang_open: false,
            hover: Hover::None,
            tracking: false,
            fades: [0.0; FADE_COUNT],
            install_dir: dir.clone(),
            outdated,
            install_busy: false,
            install_status: if let Some(ref d) = dir {
                if outdated {
                    format!("Refreshing installed trainer DLL to {}…", update::VERSION)
                } else {
                    format!("Ready in {} — press F8 (or RB + A) in game.", shorten(&d.display().to_string(), 46))
                }
            } else {
                "Pick your game folder (e.g. vodka-continued) to install bodySOR.".into()
            },
            install_tone: if dir.is_some() && !outdated { Tone::Ok } else { Tone::Neutral },
            install_rx: None,
            update_rx: None,
            update_ready: None,
            update_manual_tag: None,
            update_checked_ok: false,
            update_status_short: String::new(),
            online_changelog: None,
            changelog_scroll: 0,
            preview_update_tag: None,
            preview_update_notes: Vec::new(),
        });

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            wide("bodySOR").as_ptr(),
            style,
            sx.max(0),
            sy.max(0),
            win_w,
            win_h,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return;
        }
        app.hwnd = hwnd;

        // Post-update automatic DLL refresh: if an existing install has an older DLL,
        // update it right away so users never stay stuck on the previous version's DLL.
        if let Some(d) = dir {
            if outdated {
                start_install(&mut app, d, true);
            }
        }

        // Background online update check on startup.
        start_update_check(&mut app, true);

        let raw = Box::into_raw(app);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize);
        SetTimer(hwnd, 1, 16, None);
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        KillTimer(hwnd, 1);
        let _ = Box::from_raw(raw);
    }
}

fn start_install(app: &mut App, dir: std::path::PathBuf, auto_refresh: bool) {
    if app.install_busy {
        return;
    }
    app.install_busy = true;
    app.install_tone = Tone::Neutral;
    app.install_status = if auto_refresh {
        format!("Updating installed trainer DLL to {}…", update::VERSION)
    } else {
        "Installing bodySOR…".into()
    };
    let (tx, rx) = std::sync::mpsc::channel();
    app.install_rx = Some(rx);
    std::thread::spawn(move || {
        let result = install_in(&dir);
        let _ = tx.send(InstallMsg::Done { auto_refresh, result });
    });
}

fn start_uninstall(app: &mut App) {
    if app.install_busy {
        return;
    }
    app.install_busy = true;
    app.install_tone = Tone::Neutral;
    app.install_status = "Removing bodySOR from the game folder…".into();
    let (tx, rx) = std::sync::mpsc::channel();
    app.install_rx = Some(rx);
    std::thread::spawn(move || {
        let result = uninstall();
        let _ = tx.send(InstallMsg::Done {
            auto_refresh: false,
            result,
        });
    });
}

fn start_update_check(app: &mut App, silent: bool) {
    if app.update_rx.is_some() {
        return;
    }
    if !silent {
        app.update_status_short = "Checking…".into();
    }
    let (tx, rx) = std::sync::mpsc::channel();
    app.update_rx = Some(rx);
    std::thread::spawn(move || {
        let _ = tx.send(Updated::Checked(update::check()));
    });
}

fn start_update_install(app: &mut App, release: update::Release) {
    if app.update_rx.is_some() {
        return;
    }
    app.update_status_short = format!("Downloading {}…", release.tag);
    app.install_status = format!("Downloading and verifying {}…", release.tag);
    app.install_tone = Tone::Neutral;
    let (tx, rx) = std::sync::mpsc::channel();
    app.update_rx = Some(rx);
    std::thread::spawn(move || {
        let _ = tx.send(Updated::Installed(update::install(&release)));
    });
}

fn start_zip_install(app: &mut App, path: std::path::PathBuf) {
    if app.update_rx.is_some() {
        return;
    }
    app.update_status_short = "Installing zip…".into();
    app.install_status = "Verifying update package…".into();
    app.install_tone = Tone::Neutral;
    let (tx, rx) = std::sync::mpsc::channel();
    app.update_rx = Some(rx);
    std::thread::spawn(move || {
        let _ = tx.send(Updated::Installed(update::install_from_zip(&path)));
    });
}

unsafe fn drain_workers(hwnd: HWND, app: &mut App) -> bool {
    let mut dirty = false;
    if let Some(rx) = &app.install_rx {
        if let Ok(InstallMsg::Done { auto_refresh, result }) = rx.try_recv() {
            app.install_rx = None;
            app.install_busy = false;
            app.install_dir = installed_dir();
            app.outdated = app.install_dir.as_deref().is_some_and(install_outdated);
            match result {
                Ok(msg) => {
                    app.install_tone = Tone::Ok;
                    app.install_status = if auto_refresh {
                        format!(
                            "Installed trainer automatically updated to {} — press F8 in game.",
                            update::VERSION
                        )
                    } else {
                        msg
                    };
                }
                Err(why) => {
                    app.install_tone = Tone::Err;
                    app.install_status = if auto_refresh {
                        format!(
                            "Loader is {}, DLL refresh failed ({why}). Click Update Trainer.",
                            update::VERSION
                        )
                    } else {
                        why
                    };
                }
            }
            dirty = true;
        }
    }

    if let Some(rx) = &app.update_rx {
        if let Ok(msg) = rx.try_recv() {
            app.update_rx = None;
            dirty = true;
            match msg {
                Updated::Checked(Ok(update::Found::UpToDate)) => {
                    app.update_ready = None;
                    app.update_manual_tag = None;
                    app.online_changelog = None;
                    app.update_checked_ok = true;
                    app.update_status_short = "Up to date".into();
                }
                Updated::Checked(Ok(update::Found::NotConnected)) => {
                    app.update_ready = None;
                    app.update_manual_tag = None;
                    app.update_checked_ok = false;
                    app.update_status_short = "Offline".into();
                }
                Updated::Checked(Ok(update::Found::Ready(rel))) => {
                    let parsed = changelog::parse(&format!("## {}\n{}", rel.tag, rel.notes));
                    app.online_changelog = parsed.into_iter().next();
                    app.update_status_short = format!("{} available", rel.tag);
                    app.update_manual_tag = None;
                    app.update_ready = Some(rel);
                }
                Updated::Checked(Ok(update::Found::Manual(tag))) => {
                    app.update_ready = None;
                    app.update_manual_tag = Some(tag.clone());
                    app.update_status_short = format!("{tag} available");
                }
                Updated::Checked(Err(why)) => {
                    app.update_checked_ok = false;
                    app.update_status_short = "Check failed".into();
                    log_line(&format!("update check failed: {why}"));
                }
                Updated::Installed(Ok(exe)) => {
                    ask_box(
                        hwnd,
                        "Updated to the new version. bodySOR will now restart and refresh your installed trainer.",
                        false,
                    );
                    let _ = std::process::Command::new(&exe).spawn();
                    PostQuitMessage(0);
                }
                Updated::Installed(Err(why)) => {
                    app.update_status_short = "Update failed".into();
                    app.install_tone = Tone::Err;
                    app.install_status = format!("Update failed: {why}");
                }
            }
        }
    }
    dirty
}

// ---------------------------------------------------------------------
// Window procedure
// ---------------------------------------------------------------------

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let app = &mut *ptr;
    match msg {
        WM_TIMER => {
            let mut dirty = drain_workers(hwnd, app);
            let targets = [
                app.hover == Hover::Lang || app.lang_open,
                app.hover == Hover::DebugBtn,
                app.hover == Hover::CheckBtn,
                app.hover == Hover::ZipBtn,
                app.hover == Hover::UpdateBigBtn,
                app.hover == Hover::InstallBtn,
                app.hover == Hover::UninstallBtn,
            ];
            for i in 0..FADE_COUNT {
                let goal = if targets[i] { 1.0 } else { 0.0 };
                let diff = goal - app.fades[i];
                if diff.abs() > 0.01 {
                    app.fades[i] = (app.fades[i] + diff * 0.25).clamp(0.0, 1.0);
                    dirty = true;
                } else if app.fades[i] != goal {
                    app.fades[i] = goal;
                    dirty = true;
                }
            }
            if dirty {
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_MOUSEMOVE => {
            let lx = ((lp & 0xFFFF) as i16 as f32 / app.scale).round() as i32;
            let ly = (((lp >> 16) & 0xFFFF) as i16 as f32 / app.scale).round() as i32;
            let next = hit_test(app, lx, ly);
            if next != app.hover {
                app.hover = next;
                let hand = next != Hover::None;
                SetCursor(LoadCursorW(null_mut(), if hand { IDC_HAND } else { IDC_ARROW }));
                InvalidateRect(hwnd, null_mut(), 0);
            }
            if !app.tracking {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: 0x2,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
                app.tracking = true;
            }
            0
        }
        WM_MOUSELEAVE => {
            app.tracking = false;
            if app.hover != Hover::None {
                app.hover = Hover::None;
                SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) as i16) as i32;
            let entries = all_changelog_entries(app);
            let lines = changelog::display_lines(&entries);
            let shown = changelog_visible_rows(app);
            let max_scroll = lines.len().saturating_sub(shown.max(1));
            if delta > 0 {
                app.changelog_scroll = app.changelog_scroll.saturating_sub(3);
            } else {
                app.changelog_scroll = (app.changelog_scroll + 3).min(max_scroll);
            }
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        WM_LBUTTONDOWN => {
            let lx = ((lp & 0xFFFF) as i16 as f32 / app.scale).round() as i32;
            let ly = (((lp >> 16) & 0xFFFF) as i16 as f32 / app.scale).round() as i32;
            let zone = hit_test(app, lx, ly);
            if app.lang_open {
                if let Hover::Drop(i) = zone {
                    if i < lang::COUNT { 
                        lang::set_index(i);
                    }
                    app.lang_open = false;
                    InvalidateRect(hwnd, null_mut(), 0);
                    return 0;
                }
                if zone != Hover::Lang {
                    app.lang_open = false;
                    InvalidateRect(hwnd, null_mut(), 0);
                    return 0;
                }
            }
            match zone {
                Hover::Lang => {
                    app.lang_open = !app.lang_open;
                    InvalidateRect(hwnd, null_mut(), 0);
                }
                Hover::DebugBtn => {
                    save_loader_debug_report(hwnd, app);
                }
                Hover::CheckBtn => {
                    start_update_check(app, false);
                    InvalidateRect(hwnd, null_mut(), 0);
                }
                Hover::ZipBtn => {
                    if let Some(zip_path) = pick_update_zip(hwnd) {
                        start_zip_install(app, zip_path);
                        InvalidateRect(hwnd, null_mut(), 0);
                    }
                }
                Hover::UpdateBigBtn => {
                    if let Some(rel) = app.update_ready.take() {
                        let tag = rel.tag.clone();
                        if ask_box(
                            hwnd,
                            &format!("Download and install bodySOR {tag} now? The loader will restart automatically."),
                            true,
                        ) {
                            start_update_install(app, rel);
                        } else {
                            app.update_ready = Some(rel);
                        }
                        InvalidateRect(hwnd, null_mut(), 0);
                    } else if app.update_manual_tag.is_some() {
                        let url = update::page_url();
                        if !url.is_empty() {
                            open_url(&url);
                        }
                    }
                }
                Hover::InstallBtn => {
                    let chosen = match &app.install_dir {
                        Some(d) => Some(d.clone()),
                        None => pick_folder(hwnd),
                    };
                    if let Some(d) = chosen {
                        start_install(app, d, false);
                        InvalidateRect(hwnd, null_mut(), 0);
                    }
                }
                Hover::BrowseBtn => {
                    if let Some(d) = pick_folder(hwnd) {
                        start_install(app, d, false);
                        InvalidateRect(hwnd, null_mut(), 0);
                    }
                }
                Hover::UninstallBtn => {
                    if app.install_dir.is_some()
                        && ask_box(hwnd, "Remove bodySOR from the installed game folder?", true)
                    {
                        start_uninstall(app);
                        InvalidateRect(hwnd, null_mut(), 0);
                    }
                }
                _ => {}
            }
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut client: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut client);
            let w = (client.right - client.left).max(1);
            let h = (client.bottom - client.top).max(1);
            if let Some((mem, bmp, _bits)) = paint_to_dib(dc, w, h, app.scale, app) {
                gdi::BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
                DeleteObject(bmp as HGDIOBJ);
                DeleteDC(mem);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn in_rect(x: i32, y: i32, rx: i32, ry: i32, rw: i32, rh: i32) -> bool {
    x >= rx && x < rx + rw && y >= ry && y < ry + rh
}

fn hit_test(app: &App, x: i32, y: i32) -> Hover {
    if app.lang_open {
        let dh = lang::COUNT as i32 * DROP_ROW + DROP_PAD * 2;
        if in_rect(x, y, LANG_X, DROP_TOP, DROP_W, dh) {
            let idx = ((y - DROP_TOP - DROP_PAD) / DROP_ROW).max(0) as usize;
            if idx < lang::COUNT {
                return Hover::Drop(idx);
            }
        }
    }
    if in_rect(x, y, LANG_X, LANG_Y, LANG_W, LANG_H) {
        return Hover::Lang;
    }
    if in_rect(x, y, DBG_X, DBG_Y, DBG_W, DBG_H) {
        return Hover::DebugBtn;
    }
    if in_rect(x, y, CHECK_X, CHECK_Y, CHECK_W, CHECK_H) {
        return Hover::CheckBtn;
    }
    if in_rect(x, y, ZIP_X, ZIP_Y, ZIP_W, ZIP_H) {
        return Hover::ZipBtn;
    }
    if app.has_update_banner() {
        let (ux, uy, uw, uh) = app.update_big_rect();
        if in_rect(x, y, ux, uy, uw, uh) {
            return Hover::UpdateBigBtn;
        }
    }
    let ((x1, y1, w1, h1), (x2, y2, w2, h2), (x3, y3, w3, h3)) = app.inst_btn_rects();
    if in_rect(x, y, x1, y1, w1, h1) {
        return Hover::InstallBtn;
    }
    if in_rect(x, y, x2, y2, w2, h2) {
        return Hover::BrowseBtn;
    }
    if app.install_dir.is_some() && in_rect(x, y, x3, y3, w3, h3) {
        return Hover::UninstallBtn;
    }
    Hover::None
}

// ---------------------------------------------------------------------
// 32-bit BGRA DIB Canvas (smooth cyan glows, diagonal streaks, glass panels)
// ---------------------------------------------------------------------

struct Canvas<'a> {
    w: i32,
    h: i32,
    px: &'a mut [u8], // BGRA top-down
}

impl<'a> Canvas<'a> {
    fn blend_px(&mut self, x: i32, y: i32, r: u8, g: u8, b: u8, a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a <= 0.001 {
            return;
        }
        let a = a.clamp(0.0, 1.0);
        let idx = ((y * self.w + x) * 4) as usize;
        let inv = 1.0 - a;
        self.px[idx] = (self.px[idx] as f32 * inv + b as f32 * a).round() as u8;
        self.px[idx + 1] = (self.px[idx + 1] as f32 * inv + g as f32 * a).round() as u8;
        self.px[idx + 2] = (self.px[idx + 2] as f32 * inv + r as f32 * a).round() as u8;
        self.px[idx + 3] = 255;
    }

    fn add_px(&mut self, x: i32, y: i32, r: f32, g: f32, b: f32, a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a <= 0.001 {
            return;
        }
        let idx = ((y * self.w + x) * 4) as usize;
        self.px[idx] = (self.px[idx] as f32 + b * a).min(255.0) as u8;
        self.px[idx + 1] = (self.px[idx + 1] as f32 + g * a).min(255.0) as u8;
        self.px[idx + 2] = (self.px[idx + 2] as f32 + r * a).min(255.0) as u8;
    }

    fn fill_backdrop(&mut self) {
        let wf = self.w.max(1) as f32;
        let hf = self.h.max(1) as f32;
        for y in 0..self.h {
            let ny = y as f32 / hf;
            for x in 0..self.w {
                let nx = x as f32 / wf;
                // Base near-black obsidian gradient
                let mut r = 5.0 + 3.0 * (1.0 - ny);
                let mut g = 9.0 + 6.0 * (1.0 - ny);
                let mut b = 14.0 + 9.0 * (1.0 - ny);

                // Soft cyan ambient bloom top-left & bottom-right
                let d1 = ((nx - 0.14).powi(2) * 1.4 + (ny - 0.08).powi(2) * 2.2).sqrt();
                let g1 = (1.0 - d1 * 1.8).max(0.0).powi(2);
                r += 10.0 * g1;
                g += 54.0 * g1;
                b += 74.0 * g1;

                let d2 = ((nx - 0.90).powi(2) * 1.5 + (ny - 0.88).powi(2) * 2.0).sqrt();
                let g2 = (1.0 - d2 * 1.9).max(0.0).powi(2);
                r += 8.0 * g2;
                g += 40.0 * g2;
                b += 64.0 * g2;

                // Diagonal cyan light kept to the corners and edges, so the
                // wordmark, version and cards stay clear.
                let edge = |v: f32, a: f32, b: f32| -> f32 {
                    if v < a { 1.0 } else if v > b { 0.0 } else { let t = (v - a) / (b - a); 1.0 - t * t * (3.0 - 2.0 * t) }
                };
                let left_band = edge(nx, 0.10, 0.24);
                let right_band = 1.0 - edge(nx, 0.80, 0.94);
                let top_band = edge(ny, 0.0, 0.16) * edge(nx, 0.0, 0.30);
                let bot_band = (1.0 - edge(ny, 0.86, 1.0)) * (1.0 - edge(nx, 0.62, 0.80));
                let corner = (left_band).max(right_band).max(top_band * 0.6).max(bot_band);
                let diag1 = (nx * 0.62 + ny * 0.78 - 0.10).abs();
                let s1 = (1.0 - diag1 * 18.0).max(0.0).powi(2);
                let diag2 = (nx * 0.62 + ny * 0.78 - 1.02).abs();
                let s2 = (1.0 - diag2 * 14.0).max(0.0).powi(2);
                let streak = (s1 * 0.55 + s2 * 0.6) * corner;
                r += 18.0 * streak;
                g += 140.0 * streak;
                b += 180.0 * streak;

                // Soft curved light arc sweeping the top-left corner.
                let arc = (((nx + 0.05).powi(2) + (ny + 0.10).powi(2)).sqrt() - 0.30).abs();
                let a1 = (1.0 - arc * 26.0).max(0.0).powi(2) * edge(nx, 0.16, 0.34) * 0.0
                    + (1.0 - arc * 26.0).max(0.0).powi(2) * (1.0 - edge(ny, 0.02, 0.22)) * left_band.max(top_band);
                r += 20.0 * a1;
                g += 120.0 * a1;
                b += 160.0 * a1;

                let idx = ((y * self.w + x) * 4) as usize;
                self.px[idx] = b.clamp(0.0, 255.0) as u8;
                self.px[idx + 1] = g.clamp(0.0, 255.0) as u8;
                self.px[idx + 2] = r.clamp(0.0, 255.0) as u8;
                self.px[idx + 3] = 255;
            }
        }
    }

    /// Anti-aliased rounded rectangle with soft outer glow, glassy vertical fill, and crisp border.
    #[allow(clippy::too_many_arguments)]
    fn glow_round_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        fill_top: [u8; 3],
        fill_bot: [u8; 3],
        fill_alpha: f32,
        border: [u8; 3],
        border_w: f32,
        glow: [u8; 3],
        glow_radius: f32,
        glow_strength: f32,
    ) {
        let r = radius.min(w * 0.5).min(h * 0.5);
        let pad = glow_radius.ceil() as i32 + 2;
        let x0 = (x.floor() as i32 - pad).max(0);
        let y0 = (y.floor() as i32 - pad).max(0);
        let x1 = ((x + w).ceil() as i32 + pad).min(self.w - 1);
        let y1 = ((y + h).ceil() as i32 + pad).min(self.h - 1);
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let hx = w * 0.5 - r;
        let hy = h * 0.5 - r;

        for py in y0..=y1 {
            let fy = py as f32 + 0.5;
            let ty = ((fy - y) / h.max(1.0)).clamp(0.0, 1.0);
            let fr = (fill_top[0] as f32 + (fill_bot[0] as f32 - fill_top[0] as f32) * ty) as u8;
            let fg = (fill_top[1] as f32 + (fill_bot[1] as f32 - fill_top[1] as f32) * ty) as u8;
            let fb = (fill_top[2] as f32 + (fill_bot[2] as f32 - fill_top[2] as f32) * ty) as u8;
            for px in x0..=x1 {
                let fx = px as f32 + 0.5;
                let dx = (fx - cx).abs() - hx;
                let dy = (fy - cy).abs() - hy;
                let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;

                if dist > 0.5 && glow_radius > 0.0 && dist < glow_radius {
                    let g = (1.0 - dist / glow_radius).powi(2) * glow_strength;
                    self.add_px(px, py, glow[0] as f32, glow[1] as f32, glow[2] as f32, g);
                } else if dist <= 0.5 {
                    let cov = (0.5 - dist).clamp(0.0, 1.0);
                    // Subtle glassy sheen inside
                    self.blend_px(px, py, fr, fg, fb, cov * fill_alpha);
                    if border_w > 0.0 && dist > -border_w - 0.5 {
                        let bcov = (0.5 - dist).clamp(0.0, 1.0)
                            * (dist + border_w + 0.5).clamp(0.0, 1.0);
                        self.blend_px(px, py, border[0], border[1], border[2], bcov);
                    }
                }
            }
        }
    }

    fn disc_glow(&mut self, cx: f32, cy: f32, r: f32, col: [u8; 3], glow_r: f32) {
        let pad = (r + glow_r).ceil() as i32 + 1;
        let x0 = (cx as i32 - pad).max(0);
        let y0 = (cy as i32 - pad).max(0);
        let x1 = (cx as i32 + pad).min(self.w - 1);
        let y1 = (cy as i32 + pad).min(self.h - 1);
        for py in y0..=y1 {
            for px in x0..=x1 {
                let d = (px as f32 + 0.5 - cx).hypot(py as f32 + 0.5 - cy) - r;
                if d <= 0.5 {
                    self.blend_px(px, py, col[0], col[1], col[2], (0.5 - d).clamp(0.0, 1.0));
                } else if d < glow_r {
                    let g = (1.0 - d / glow_r).powi(2) * 0.55;
                    self.add_px(px, py, col[0] as f32, col[1] as f32, col[2] as f32, g);
                }
            }
        }
    }

    /// The real bodySOR visor emblem, from the menu's own logo masks.
    fn draw_visor_emblem(&mut self, x: f32, y: f32, size: f32) {
        const MARK: &[u8] = include_bytes!("logo_mark.alpha");
        const GLINT: &[u8] = include_bytes!("logo_mark_glint.alpha");
        let (mw, mh) = (128usize, 88usize);
        let h = size;
        let w = size * (mw as f32 / mh as f32);
        // Soft glow behind the emblem.
        self.disc_glow(x + w * 0.5, y + h * 0.5, h * 0.55, [24, 170, 220], h * 0.9);
        let dw = w.ceil() as i32;
        let dh = h.ceil() as i32;
        for dy in 0..dh {
            for dx in 0..dw {
                let sx = ((dx as f32 + 0.5) / w * mw as f32) as usize;
                let sy = ((dy as f32 + 0.5) / h * mh as f32) as usize;
                if sx >= mw || sy >= mh { continue; }
                let a = MARK[sy * mw + sx] as f32 / 255.0;
                let g = GLINT[sy * mw + sx] as f32 / 255.0;
                let px_x = x as i32 + dx;
                let px_y = y as i32 + dy;
                if a > 0.0 {
                    let t = dx as f32 / dw.max(1) as f32;
                    let r = (34.0 + (46.0 - 34.0) * t) as u8;
                    let gg = (211.0 + (155.0 - 211.0) * t) as u8;
                    let b = (238.0 + (255.0 - 238.0) * t) as u8;
                    self.blend_px(px_x, px_y, r, gg, b, a);
                }
                if g > 0.0 {
                    self.blend_px(px_x, px_y, 236, 250, 255, g);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------
// Main paint pipeline (shared by live window AND --preview-dir PNG export)
// ---------------------------------------------------------------------

unsafe fn paint_to_dib(
    ref_dc: HDC,
    w: i32,
    h: i32,
    s: f32,
    app: &App,
) -> Option<(HDC, gdi::HBITMAP, *mut u8)> {
    let mem = CreateCompatibleDC(ref_dc);
    if mem.is_null() {
        return None;
    }
    let mut bmi: gdi::BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = std::mem::size_of::<gdi::BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h; // top-down BGRA
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = gdi::BI_RGB;

    let mut bits: *mut core::ffi::c_void = null_mut();
    let bmp = CreateDIBSection(mem, &bmi, gdi::DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bmp.is_null() || bits.is_null() {
        DeleteDC(mem);
        return None;
    }
    let old_bmp = SelectObject(mem, bmp as HGDIOBJ);
    let slice = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);

    // 1. Software anti-aliased backdrop, diagonal light streaks, glassy panels & glows
    {
        let mut c = Canvas { w, h, px: slice };
        c.fill_backdrop();

        // Top signature cyan beam
        c.glow_round_rect(
            0.0,
            0.0,
            w as f32,
            3.0 * s,
            0.0,
            [34, 211, 238],
            [38, 148, 255],
            1.0,
            [34, 211, 238],
            0.0,
            [34, 211, 238],
            10.0 * s,
            0.35,
        );

        // Header language pill
        let lf = app.fades[FADE_LANG];
        c.glow_round_rect(
            LANG_X as f32 * s,
            LANG_Y as f32 * s,
            LANG_W as f32 * s,
            LANG_H as f32 * s,
            (LANG_H as f32 * 0.5) * s,
            [14, 23, 34],
            [10, 17, 26],
            0.92,
            lerp_rgb([34, 62, 82], [34, 211, 238], lf),
            1.2 * s,
            [34, 211, 238],
            6.0 * s,
            0.22 * lf,
        );



        // Visor emblem beside wordmark
        c.draw_visor_emblem(124.0 * s, 21.0 * s, 24.0 * s);

        // Green live dot beside version/commit
        c.disc_glow(296.0 * s, 57.5 * s, 3.2 * s, [44, 232, 152], 7.0 * s);

        // Secondary header pills: Debug, Check for updates, Install zip
        for &(bx, by, bw, bh, fi) in &[
            (DBG_X, DBG_Y, DBG_W, DBG_H, FADE_DEBUG),
            (CHECK_X, CHECK_Y, CHECK_W, CHECK_H, FADE_CHECK),
            (ZIP_X, ZIP_Y, ZIP_W, ZIP_H, FADE_ZIP),
        ] {
            let f = app.fades[fi];
            c.glow_round_rect(
                bx as f32 * s,
                by as f32 * s,
                bw as f32 * s,
                bh as f32 * s,
                (bh as f32 * 0.5) * s,
                [14, 24, 36],
                [10, 18, 28],
                0.92,
                lerp_rgb([38, 70, 94], [34, 211, 238], f),
                1.2 * s,
                [34, 211, 238],
                8.0 * s,
                0.28 * f,
            );
        }

        // Crisp header pill icons (drawn ON TOP of the pill backgrounds!)
        {
            let iy = (DBG_Y + DBG_H / 2) as f32 * s;
            // Install Zip: cyan archive box with inner bar
            let zx = (ZIP_X + 16) as f32 * s;
            c.glow_round_rect(
                zx - 5.5 * s, iy - 4.2 * s, 11.0 * s, 8.4 * s, 1.8 * s,
                [26, 78, 108], [16, 48, 70], 0.95,
                [130, 236, 255], 1.25 * s,
                [34, 211, 238], 4.0 * s, 0.35,
            );
            c.glow_round_rect(
                zx - 3.2 * s, iy - 1.0 * s, 6.4 * s, 2.0 * s, 0.9 * s,
                [170, 244, 255], [130, 230, 255], 0.95,
                [190, 248, 255], 0.0,
                [34, 211, 238], 0.0, 0.0,
            );
            // Debug: bright cyan info disc with inner highlight dot
            let dx = (DBG_X + 16) as f32 * s;
            c.glow_round_rect(
                dx - 5.0 * s, iy - 5.0 * s, 10.0 * s, 10.0 * s, 5.0 * s,
                [22, 68, 92], [14, 42, 62], 0.95,
                [120, 234, 255], 1.35 * s,
                [34, 211, 238], 4.5 * s, 0.38,
            );
            c.disc_glow(dx, iy, 1.9 * s, [200, 248, 255], 3.0 * s);
            // Check Updates: bright emerald-cyan sync ring with center dot
            let ux = (CHECK_X + 17) as f32 * s;
            c.glow_round_rect(
                ux - 5.0 * s, iy - 5.0 * s, 10.0 * s, 10.0 * s, 5.0 * s,
                [16, 54, 48], [10, 34, 34], 0.90,
                [96, 244, 196], 1.45 * s,
                [44, 232, 152], 4.5 * s, 0.40,
            );
            c.disc_glow(ux, iy, 1.7 * s, [170, 255, 224], 2.5 * s);
        }

        // Dynamic Update Card (ONLY when a newer release is available)
        if app.has_update_banner() {
            c.glow_round_rect(
                PAD as f32 * s,
                UPD_CARD_Y as f32 * s,
                (W - PAD * 2) as f32 * s,
                UPD_CARD_H as f32 * s,
                14.0 * s,
                [12, 30, 44],
                [8, 18, 30],
                0.94,
                [34, 211, 238],
                1.5 * s,
                [34, 211, 238],
                14.0 * s,
                0.34,
            );
            let (ux, uy, uw, uh) = app.update_big_rect();
            let uf = app.fades[FADE_UPDATE_BIG];
            c.glow_round_rect(
                ux as f32 * s,
                uy as f32 * s,
                uw as f32 * s,
                uh as f32 * s,
                (uh as f32 * 0.5) * s,
                lerp_rgb([16, 118, 152], [32, 168, 206], uf),
                lerp_rgb([12, 72, 116], [22, 112, 168], uf),
                0.98,
                [72, 232, 250],
                1.8 * s,
                [34, 211, 238],
                16.0 * s,
                0.48 + 0.16 * uf,
            );
        }

        // Installation Card
        let iy = app.inst_card_y();
        c.glow_round_rect(
            PAD as f32 * s,
            iy as f32 * s,
            (W - PAD * 2) as f32 * s,
            INST_CARD_H as f32 * s,
            14.0 * s,
            [11, 20, 31],
            [8, 14, 22],
            0.94,
            [28, 124, 158],
            1.3 * s,
            [24, 180, 220],
            11.0 * s,
            0.22,
        );
        // Cyan accent bar beside INSTALLATION heading
        c.glow_round_rect(
            (PAD + 16) as f32 * s,
            (iy + 17) as f32 * s,
            3.5 * s,
            16.0 * s,
            2.0 * s,
            [34, 211, 238],
            [38, 148, 255],
            1.0,
            [34, 211, 238],
            0.0,
            [34, 211, 238],
            6.0 * s,
            0.40,
        );
        // Status pill top-right inside Installation card
        let pill_w = 188;
        let pill_x = W - PAD - 16 - pill_w;
        let pill_y = iy + 13;
        let dot_col = if app.install_dir.is_some() && !app.outdated {
            [44, 232, 152]
        } else if app.outdated {
            [34, 211, 238]
        } else {
            [116, 136, 158]
        };
        c.glow_round_rect(
            pill_x as f32 * s,
            pill_y as f32 * s,
            pill_w as f32 * s,
            24.0 * s,
            12.0 * s,
            [14, 26, 38],
            [10, 19, 29],
            0.95,
            lerp_rgb([34, 62, 82], dot_col, 0.45),
            1.0 * s,
            dot_col,
            5.0 * s,
            0.16,
        );
        c.disc_glow((pill_x + 14) as f32 * s, (pill_y + 12) as f32 * s, 3.3 * s, dot_col, 5.5 * s);

        // Folder path inset box
        c.glow_round_rect(
            (PAD + 16) as f32 * s,
            (iy + 46) as f32 * s,
            (W - PAD * 2 - 32) as f32 * s,
            34.0 * s,
            9.0 * s,
            [7, 13, 21],
            [6, 11, 18],
            0.96,
            [24, 54, 74],
            1.0 * s,
            [34, 211, 238],
            0.0,
            0.0,
        );

        // Installation action buttons
        let ((x1, y1, w1, h1), (x2, y2, w2, h2), (x3, y3, w3, h3)) = app.inst_btn_rects();
        let inf = app.fades[FADE_INSTALL];
        // Large glowing primary action pill
        c.glow_round_rect(
            x1 as f32 * s,
            y1 as f32 * s,
            w1 as f32 * s,
            h1 as f32 * s,
            (h1 as f32 * 0.5) * s,
            lerp_rgb([12, 88, 122], [22, 132, 174], inf),
            lerp_rgb([8, 46, 78], [16, 82, 128], inf),
            0.98,
            [52, 224, 246],
            1.7 * s,
            [34, 211, 238],
            16.0 * s,
            0.42 + 0.18 * inf,
        );
        // Change folder pill
        let bf = if app.hover == Hover::BrowseBtn { 1.0 } else { 0.0 };
        c.glow_round_rect(
            x2 as f32 * s,
            y2 as f32 * s,
            w2 as f32 * s,
            h2 as f32 * s,
            (h2 as f32 * 0.5) * s,
            [14, 24, 36],
            [10, 17, 27],
            0.94,
            lerp_rgb([36, 68, 92], [34, 211, 238], bf),
            1.2 * s,
            [34, 211, 238],
            8.0 * s,
            0.25 * bf,
        );
        // Uninstall pill
        let unf = if app.install_dir.is_some() { app.fades[FADE_UNINSTALL] } else { 0.0 };
        c.glow_round_rect(
            x3 as f32 * s,
            y3 as f32 * s,
            w3 as f32 * s,
            h3 as f32 * s,
            (h3 as f32 * 0.5) * s,
            [14, 20, 30],
            [10, 15, 24],
            if app.install_dir.is_some() { 0.94 } else { 0.55 },
            lerp_rgb([38, 52, 70], [248, 102, 118], unf),
            1.2 * s,
            [248, 102, 118],
            8.0 * s,
            0.26 * unf,
        );

        // Changelog Card
        let cy = app.changelog_card_y();
        let ch = app.changelog_card_h();
        c.glow_round_rect(
            PAD as f32 * s,
            cy as f32 * s,
            (W - PAD * 2) as f32 * s,
            ch as f32 * s,
            14.0 * s,
            [10, 18, 28],
            [7, 13, 21],
            0.94,
            [24, 98, 132],
            1.2 * s,
            [24, 170, 210],
            9.0 * s,
            0.16,
        );
        c.glow_round_rect(
            (PAD + 16) as f32 * s,
            (cy + 17) as f32 * s,
            3.5 * s,
            16.0 * s,
            2.0 * s,
            [34, 211, 238],
            [38, 148, 255],
            1.0,
            [34, 211, 238],
            0.0,
            [34, 211, 238],
            6.0 * s,
            0.35,
        );

        // Language dropdown popup backdrop if open
        if app.lang_open {
            let dh = lang::COUNT as i32 * DROP_ROW + DROP_PAD * 2;
            c.glow_round_rect(
                LANG_X as f32 * s,
                DROP_TOP as f32 * s,
                DROP_W as f32 * s,
                dh as f32 * s,
                10.0 * s,
                [14, 24, 36],
                [10, 18, 28],
                0.98,
                [34, 211, 238],
                1.2 * s,
                [34, 211, 238],
                10.0 * s,
                0.28,
            );
        }
    }

    // 2. Crisp ClearType GDI typography & flag icons on top of the DIB
    let font = GetStockObject(DEFAULT_GUI_FONT) as HGDIOBJ;
    let old_font = SelectObject(mem, font);
    SetBkMode(mem, TRANSPARENT as i32);

    // Header: Language pill
    draw_flag(mem, s, LANG_X + 12, LANG_Y + 9, lang::current());
    let lang_code = match lang::current() {
        Lang::En => "EN",
        Lang::Fr => "FR",
        Lang::Es => "ES",
        Lang::Tr => "TR",
        Lang::Zh => "简",
        Lang::ZhHant => "繁",
        Lang::De => "DE",
        Lang::Pt => "PT",
        Lang::Ru => "RU",
        Lang::Ar => "AR",
    };
    put(mem, s, LANG_X + 36, LANG_Y + 7, lang_code, 13, SEMI, 1, Align::Left, WHITE);
    put(mem, s, LANG_X + LANG_W - 12, LANG_Y + 8, "v", 11, 400, 0, Align::Right, SOFT);

    // Header: Two-tone "vise" + cyan "SOR" wordmark + version • commit
    let wm_x = px(s, 170);
    let wm_sz = px(s, 30);
    let wm_tr = px(s, 2);
    let wl = measure(mem, "vise", wm_sz, BOLD, wm_tr);
    put_px(mem, wm_x, px(s, 15), "vise", wm_sz, BOLD, wm_tr, Align::Left, WHITE);
    put_px(mem, wm_x + wl + px(s, 1), px(s, 15), "SOR", wm_sz, BOLD, wm_tr, Align::Left, CYAN);
    let ver_line = format!("{}  •  {}", update::VERSION, update::BUILD_ID);
    put(mem, s, 170, 50, &ver_line, 12, SEMI, 1, Align::Left, MUTED);

    // Header: Secondary controls
    put(mem, s, DBG_X + DBG_W / 2 + 7, DBG_Y + 8, "DEBUG", 11, BOLD, 1, Align::Center, SOFT);
    let check_lbl = if app.update_rx.is_some() {
        "CHECKING…"
    } else if app.update_checked_ok && !app.has_update_banner() {
        "UP TO DATE"
    } else {
        "CHECK UPDATES"
    };
    put(
        mem,
        s,
        CHECK_X + CHECK_W / 2 + 9,
        CHECK_Y + 8,
        check_lbl,
        10,
        BOLD,
        1,
        Align::Center,
        if app.update_checked_ok && !app.has_update_banner() { GREEN } else { SOFT },
    );
    put(mem, s, ZIP_X + ZIP_W / 2 + 7, ZIP_Y + 8, "INSTALL ZIP", 10, SEMI, 1, Align::Center, SOFT);

    // Dynamic Update Card text (ONLY when an update is available)
    if app.has_update_banner() {
        let tag = app
            .update_ready
            .as_ref()
            .map(|r| r.tag.as_str())
            .or(app.update_manual_tag.as_deref())
            .or(app.preview_update_tag.as_deref())
            .unwrap_or("new");
        put(
            mem,
            s,
            PAD + 18,
            UPD_CARD_Y + 13,
            &format!("UPDATE AVAILABLE  •  {tag}"),
            13,
            BOLD,
            1,
            Align::Left,
            CYAN,
        );
        let note_lines = update_preview_lines(app);
        for (i, line) in note_lines.iter().take(3).enumerate() {
            put(
                mem,
                s,
                PAD + 18,
                UPD_CARD_Y + 35 + i as i32 * 17,
                &shorten(line, 66),
                12,
                400,
                0,
                Align::Left,
                SOFT,
            );
        }
        let (ux, uy, uw, uh) = app.update_big_rect();
        let u_lbl = if app.update_ready.is_some() || app.preview_update_tag.is_some() {
            format!("Update to {}", tag)
        } else {
            format!("Open {}", tag)
        };
        put(mem, s, ux + uw / 2, uy + (uh - 14) / 2, &u_lbl, 13, BOLD, 1, Align::Center, WHITE);
    }

    // Installation Card text
    let iy = app.inst_card_y();
    put(mem, s, PAD + 28, iy + 16, "INSTALLATION", 14, BOLD, 2, Align::Left, WHITE);
    let pill_w = 188;
    let pill_x = W - PAD - 16 - pill_w;
    let (status_badge, badge_col) = if app.install_dir.is_some() && !app.outdated {
        ("INSTALLED • UP TO DATE", GREEN)
    } else if app.outdated {
        ("DLL UPDATE READY", CYAN)
    } else {
        ("NOT INSTALLED", MUTED)
    };
    put(mem, s, pill_x + 26, iy + 19, status_badge, 10, BOLD, 1, Align::Left, badge_col);

    // Folder path inside inset box
    let folder_text = match &app.install_dir {
        Some(d) => format!("Folder:  {}", shorten(&d.display().to_string(), 62)),
        None => "Folder:  Not selected yet — click Install to choose your game folder".into(),
    };
    put(
        mem,
        s,
        PAD + 28,
        iy + 55,
        &folder_text,
        12,
        400,
        0,
        Align::Left,
        if app.install_dir.is_some() { WHITE } else { MUTED },
    );

    // Installation buttons text
    let ((x1, y1, w1, h1), (x2, y2, w2, h2), (x3, y3, w3, h3)) = app.inst_btn_rects();
    let primary_lbl = if app.install_busy {
        "WORKING…"
    } else if app.outdated {
        "UPDATE TRAINER"
    } else if app.install_dir.is_some() {
        "REINSTALL"
    } else {
        "INSTALL"
    };
    put(mem, s, x1 + w1 / 2, y1 + (h1 - 15) / 2, primary_lbl, 14, BOLD, 2, Align::Center, WHITE);
    let browse_lbl = if app.install_dir.is_some() { "CHANGE FOLDER" } else { "BROWSE FOLDER" };
    put(mem, s, x2 + w2 / 2, y2 + (h2 - 12) / 2, browse_lbl, 11, BOLD, 1, Align::Center, SOFT);
    put(
        mem,
        s,
        x3 + w3 / 2,
        y3 + (h3 - 12) / 2,
        "UNINSTALL",
        11,
        BOLD,
        1,
        Align::Center,
        if app.install_dir.is_some() { SOFT } else { MUTED },
    );

    // Status line inside bottom of Installation card
    let tone_col = match app.install_tone {
        Tone::Ok => GREEN,
        Tone::Err => RED,
        Tone::Neutral => SOFT,
    };
    put(
        mem,
        s,
        PAD + 18,
        iy + 148,
        &shorten(&app.install_status, 86),
        12,
        400,
        0,
        Align::Left,
        tone_col,
    );

    // Changelog Card text
    let cy = app.changelog_card_y();
    let ch = app.changelog_card_h();
    put(mem, s, PAD + 28, cy + 16, "CHANGELOG", 14, BOLD, 2, Align::Left, WHITE);
    put(
        mem,
        s,
        W - PAD - 18,
        cy + 18,
        "In-game open key: F8 (RB + A)  •  Scroll for older",
        11,
        400,
        0,
        Align::Right,
        MUTED,
    );

    let entries = all_changelog_entries(app);
    let lines = changelog::display_lines(&entries);
    let list_top = cy + 44;
    let list_bot = cy + ch - 12;
    let row_h = 18;
    let shown = ((list_bot - list_top) / row_h).max(1) as usize;
    let max_scroll = lines.len().saturating_sub(shown);
    let scroll = app.changelog_scroll.min(max_scroll);
    let end = (scroll + shown).min(lines.len());

    for (vi, li) in (scroll..end).enumerate() {
        let y = list_top + vi as i32 * row_h;
        let (kind, text) = &lines[li];
        match kind {
            LineKind::Blank => {}
            LineKind::Version => {
                put(mem, s, PAD + 18, y, text, 14, BOLD, 1, Align::Left, WHITE);
            }
            LineKind::Section => {
                let scol = match text.as_str() {
                    "Added" => CYAN,
                    "Changed" => BLUE,
                    "Fixed" => GREEN,
                    "Removed" => RED,
                    _ => AMBER,
                };
                put(mem, s, PAD + 22, y + 1, text, 12, BOLD, 1, Align::Left, scol);
            }
            LineKind::Item => {
                if let Some(cont) = text.strip_prefix("  ") {
                    put(mem, s, PAD + 36, y + 1, cont, 12, 400, 0, Align::Left, SOFT);
                } else {
                    let bullet = format!("•  {}", text);
                    put(mem, s, PAD + 26, y + 1, &bullet, 12, 400, 0, Align::Left, SOFT);
                }
            }
        }
    }

    // Scrollbar thumb inside Changelog card
    if lines.len() > shown {
        let track_h = (list_bot - list_top - 4).max(20);
        let thumb_h = ((track_h as f32 * shown as f32 / lines.len() as f32) as i32).max(24);
        let top = list_top
            + ((track_h - thumb_h) as f32 * scroll as f32 / max_scroll.max(1) as f32) as i32;
        let thumb = RECT {
            left: px(s, W - PAD - 10),
            top: px(s, top),
            right: px(s, W - PAD - 6),
            bottom: px(s, top + thumb_h),
        };
        let br = CreateSolidBrush(CYAN);
        FillRect(mem, &thumb, br);
        DeleteObject(br as HGDIOBJ);
    }

    // Language dropdown text
    if app.lang_open {
        for i in 0..lang::COUNT { let l = lang::at(i);
            let ry = DROP_TOP + DROP_PAD + i as i32 * DROP_ROW;
            if app.hover == Hover::Drop(i) || l == lang::current() {
                let r = RECT {
                    left: px(s, LANG_X + 4),
                    top: px(s, ry),
                    right: px(s, LANG_X + DROP_W - 4),
                    bottom: px(s, ry + DROP_ROW),
                };
                let br = CreateSolidBrush(rgb(20, 44, 62));
                FillRect(mem, &r, br);
                DeleteObject(br as HGDIOBJ);
            }
            draw_flag(mem, s, LANG_X + 12, ry + 10, l);
            put(mem, s, LANG_X + 38, ry + 8, lang::NAMES[i], 12, SEMI, 0, Align::Left, WHITE);
        }
    }

    SelectObject(mem, old_font);
    let _ = old_bmp;
    Some((mem, bmp, bits as *mut u8))
}

fn all_changelog_entries(app: &App) -> Vec<Entry> {
    let mut entries = Vec::new();
    if let Some(online) = &app.online_changelog {
        entries.push(online.clone());
    }
    entries.extend(changelog::embedded_entries());
    entries
}

fn changelog_visible_rows(app: &App) -> usize {
    let ch = app.changelog_card_h();
    (((ch - 56) / 18).max(1)) as usize
}

fn update_preview_lines(app: &App) -> Vec<String> {
    if !app.preview_update_notes.is_empty() {
        return app.preview_update_notes.clone();
    }
    if let Some(rel) = &app.update_ready {
        let mut out = Vec::new();
        for line in rel.notes.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            let clean = t.trim_start_matches("- ").trim();
            if !clean.is_empty() {
                out.push(format!("• {clean}"));
            }
            if out.len() >= 3 {
                break;
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    vec!["• Click Update to download, verify SHA-256, and refresh your trainer automatically.".into()]
}

fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

// ---------------------------------------------------------------------
// Authentic PNG preview exporter (--preview-dir <dir>)
// ---------------------------------------------------------------------

pub fn render_previews(out_dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let scale = 1.25f32;
    let w = px(scale, W);
    let h = px(scale, H);

    // 1. Up-to-date state
    let app_ok = App {
        hwnd: null_mut(),
        scale,
        lang_open: false,
        hover: Hover::None,
        tracking: false,
        fades: [0.0; FADE_COUNT],
        install_dir: Some(std::path::PathBuf::from(r"C:\Games\vodka-continued")),
        outdated: false,
        install_busy: false,
        install_status: format!(
            "Installed trainer automatically updated to {} — press F8 in game.",
            update::VERSION
        ),
        install_tone: Tone::Ok,
        install_rx: None,
        update_rx: None,
        update_ready: None,
        update_manual_tag: None,
        update_checked_ok: true,
        update_status_short: "Up to date".into(),
        online_changelog: None,
        changelog_scroll: 0,
        preview_update_tag: None,
        preview_update_notes: Vec::new(),
    };
    render_one_preview(&app_ok, w, h, &out_dir.join("loader_up_to_date.png"))?;

    // 2. Update available state (showing prominent "UPDATE TO v0.04" + notes on same page)
    let mut app_upd = app_ok;
    app_upd.update_checked_ok = false;
    app_upd.preview_update_tag = Some("v0.04".into());
    app_upd.preview_update_notes = vec![
        "• Faster startup and refreshed vehicle handling options.".into(),
        "• Improved controller navigation inside nested submenus.".into(),
        "• Installed trainer DLL refreshes automatically after restart.".into(),
    ];
    app_upd.online_changelog = changelog::parse(
        "## v0.04 (available)
### Added
- Faster startup and refreshed vehicle handling options.
- Improved controller navigation inside nested submenus.
",
    )
    .into_iter()
    .next();
    render_one_preview(&app_upd, w, h, &out_dir.join("loader_update_available.png"))?;
    Ok(())
}

fn render_one_preview(app: &App, w: i32, h: i32, path: &std::path::Path) -> Result<(), String> {
    unsafe {
        let screen = gdi::GetDC(null_mut());
        let (mem, bmp, bits) =
            paint_to_dib(screen, w, h, app.scale, app).ok_or("CreateDIBSection failed")?;
        let raw = std::slice::from_raw_parts(bits, (w * h * 4) as usize);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for (src, dst) in raw.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = 255;
        }
        DeleteObject(bmp as HGDIOBJ);
        DeleteDC(mem);
        gdi::ReleaseDC(null_mut(), screen);
        write_png(path, w as u32, h as u32, &rgba)
    }
}

fn write_png(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    let mut raw = Vec::with_capacity((w as usize * 4 + 1) * h as usize);
    for y in 0..h as usize {
        raw.push(0);
        raw.extend_from_slice(&rgba[y * w as usize * 4..(y + 1) * w as usize * 4]);
    }
    let idat = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
    let mut out = Vec::with_capacity(idat.len() + 128);
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    push_png_chunk(&mut out, b"IHDR", &ihdr);
    push_png_chunk(&mut out, b"IDAT", &idat);
    push_png_chunk(&mut out, b"IEND", &[]);
    std::fs::write(path, out).map_err(|e| e.to_string())
}

fn push_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = 0xFFFF_FFFFu32;
    for &b in kind.iter().chain(data.iter()) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
}

// ---------------------------------------------------------------------
// GDI typography, flags, dialogs, debug report
// ---------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Center,
    Right,
}

unsafe fn make_font(size: i32, weight: i32) -> HGDIOBJ {
    CreateFontW(
        size,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        5, // CLEARTYPE_QUALITY
        0,
        wide("Segoe UI").as_ptr(),
    ) as HGDIOBJ
}

fn is_arabic(value: &str) -> bool {
    value.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c))
}

fn tracking(value: &str, track: i32) -> i32 {
    if is_arabic(value) { 0 } else { track }
}

unsafe fn measure(dc: HDC, value: &str, size: i32, weight: i32, track: i32) -> i32 {
    let font = make_font(size, weight);
    let old = SelectObject(dc, font);
    let track = tracking(value, track);
    gdi::SetTextCharacterExtra(dc, track);
    let w = wide(value);
    let len = if w.last() == Some(&0) { w.len() - 1 } else { w.len() };
    let mut extent: windows_sys::Win32::Foundation::SIZE = std::mem::zeroed();
    gdi::GetTextExtentPoint32W(dc, w.as_ptr(), len as i32, &mut extent);
    gdi::SetTextCharacterExtra(dc, 0);
    SelectObject(dc, old);
    DeleteObject(font);
    extent.cx
}

#[allow(clippy::too_many_arguments)]
unsafe fn put_px(
    dc: HDC,
    x: i32,
    y: i32,
    value: &str,
    size: i32,
    weight: i32,
    track: i32,
    align: Align,
    color: COLORREF,
) {
    let font = make_font(size, weight);
    let old = SelectObject(dc, font);
    let track = tracking(value, track);
    gdi::SetTextCharacterExtra(dc, track);
    let w = wide(value);
    let len = if w.last() == Some(&0) { w.len() - 1 } else { w.len() };
    let mut extent: windows_sys::Win32::Foundation::SIZE = std::mem::zeroed();
    gdi::GetTextExtentPoint32W(dc, w.as_ptr(), len as i32, &mut extent);
    let left = match align {
        Align::Left => x,
        Align::Center => x - (extent.cx - track) / 2,
        Align::Right => x - (extent.cx - track),
    };
    SetTextColor(dc, color);
    if is_arabic(value) {
        gdi::SetTextAlign(dc, gdi::TA_RTLREADING);
    }
    TextOutW(dc, left, y, w.as_ptr(), len as i32);
    if is_arabic(value) {
        gdi::SetTextAlign(dc, 0);
    }
    gdi::SetTextCharacterExtra(dc, 0);
    SelectObject(dc, old);
    DeleteObject(font);
}

#[allow(clippy::too_many_arguments)]
unsafe fn put(
    dc: HDC,
    s: f32,
    x: i32,
    y: i32,
    value: &str,
    size: i32,
    weight: i32,
    track: i32,
    align: Align,
    color: COLORREF,
) {
    put_px(dc, px(s, x), px(s, y), value, px(s, size), weight, px(s, track), align, color);
}

unsafe fn fill_rect_col(dc: HDC, r: &RECT, col: COLORREF) {
    let br = CreateSolidBrush(col);
    FillRect(dc, r, br);
    DeleteObject(br as HGDIOBJ);
}

unsafe fn draw_flag(dc: HDC, s: f32, x: i32, y: i32, lang: Lang) {
    let w = px(s, 18);
    let h = px(s, 12);
    let lx = px(s, x);
    let ly = px(s, y);
    let base = RECT { left: lx, top: ly, right: lx + w, bottom: ly + h };
    match lang {
        Lang::En => {
            fill_rect_col(dc, &base, rgb(1, 33, 105));
            fill_rect_col(dc, &RECT { left: lx + w / 2 - px(s, 2), top: ly, right: lx + w / 2 + px(s, 2), bottom: ly + h }, rgb(255, 255, 255));
            fill_rect_col(dc, &RECT { left: lx, top: ly + h / 2 - px(s, 2), right: lx + w, bottom: ly + h / 2 + px(s, 2) }, rgb(255, 255, 255));
            fill_rect_col(dc, &RECT { left: lx + w / 2 - 1, top: ly, right: lx + w / 2 + 1, bottom: ly + h }, rgb(200, 16, 46));
            fill_rect_col(dc, &RECT { left: lx, top: ly + h / 2 - 1, right: lx + w, bottom: ly + h / 2 + 1 }, rgb(200, 16, 46));
        }
        Lang::Fr => {
            for (i, c) in [rgb(0, 85, 164), rgb(255, 255, 255), rgb(239, 65, 53)].iter().enumerate() {
                fill_rect_col(dc, &RECT { left: lx + w * i as i32 / 3, top: ly, right: lx + w * (i as i32 + 1) / 3, bottom: ly + h }, *c);
            }
        }
        Lang::De => {
            for (i, c) in [rgb(18, 18, 18), rgb(221, 0, 0), rgb(255, 206, 0)].iter().enumerate() {
                fill_rect_col(dc, &RECT { left: lx, top: ly + h * i as i32 / 3, right: lx + w, bottom: ly + h * (i as i32 + 1) / 3 }, *c);
            }
        }
        Lang::Es => {
            for (i, c) in [rgb(170, 21, 27), rgb(241, 191, 0), rgb(241, 191, 0), rgb(170, 21, 27)].iter().enumerate() {
                fill_rect_col(dc, &RECT { left: lx, top: ly + h * i as i32 / 4, right: lx + w, bottom: ly + h * (i as i32 + 1) / 4 }, *c);
            }
        }
        Lang::Pt => {
            fill_rect_col(dc, &RECT { left: lx, top: ly, right: lx + w * 2 / 5, bottom: ly + h }, rgb(0, 102, 0));
            fill_rect_col(dc, &RECT { left: lx + w * 2 / 5, top: ly, right: lx + w, bottom: ly + h }, rgb(220, 20, 30));
        }
        Lang::Ru => {
            for (i, c) in [rgb(255, 255, 255), rgb(0, 57, 166), rgb(213, 43, 30)].iter().enumerate() {
                fill_rect_col(dc, &RECT { left: lx, top: ly + h * i as i32 / 3, right: lx + w, bottom: ly + h * (i as i32 + 1) / 3 }, *c);
            }
        }
        Lang::Tr => fill_rect_col(dc, &base, rgb(227, 10, 23)),
        Lang::Zh | Lang::ZhHant => fill_rect_col(dc, &base, rgb(222, 41, 16)),
        Lang::Ar => fill_rect_col(dc, &base, rgb(0, 108, 53)),
    }
}

fn screen_scale() -> f32 {
    unsafe {
        let width = GetSystemMetrics(SM_CXSCREEN) as f32;
        (width / 1600.0).clamp(1.0, 2.2)
    }
}

fn px(scale: f32, value: i32) -> i32 {
    (value as f32 * scale).round() as i32
}

fn shorten(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let clipped: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!(
            "{}…",
            clipped.chars().take(max_chars.saturating_sub(1)).collect::<String>()
        )
    } else {
        clipped
    }
}

unsafe fn ask_box(hwnd: HWND, text: &str, yes_no: bool) -> bool {
    let flags = if yes_no { MB_YESNO | MB_ICONQUESTION } else { MB_OK | MB_ICONINFORMATION };
    let answer = MessageBoxW(hwnd, wide(text).as_ptr(), wide("bodySOR").as_ptr(), flags);
    answer == IDYES || answer == IDOK
}

unsafe fn open_url(url: &str) {
    windows_sys::Win32::UI::Shell::ShellExecuteW(
        null_mut(),
        wide("open").as_ptr(),
        wide(url).as_ptr(),
        null_mut(),
        null_mut(),
        SW_SHOWNORMAL,
    );
}

unsafe fn pick_update_zip(hwnd: HWND) -> Option<std::path::PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OPENFILENAMEW, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST,
    };
    let mut file = [0u16; 520];
    let filter: Vec<u16> = "bodySOR update zip (*.zip)\0*.zip\0All files\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Install bodySOR update from file\0".encode_utf16().collect();
    let mut ofn: OPENFILENAMEW = std::mem::zeroed();
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = hwnd;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.lpstrTitle = title.as_ptr();
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST;
    if GetOpenFileNameW(&mut ofn) != 0 {
        let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
        let path = String::from_utf16_lossy(&file[..len]);
        if !path.is_empty() {
            return Some(std::path::PathBuf::from(path));
        }
    }
    None
}

fn sanitize_path(s: &str) -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    let mut out = if !user.is_empty() {
        s.replace(&format!(r"\Users\{user}"), r"\Users\<user>")
    } else {
        s.to_owned()
    };
    out = out
        .lines()
        .map(|line| {
            let l = line.to_ascii_lowercase();
            if ["token", "secret", "password", "cookie", "authorization:"]
                .iter()
                .any(|k| l.contains(k))
            {
                "[REDACTED]".to_owned()
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    out
}

unsafe fn save_loader_debug_report(hwnd: HWND, app: &mut App) {
    let report_dir = crate::log_path()
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("reports");
    let _ = std::fs::create_dir_all(&report_dir);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let path = report_dir.join(format!("bodySOR-loader-debug-{stamp}.txt"));
    let mut body = String::new();
    body.push_str(&format!(
        "bodySOR Loader Debug Report — {} (build {})\n",
        update::VERSION,
        update::BUILD_ID
    ));
    body.push_str(&format!(
        "Channel: {}\n",
        update::channel().unwrap_or_else(|| "(none)".into())
    ));
    body.push_str(&format!(
        "Install dir: {}\n",
        app.install_dir
            .as_ref()
            .map(|d| d.display().to_string())
            .unwrap_or_else(|| "(not installed)".into())
    ));
    body.push_str(&format!("Install outdated: {}\n", app.outdated));
    body.push_str(&format!("Status: {}\n\n", app.install_status));
    if let Ok(bytes) = std::fs::read(crate::log_path()) {
        let start = bytes.len().saturating_sub(128 * 1024);
        body.push_str("## Log (tail)\n");
        body.push_str(&String::from_utf8_lossy(&bytes[start..]));
        body.push('\n');
    }
    let clean = sanitize_path(&body);
    if let Err(e) = std::fs::write(&path, clean.as_bytes()) {
        ask_box(hwnd, &format!("Could not write debug report: {e}"), false);
        return;
    }
    let arg = format!("/select,\"{}\"", path.display());
    windows_sys::Win32::UI::Shell::ShellExecuteW(
        null_mut(),
        wide("open").as_ptr(),
        wide("explorer.exe").as_ptr(),
        wide(&arg).as_ptr(),
        null_mut(),
        SW_SHOWNORMAL,
    );
}
