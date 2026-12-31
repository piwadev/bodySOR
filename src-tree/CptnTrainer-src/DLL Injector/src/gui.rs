// bodySOR — standalone Windows trainer loader (built on CptnTrainer, Copyright (C) 2025-2026 CptnMath, AGPL-3.0).
//! bodySOR v0.09 loader window: a borderless launcher in the bodySOR v0.08 style
//! (matte charcoal, red neon edge, red "b" badge, Inter, angled red streaks).
//! Install, update, zip, debug report, language and changelog behaviour are unchanged.

use super::*;
use crate::changelog::{self, Entry, LineKind};
use crate::lang::{self, Lang};
use crate::update;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush,
    DEFAULT_CHARSET, DEFAULT_GUI_FONT, DeleteDC, DeleteObject, EndPaint, FillRect, GetStockObject,
    HDC, HGDIOBJ, InvalidateRect, PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor, SRCCOPY,
    TRANSPARENT, TextOutW,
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
    fn TrackMouseEvent(e: *mut TRACKMOUSEEVENT) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn UpdateWindow(hwnd: HWND) -> i32;
    fn ScreenToClient(hwnd: HWND, pt: *mut POINT) -> i32;
    fn GetKeyState(vk: i32) -> i16;
}

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DPICHANGED_MSG: u32 = 0x02E0;
const WM_XBUTTONDOWN_MSG: u32 = 0x020B;
const WM_GETMINMAXINFO_MSG: u32 = 0x0024;
const TIMER_ANIM: usize = 1;
const TIMER_POLL: usize = 2;
const TIMER_PAD: usize = 3;

// Logical layout (96 DPI units).
const W: i32 = 880;
const H: i32 = 608;
const TITLE_H: i32 = 40;
const LX: i32 = 24;
const LW: i32 = 392;
const RX: i32 = 432;
const RW: i32 = 424;
const HERO_Y: i32 = 46;
const HERO_H: i32 = 240;
const CARDS_Y: i32 = 296;
const CARD_H: i32 = 52;
const UPD_Y: i32 = 418;
const UPD_H: i32 = 84;
const LINKS_Y: i32 = 512;
const LINKS_H: i32 = 78;
const CL_Y: i32 = 46;
const CL_H: i32 = 544;
const CL_ROW: i32 = 19;

const fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    (r | (g << 8) | (b << 16)) as COLORREF
}

const WHITE: COLORREF = rgb(244, 242, 240);
const SOFT: COLORREF = rgb(200, 197, 194);
const MUTED: COLORREF = rgb(142, 138, 136);
const RED_BRIGHT: COLORREF = rgb(255, 72, 82);
const GREEN: COLORREF = rgb(74, 214, 140);
const AMBER: COLORREF = rgb(244, 184, 76);
const ERRCOL: COLORREF = rgb(255, 96, 104);

const REGULAR: i32 = 400;
const MEDIUM: i32 = 500;
const SEMI: i32 = 600;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Neutral,
    Ok,
    Err,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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
    ReportsLink,
    DataLink,
    MinBtn,
    CloseBtn,
    Changelog,
}

/// Keyboard/controller focus order.
const FOCUS_ORDER: [Hover; 12] = [
    Hover::InstallBtn,
    Hover::BrowseBtn,
    Hover::UninstallBtn,
    Hover::UpdateBigBtn,
    Hover::CheckBtn,
    Hover::ZipBtn,
    Hover::DebugBtn,
    Hover::ReportsLink,
    Hover::DataLink,
    Hover::Lang,
    Hover::MinBtn,
    Hover::CloseBtn,
];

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum PreviewGame {
    Auto,
    NotRunning,
    Running,
    Loaded,
}

struct App {
    hwnd: HWND,
    scale: f32,
    lang_open: bool,
    hover: Hover,
    tracking: bool,
    fades: [f32; 12],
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
    // Changelog scroll (pixels, smoothed)
    changelog_scroll: f32,
    changelog_target: f32,
    // Update activity (presentation only)
    update_busy_since: Option<std::time::Instant>,
    update_downloading: bool,
    update_error: Option<String>,
    check_failed: bool,
    // Game detection (presentation only, read-only process scan)
    game: PreviewGame,
    game_checked: Option<std::time::Instant>,
    // Input / focus
    focus: Option<Hover>,
    pressed: Hover,
    pad_prev: u16,
    pad_connected: bool,
    anim_start: std::time::Instant,
    last_tick: std::time::Instant,
    preview_mode: bool,
    preview_pulse: f32,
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

    fn update_tag(&self) -> String {
        self.update_ready
            .as_ref()
            .map(|r| r.tag.clone())
            .or_else(|| self.update_manual_tag.clone())
            .or_else(|| self.preview_update_tag.clone())
            .unwrap_or_else(|| "new".into())
    }
}

fn base_app(scale: f32) -> App {
    let dir = installed_dir();
    let outdated = dir.as_deref().is_some_and(install_outdated);
    App {
        hwnd: null_mut(),
        scale,
        lang_open: false,
        hover: Hover::None,
        tracking: false,
        fades: [0.0; 12],
        install_dir: dir.clone(),
        outdated,
        install_busy: false,
        install_status: if let Some(ref d) = dir {
            if outdated {
                format!("Refreshing installed trainer DLL to {}…", update::VERSION)
            } else {
                format!("Ready in {} — press F3 in game.", shorten(&d.display().to_string(), 46))
            }
        } else {
            "Choose your game folder to install bodySOR.".into()
        },
        install_tone: if dir.is_some() && !outdated { Tone::Ok } else { Tone::Neutral },
        install_rx: None,
        update_rx: None,
        update_ready: None,
        update_manual_tag: None,
        update_checked_ok: false,
        update_status_short: String::new(),
        online_changelog: None,
        changelog_scroll: 0.0,
        changelog_target: 0.0,
        update_busy_since: None,
        update_downloading: false,
        update_error: None,
        check_failed: false,
        game: PreviewGame::Auto,
        game_checked: None,
        focus: None,
        pressed: Hover::None,
        pad_prev: 0,
        pad_connected: false,
        anim_start: std::time::Instant::now(),
        last_tick: std::time::Instant::now(),
        preview_mode: false,
        preview_pulse: 0.6,
        preview_update_tag: None,
        preview_update_notes: Vec::new(),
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
    app.update_busy_since = Some(std::time::Instant::now());
    app.update_downloading = true;
    app.update_error = None;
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
    app.update_busy_since = Some(std::time::Instant::now());
    app.update_downloading = true;
    app.update_error = None;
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
            app.update_busy_since = None;
            app.update_downloading = false;
            dirty = true;
            match msg {
                Updated::Checked(Ok(update::Found::UpToDate)) => {
                    app.update_ready = None;
                    app.update_manual_tag = None;
                    app.online_changelog = None;
                    app.update_checked_ok = true;
                    app.update_status_short = "Up to date".into();
                    app.check_failed = false;
                    app.update_error = None;
                }
                Updated::Checked(Ok(update::Found::NotConnected)) => {
                    app.update_ready = None;
                    app.update_manual_tag = None;
                    app.update_checked_ok = false;
                    app.update_status_short = "Offline".into();
                    app.check_failed = false;
                }
                Updated::Checked(Ok(update::Found::Ready(rel))) => {
                    let parsed = changelog::parse(&format!("## {}\n{}", rel.tag, rel.notes));
                    app.online_changelog = parsed.into_iter().next();
                    app.update_status_short = format!("{} available", rel.tag);
                    app.update_manual_tag = None;
                    app.update_ready = Some(rel);
                    app.check_failed = false;
                    app.update_error = None;
                }
                Updated::Checked(Ok(update::Found::Manual(tag))) => {
                    app.update_ready = None;
                    app.update_manual_tag = Some(tag.clone());
                    app.update_status_short = format!("{tag} available");
                }
                Updated::Checked(Err(why)) => {
                    app.update_checked_ok = false;
                    app.update_status_short = "Check failed".into();
                    app.check_failed = true;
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
                    app.update_error = Some(why);
                }
            }
        }
    }
    dirty
}


// ---------------------------------------------------------------------
// Layout rectangles (logical units)
// ---------------------------------------------------------------------

const MIN_X: i32 = W - 78;
const CLOSE_X: i32 = W - 42;
const WINBTN_Y: i32 = 8;
const WINBTN_W: i32 = 30;
const WINBTN_H: i32 = 24;

const PRI_X: i32 = LX + 16;
const PRI_Y: i32 = HERO_Y + 134;
const PRI_W: i32 = LW - 32;
const PRI_H: i32 = 44;

const SEC_Y: i32 = HERO_Y + 194;
const SEC_H: i32 = 28;
const SEC_W: i32 = (LW - 32 - 8) / 2;
const BROWSE_X: i32 = LX + 16;
const UNINST_X: i32 = BROWSE_X + SEC_W + 8;

const CARD_GAP: i32 = 8;
const CARD_W: i32 = (LW - CARD_GAP) / 2;

const UPD_BTN_W: i32 = 132;
const UPD_BTN_H: i32 = 34;
const UPD_BTN_X: i32 = LX + LW - 16 - UPD_BTN_W;
const UPD_BTN_Y: i32 = UPD_Y + (UPD_H - UPD_BTN_H) / 2;

const LINK_H: i32 = 28;
const LINK_GAP: i32 = 8;
const LINK_W: i32 = (LW - 24 - LINK_GAP * 2) / 3;
const LINK_X0: i32 = LX + 12;
const LINK_ROW1: i32 = LINKS_Y + 12;
const LINK_ROW2: i32 = LINKS_Y + 12 + LINK_H + 8;

fn link_x(col: i32) -> i32 {
    LINK_X0 + col * (LINK_W + LINK_GAP)
}

const DROP_ROW: i32 = 24;
const DROP_PAD: i32 = 6;
const DROP_W: i32 = 150;

fn drop_top() -> i32 {
    LINK_ROW1 - DROP_PAD * 2 - lang::COUNT as i32 * DROP_ROW - 8
}

// ---------------------------------------------------------------------
// Fonts: Inter, embedded (OFL)
// ---------------------------------------------------------------------

static FONT_READY: std::sync::Once = std::sync::Once::new();

#[link(name = "gdi32")]
unsafe extern "system" {
    fn AddFontMemResourceEx(
        pbFont: *const core::ffi::c_void,
        cbFont: u32,
        pdv: *mut core::ffi::c_void,
        pcFonts: *mut u32,
    ) -> isize;
}

static INTER_LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PAINT_LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn loader_log(msg: &str) {
    let dir = crate::log_path()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("bodySOR"));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("loader.log");
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        use std::io::Write;
        let _ = writeln!(f, "[{ts}] {msg}");
    }
}

fn load_fonts() {
    FONT_READY.call_once(|| {
        const FONTS: [&[u8]; 3] = [
            include_bytes!("fonts/Inter-Regular.ttf"),
            include_bytes!("fonts/Inter-Medium.ttf"),
            include_bytes!("fonts/Inter-SemiBold.ttf"),
        ];
        let mut loaded = 0u32;
        unsafe {
            for f in FONTS {
                let mut n = 0u32;
                let h = AddFontMemResourceEx(f.as_ptr() as *const _, f.len() as u32, null_mut(), &mut n);
                if h != 0 && n > 0 {
                    loaded += 1;
                }
            }
        }
        INTER_LOADED.store(loaded == 3, std::sync::atomic::Ordering::Relaxed);
        loader_log(&format!("fonts: loaded {loaded}/3 Inter faces (fallback={})", loaded != 3));
    });
}

fn set_dpi_aware_dynamic() {
    unsafe {
        let user32 = GetModuleHandleW(wide("user32.dll").as_ptr());
        if !user32.is_null() {
            let p = windows_sys::Win32::System::LibraryLoader::GetProcAddress(
                user32,
                b"SetProcessDPIAware\0".as_ptr(),
            );
            if let Some(f) = p {
                let func: unsafe extern "system" fn() -> i32 = std::mem::transmute(f);
                let _ = func();
            }
        }
    }
}

fn get_dpi_for_window_dynamic(hwnd: HWND) -> u32 {
    if hwnd.is_null() {
        return 0;
    }
    unsafe {
        let user32 = GetModuleHandleW(wide("user32.dll").as_ptr());
        if !user32.is_null() {
            let p = windows_sys::Win32::System::LibraryLoader::GetProcAddress(
                user32,
                b"GetDpiForWindow\0".as_ptr(),
            );
            if let Some(f) = p {
                let func: unsafe extern "system" fn(HWND) -> u32 = std::mem::transmute(f);
                return func(hwnd);
            }
        }
    }
    0
}

fn dpi_scale(hwnd: HWND) -> f32 {
    unsafe {
        let mut dpi = get_dpi_for_window_dynamic(hwnd);
        if dpi == 0 {
            let dc = gdi::GetDC(null_mut());
            if !dc.is_null() {
                dpi = gdi::GetDeviceCaps(dc, gdi::LOGPIXELSX as i32) as u32;
                gdi::ReleaseDC(null_mut(), dc);
            }
        }
        if dpi == 0 {
            dpi = 96;
        }
        (dpi as f32 / 96.0).clamp(1.0, 2.0)
    }
}

fn apply_round_region(hwnd: HWND, scale: f32) {
    unsafe {
        let mut rc: RECT = std::mem::zeroed();
        if GetClientRect(hwnd, &mut rc) == 0 || rc.right <= 0 || rc.bottom <= 0 {
            loader_log("apply_round_region: skipped (empty client rect)");
            return;
        }
        let r = px(scale, 16).max(8);
        let rgn = gdi::CreateRoundRectRgn(0, 0, rc.right + 1, rc.bottom + 1, r * 2, r * 2);
        if !rgn.is_null() {
            if gdi::SetWindowRgn(hwnd, rgn, 1) == 0 {
                DeleteObject(rgn as HGDIOBJ);
                loader_log("apply_round_region: SetWindowRgn failed, continuing with rectangular window");
            }
        }
    }
}

// ---------------------------------------------------------------------
// Game detection (read-only; presentation only)
// ---------------------------------------------------------------------

fn detect_game() -> PreviewGame {
    let games: Vec<_> = processes()
        .into_iter()
        .filter(|p| {
            let n = p.exe.to_lowercase();
            FAVORITES.iter().any(|f| *f == n)
        })
        .collect();
    if games.is_empty() {
        return PreviewGame::NotRunning;
    }
    if games.iter().any(|p| has_trainer_module(p.pid)) {
        PreviewGame::Loaded
    } else {
        PreviewGame::Running
    }
}

fn refresh_game(app: &mut App) -> bool {
    if app.preview_mode || app.game != PreviewGame::Auto && app.preview_mode {
        return false;
    }
    let due = app
        .game_checked
        .map(|t| t.elapsed().as_millis() >= 1500)
        .unwrap_or(true);
    if !due {
        return false;
    }
    app.game_checked = Some(std::time::Instant::now());
    let next = detect_game();
    if app.game == PreviewGame::Auto || app.game != next {
        let changed = app.game != next;
        app.game = next;
        return changed;
    }
    false
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Waiting,
    Ready,
    GameFound,
    Injected,
    UpdateAvailable,
    Downloading,
    Installing,
    Error,
}

fn phase(app: &App) -> Phase {
    if app.update_downloading {
        return Phase::Downloading;
    }
    if app.install_tone == Tone::Err || app.update_error.is_some() {
        return Phase::Error;
    }
    if app.install_busy {
        return Phase::Installing;
    }
    if app.has_update_banner() {
        return Phase::UpdateAvailable;
    }
    match app.game {
        PreviewGame::Loaded => Phase::Injected,
        PreviewGame::Running => Phase::GameFound,
        _ => {
            if app.install_dir.is_some() && !app.outdated {
                Phase::Ready
            } else {
                Phase::Waiting
            }
        }
    }
}

fn phase_text(app: &App) -> (String, [u8; 3]) {
    match phase(app) {
        Phase::Downloading => (
            if app.update_status_short.is_empty() {
                "Downloading update".into()
            } else {
                app.update_status_short.clone()
            },
            [244, 184, 76],
        ),
        Phase::Error => ("Something went wrong".into(), [255, 96, 104]),
        Phase::Installing => ("Installing bodySOR".into(), [244, 184, 76]),
        Phase::UpdateAvailable => (format!("Update available: {}", app.update_tag()), [244, 184, 76]),
        Phase::Injected => ("Injected — press F3 in game".into(), [74, 214, 140]),
        Phase::GameFound => ("Game found".into(), [74, 214, 140]),
        Phase::Ready => ("Ready — press F3 in game".into(), [74, 214, 140]),
        Phase::Waiting => {
            if app.outdated {
                ("Installed trainer needs a refresh".into(), [244, 184, 76])
            } else {
                ("Waiting for GTA VI".into(), [150, 146, 144])
            }
        }
    }
}

fn primary_label(app: &App) -> &'static str {
    if app.install_busy {
        "WORKING…"
    } else if app.install_dir.is_none() {
        "INSTALL"
    } else if app.outdated {
        "UPDATE TRAINER"
    } else {
        "REINSTALL"
    }
}

// ---------------------------------------------------------------------
// Window
// ---------------------------------------------------------------------

pub fn run() {
    loader_log(&format!("startup: bodySOR Loader {} (build {})", update::VERSION, update::BUILD_ID));
    update::cleanup();
    load_fonts();
    unsafe {
        set_dpi_aware_dynamic();
        let instance = GetModuleHandleW(null_mut());
        let class_name = wide("bodySOR_Loader_v3");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW | CS_DROPSHADOW,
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
        let mut atom = RegisterClassW(&wc);
        if atom == 0 {
            let err = windows_sys::Win32::Foundation::GetLastError();
            loader_log(&format!("RegisterClassW (CS_DROPSHADOW) failed err={err}, retrying plain class"));
            let wc_plain = WNDCLASSW { style: CS_HREDRAW | CS_VREDRAW, ..wc };
            atom = RegisterClassW(&wc_plain);
            if atom == 0 {
                let err2 = windows_sys::Win32::Foundation::GetLastError();
                loader_log(&format!("RegisterClassW plain failed err={err2}"));
            }
        }

        let scale = dpi_scale(null_mut());
        let win_w = px(scale, W);
        let win_h = px(scale, H);
        let screen_w = GetSystemMetrics(SM_CXSCREEN).max(win_w);
        let screen_h = GetSystemMetrics(SM_CYSCREEN).max(win_h);
        let sx = ((screen_w - win_w) / 2).clamp(0, (screen_w - win_w).max(0));
        let sy = ((screen_h - win_h) / 2).clamp(0, (screen_h - win_h).max(0));
        let style = WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU | WS_CLIPCHILDREN;
        loader_log(&format!("window: scale={scale:.2} size={win_w}x{win_h} pos=({sx},{sy})"));

        let mut app = Box::new(base_app(scale));
        let dir = app.install_dir.clone();
        let outdated = app.outdated;

        let mut borderless = true;
        let mut hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            class_name.as_ptr(),
            wide("bodySOR").as_ptr(),
            style,
            sx,
            sy,
            win_w,
            win_h,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            let err = windows_sys::Win32::Foundation::GetLastError();
            loader_log(&format!("CreateWindowExW borderless failed err={err}, falling back to plain window"));
            borderless = false;
            hwnd = CreateWindowExW(
                WS_EX_APPWINDOW,
                class_name.as_ptr(),
                wide("bodySOR").as_ptr(),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                sx,
                sy,
                win_w,
                win_h,
                null_mut(),
                null_mut(),
                instance,
                null_mut(),
            );
        }
        if hwnd.is_null() {
            let err = windows_sys::Win32::Foundation::GetLastError();
            let msg = format!("bodySOR Loader could not create its window (Win32 error {err}).");
            loader_log(&msg);
            MessageBoxW(null_mut(), wide(&msg).as_ptr(), wide("bodySOR Error").as_ptr(), MB_OK | MB_ICONERROR);
            return;
        }
        loader_log(&format!("CreateWindowExW ok hwnd={hwnd:?} borderless={borderless}"));
        app.hwnd = hwnd;
        let real = dpi_scale(hwnd);
        if (real - app.scale).abs() > 0.01 {
            app.scale = real;
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                px(real, W),
                px(real, H),
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        if borderless {
            apply_round_region(hwnd, app.scale);
        }
        app.game = detect_game();
        app.game_checked = Some(std::time::Instant::now());

        if let Some(d) = dir {
            if outdated {
                start_install(&mut app, d, true);
            }
        }
        start_update_check(&mut app, true);

        let raw = Box::into_raw(app);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize);
        SetTimer(hwnd, TIMER_POLL, 500, None);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        UpdateWindow(hwnd);
        loader_log("window shown, entering message loop");

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        KillTimer(hwnd, TIMER_POLL);
        KillTimer(hwnd, TIMER_ANIM);
        KillTimer(hwnd, TIMER_PAD);
        let _ = Box::from_raw(raw);
    }
}

fn open_folder(path: &std::path::Path) {
    let _ = std::fs::create_dir_all(path);
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            wide(&path.display().to_string()).as_ptr(),
            null_mut(),
            null_mut(),
            SW_SHOWNORMAL,
        );
    }
}

fn data_dir() -> std::path::PathBuf {
    crate::log_path()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}

unsafe fn activate(hwnd: HWND, app: &mut App, zone: Hover) {
    match zone {
        Hover::Lang => {
            app.lang_open = !app.lang_open;
        }
        Hover::Drop(i) => {
            if i < lang::COUNT {
                lang::set_index(i);
            }
            app.lang_open = false;
        }
        Hover::DebugBtn => save_loader_debug_report(hwnd, app),
        Hover::CheckBtn => start_update_check(app, false),
        Hover::ZipBtn => {
            if let Some(zip_path) = pick_update_zip(hwnd) {
                start_zip_install(app, zip_path);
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
            }
        }
        Hover::BrowseBtn => {
            if let Some(d) = pick_folder(hwnd) {
                start_install(app, d, false);
            }
        }
        Hover::UninstallBtn => {
            if app.install_dir.is_some()
                && ask_box(hwnd, "Remove bodySOR from the installed game folder?", true)
            {
                start_uninstall(app);
            }
        }
        Hover::ReportsLink => open_folder(&data_dir().join("reports")),
        Hover::DataLink => open_folder(&data_dir()),
        Hover::MinBtn => {
            ShowWindow(hwnd, SW_MINIMIZE);
        }
        Hover::CloseBtn => {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        _ => {}
    }
    InvalidateRect(hwnd, null_mut(), 0);
}

fn fade_index(h: Hover) -> Option<usize> {
    FOCUS_ORDER.iter().position(|x| *x == h)
}

fn focus_step(app: &mut App, dir: i32) {
    let n = FOCUS_ORDER.len() as i32;
    let cur = app.focus.and_then(fade_index).map(|i| i as i32);
    let mut next = match cur {
        Some(i) => i + dir,
        None => {
            if dir > 0 { 0 } else { n - 1 }
        }
    };
    for _ in 0..n {
        next = (next + n) % n;
        let h = FOCUS_ORDER[next as usize];
        let skip = (h == Hover::UninstallBtn && app.install_dir.is_none())
            || (h == Hover::UpdateBigBtn && !app.has_update_banner());
        if !skip {
            app.focus = Some(h);
            return;
        }
        next += dir;
    }
}

fn scroll_by(app: &mut App, rows: f32) {
    let max = changelog_max_scroll(app);
    app.changelog_target = (app.changelog_target + rows * CL_ROW as f32).clamp(0.0, max);
}

fn animating(app: &App) -> bool {
    if (app.changelog_scroll - app.changelog_target).abs() > 0.4 {
        return true;
    }
    if app.update_downloading || app.install_busy {
        return true;
    }
    if phase(app) == Phase::Ready || phase(app) == Phase::GameFound {
        return true;
    }
    for i in 0..12 {
        let h = FOCUS_ORDER[i];
        let goal = if app.hover == h || app.focus == Some(h) || (h == Hover::Lang && app.lang_open) {
            1.0
        } else {
            0.0
        };
        if (app.fades[i] - goal).abs() > 0.01 {
            return true;
        }
    }
    false
}

fn step_fades(app: &mut App) -> bool {
    let mut dirty = false;
    for i in 0..12 {
        let h = FOCUS_ORDER[i];
        let goal = if app.hover == h || app.focus == Some(h) || (h == Hover::Lang && app.lang_open) {
            1.0
        } else {
            0.0
        };
        let diff = goal - app.fades[i];
        if diff.abs() > 0.01 {
            app.fades[i] = (app.fades[i] + diff * 0.28).clamp(0.0, 1.0);
            dirty = true;
        } else if app.fades[i] != goal {
            app.fades[i] = goal;
            dirty = true;
        }
    }
    let d = app.changelog_target - app.changelog_scroll;
    if d.abs() > 0.4 {
        app.changelog_scroll += d * 0.28;
        dirty = true;
    } else if app.changelog_scroll != app.changelog_target {
        app.changelog_scroll = app.changelog_target;
        dirty = true;
    }
    dirty
}

fn sync_anim_timer(hwnd: HWND, app: &App) {
    unsafe {
        if animating(app) {
            SetTimer(hwnd, TIMER_ANIM, 16, None);
        } else {
            KillTimer(hwnd, TIMER_ANIM);
        }
    }
}

// ---- controller (XInput, loaded only if present) ----

#[repr(C)]
#[derive(Clone, Copy)]
struct XInputGamepad {
    buttons: u16,
    lt: u8,
    rt: u8,
    lx: i16,
    ly: i16,
    rx: i16,
    ry: i16,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct XInputState {
    packet: u32,
    gamepad: XInputGamepad,
}
type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;

fn xinput_get_state() -> Option<XInputGetStateFn> {
    use std::sync::OnceLock;
    static F: OnceLock<Option<usize>> = OnceLock::new();
    let p = F.get_or_init(|| unsafe {
        for name in ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"] {
            let m = windows_sys::Win32::System::LibraryLoader::LoadLibraryW(wide(name).as_ptr());
            if !m.is_null() {
                let f = windows_sys::Win32::System::LibraryLoader::GetProcAddress(m, c"XInputGetState".as_ptr() as *const u8);
                if let Some(f) = f {
                    return Some(f as usize);
                }
            }
        }
        None
    });
    p.map(|p| unsafe { std::mem::transmute::<usize, XInputGetStateFn>(p) })
}

fn poll_pad(hwnd: HWND, app: &mut App) {
    let Some(get) = xinput_get_state() else { return };
    let mut st: XInputState = unsafe { std::mem::zeroed() };
    let ok = unsafe { get(0, &mut st) } == 0;
    if !ok {
        if app.pad_connected {
            app.pad_connected = false;
            unsafe { KillTimer(hwnd, TIMER_PAD) };
        }
        return;
    }
    if !app.pad_connected {
        app.pad_connected = true;
    }
    let mut b = st.gamepad.buttons;
    if st.gamepad.ly > 16000 {
        b |= 0x0001;
    }
    if st.gamepad.ly < -16000 {
        b |= 0x0002;
    }
    let pressed = b & !app.pad_prev;
    app.pad_prev = b;
    if pressed == 0 {
        return;
    }
    unsafe {
        if pressed & 0x0001 != 0 {
            // up
            if app.focus == Some(Hover::Changelog) {
                scroll_by(app, -2.0);
            } else {
                focus_step(app, -1);
            }
        }
        if pressed & 0x0002 != 0 {
            if app.focus == Some(Hover::Changelog) {
                scroll_by(app, 2.0);
            } else {
                focus_step(app, 1);
            }
        }
        if pressed & (0x0004 | 0x0008) != 0 {
            focus_step(app, if pressed & 0x0004 != 0 { -1 } else { 1 });
        }
        if pressed & 0x1000 != 0 {
            if let Some(f) = app.focus {
                activate(hwnd, app, f);
            } else {
                app.focus = Some(Hover::InstallBtn);
            }
        }
        if pressed & 0x2000 != 0 && app.lang_open {
            app.lang_open = false;
        }
        if pressed & 0x0200 != 0 {
            scroll_by(app, 4.0);
        }
        if pressed & 0x0100 != 0 {
            scroll_by(app, -4.0);
        }
        InvalidateRect(hwnd, null_mut(), 0);
        sync_anim_timer(hwnd, app);
    }
}

// ---------------------------------------------------------------------
// Window procedure
// ---------------------------------------------------------------------

fn client_logical(app: &App, lp: LPARAM) -> (i32, i32) {
    let lx = ((lp & 0xFFFF) as i16 as f32 / app.scale).round() as i32;
    let ly = (((lp >> 16) & 0xFFFF) as i16 as f32 / app.scale).round() as i32;
    (lx, ly)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let app = &mut *ptr;
    match msg {
        WM_TIMER => {
            let id = wp;
            let mut dirty = drain_workers(hwnd, app);
            if id == TIMER_POLL {
                dirty |= refresh_game(app);
                // Controller is polled slowly while idle; faster once one is seen.
                if app.pad_connected {
                    poll_pad(hwnd, app);
                } else if GetForegroundWindow() == hwnd {
                    poll_pad(hwnd, app);
                }
            }
            if id == TIMER_PAD {
                poll_pad(hwnd, app);
            }
            dirty |= step_fades(app);
            if app.update_downloading || app.install_busy || matches!(phase(app), Phase::Ready | Phase::GameFound) {
                dirty = true;
            }
            if dirty {
                InvalidateRect(hwnd, null_mut(), 0);
            }
            sync_anim_timer(hwnd, app);
            0
        }
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: (lp & 0xFFFF) as i16 as i32,
                y: ((lp >> 16) & 0xFFFF) as i16 as i32,
            };
            ScreenToClient(hwnd, &mut pt);
            let lx = (pt.x as f32 / app.scale).round() as i32;
            let ly = (pt.y as f32 / app.scale).round() as i32;
            if ly >= 0 && ly < TITLE_H && lx < MIN_X - 4 {
                HTCAPTION as LRESULT
            } else {
                HTCLIENT as LRESULT
            }
        }
        WM_MOUSEMOVE => {
            let (lx, ly) = client_logical(app, lp);
            let next = hit_test(app, lx, ly);
            if next != app.hover {
                app.hover = next;
                let hand = !matches!(next, Hover::None | Hover::Changelog);
                SetCursor(LoadCursorW(null_mut(), if hand { IDC_HAND } else { IDC_ARROW }));
                InvalidateRect(hwnd, null_mut(), 0);
                sync_anim_timer(hwnd, app);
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
                sync_anim_timer(hwnd, app);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) as i16) as i32;
            scroll_by(app, if delta > 0 { -3.0 } else { 3.0 });
            InvalidateRect(hwnd, null_mut(), 0);
            sync_anim_timer(hwnd, app);
            0
        }
        WM_LBUTTONDOWN => {
            let (lx, ly) = client_logical(app, lp);
            let zone = hit_test(app, lx, ly);
            if app.lang_open {
                if let Hover::Drop(i) = zone {
                    activate(hwnd, app, Hover::Drop(i));
                    return 0;
                }
                if zone != Hover::Lang {
                    app.lang_open = false;
                    InvalidateRect(hwnd, null_mut(), 0);
                    return 0;
                }
            }
            app.pressed = zone;
            if zone != Hover::None {
                app.focus = Some(zone);
            }
            activate(hwnd, app, zone);
            sync_anim_timer(hwnd, app);
            0
        }
        WM_LBUTTONUP => {
            app.pressed = Hover::None;
            0
        }
        WM_KEYDOWN => {
            let key = wp as u32;
            let shift = GetKeyState(0x10) < 0;
            match key {
                0x09 => focus_step(app, if shift { -1 } else { 1 }), // Tab
                0x0D | 0x20 => {
                    if let Some(f) = app.focus {
                        activate(hwnd, app, f);
                    } else {
                        app.focus = Some(Hover::InstallBtn);
                    }
                }
                0x1B => {
                    if app.lang_open {
                        app.lang_open = false;
                    } else {
                        app.focus = None;
                    }
                }
                0x26 => scroll_by(app, -1.0),
                0x28 => scroll_by(app, 1.0),
                0x21 => scroll_by(app, -8.0),
                0x22 => scroll_by(app, 8.0),
                0x24 => app.changelog_target = 0.0,
                0x23 => app.changelog_target = changelog_max_scroll(app),
                _ => {}
            }
            InvalidateRect(hwnd, null_mut(), 0);
            sync_anim_timer(hwnd, app);
            0
        }
        WM_DPICHANGED_MSG => {
            let dpi = (wp & 0xFFFF) as u32;
            app.scale = (dpi as f32 / 96.0).clamp(1.0, 2.0);
            let suggested = lp as *const RECT;
            if !suggested.is_null() {
                let r = &*suggested;
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    px(app.scale, W),
                    px(app.scale, H),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            } else {
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    0,
                    0,
                    px(app.scale, W),
                    px(app.scale, H),
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            apply_round_region(hwnd, app.scale);
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut client: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut client);
            let w = (client.right - client.left).max(1);
            let h = (client.bottom - client.top).max(1);
            if let Some((mem, bmp, old_bmp, _bits)) = paint_to_dib(dc, w, h, app.scale, app) {
                let ok = gdi::BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
                if !PAINT_LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    loader_log(&format!("first WM_PAINT: {w}x{h} BitBlt={ok}"));
                }
                SelectObject(mem, old_bmp);
                DeleteObject(bmp as HGDIOBJ);
                DeleteDC(mem);
            } else if !PAINT_LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                loader_log(&format!("first WM_PAINT: paint_to_dib failed for {w}x{h}"));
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
        let top = drop_top();
        let dh = lang::COUNT as i32 * DROP_ROW + DROP_PAD * 2;
        if in_rect(x, y, link_x(0), top, DROP_W, dh) {
            let idx = ((y - top - DROP_PAD) / DROP_ROW).max(0) as usize;
            if idx < lang::COUNT {
                return Hover::Drop(idx);
            }
        }
    }
    if in_rect(x, y, MIN_X, WINBTN_Y, WINBTN_W, WINBTN_H) {
        return Hover::MinBtn;
    }
    if in_rect(x, y, CLOSE_X, WINBTN_Y, WINBTN_W, WINBTN_H) {
        return Hover::CloseBtn;
    }
    if in_rect(x, y, link_x(0), LINK_ROW1, LINK_W, LINK_H) {
        return Hover::Lang;
    }
    if in_rect(x, y, link_x(1), LINK_ROW1, LINK_W, LINK_H) {
        return Hover::CheckBtn;
    }
    if in_rect(x, y, link_x(2), LINK_ROW1, LINK_W, LINK_H) {
        return Hover::ZipBtn;
    }
    if in_rect(x, y, link_x(0), LINK_ROW2, LINK_W, LINK_H) {
        return Hover::ReportsLink;
    }
    if in_rect(x, y, link_x(1), LINK_ROW2, LINK_W, LINK_H) {
        return Hover::DataLink;
    }
    if in_rect(x, y, link_x(2), LINK_ROW2, LINK_W, LINK_H) {
        return Hover::DebugBtn;
    }
    if app.has_update_banner() && in_rect(x, y, UPD_BTN_X, UPD_BTN_Y, UPD_BTN_W, UPD_BTN_H) {
        return Hover::UpdateBigBtn;
    }
    if in_rect(x, y, PRI_X, PRI_Y, PRI_W, PRI_H) {
        return Hover::InstallBtn;
    }
    if in_rect(x, y, BROWSE_X, SEC_Y, SEC_W, SEC_H) {
        return Hover::BrowseBtn;
    }
    if app.install_dir.is_some() && in_rect(x, y, UNINST_X, SEC_Y, SEC_W, SEC_H) {
        return Hover::UninstallBtn;
    }
    if in_rect(x, y, RX, CL_Y, RW, CL_H) {
        return Hover::Changelog;
    }
    Hover::None
}

// ---------------------------------------------------------------------
// Canvas
// ---------------------------------------------------------------------

struct Canvas<'a> {
    w: i32,
    h: i32,
    px: &'a mut [u8],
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

    fn fill_backdrop(&mut self, s: f32) {
        let wf = self.w.max(1) as f32;
        let hf = self.h.max(1) as f32;
        for y in 0..self.h {
            let ny = y as f32 / hf;
            for x in 0..self.w {
                let nx = x as f32 / wf;
                let mut r = 12.0 + 4.0 * (1.0 - ny);
                let mut g = 10.0 + 2.0 * (1.0 - ny);
                let mut b = 12.0 + 3.0 * (1.0 - ny);

                // Soft red bloom, top-left and lower right.
                let d1 = ((nx - 0.08).powi(2) * 1.2 + (ny - 0.02).powi(2) * 2.0).sqrt();
                let g1 = (1.0 - d1 * 1.7).max(0.0).powi(2);
                r += 46.0 * g1;
                g += 6.0 * g1;
                b += 10.0 * g1;

                let d2 = ((nx - 0.96).powi(2) * 1.6 + (ny - 0.98).powi(2) * 1.8).sqrt();
                let g2 = (1.0 - d2 * 1.8).max(0.0).powi(2);
                r += 36.0 * g2;
                g += 4.0 * g2;
                b += 8.0 * g2;

                // Angled red streaks in the bottom-left and top-right corners.
                let lx = x as f32 / s;
                let ly = y as f32 / s;
                let from_bottom = H as f32 - ly;
                if lx < 280.0 && from_bottom < 210.0 {
                    let v = from_bottom - lx * 0.95;
                    let fade_x = (1.0 - lx / 260.0).clamp(0.0, 1.0);
                    let fade_y = (1.0 - from_bottom / 210.0).clamp(0.0, 1.0);
                    let bands: [(f32, f32, f32); 4] = [
                        (-28.0, 36.0, 150.0),
                        (48.0, 74.0, 100.0),
                        (86.0, 100.0, 70.0),
                        (112.0, 116.0, 60.0),
                    ];
                    for (a, bb, alpha) in bands {
                        let cover = (v - a + 0.7).clamp(0.0, 1.0) * (bb - v + 0.7).clamp(0.0, 1.0);
                        if cover > 0.0 {
                            let k = cover * fade_x * fade_y;
                            r += alpha * 0.85 * k;
                            g += alpha * 0.06 * k;
                            b += alpha * 0.12 * k;
                        }
                    }
                }
                let from_top = ly;
                let from_right = W as f32 - lx;
                if from_right < 240.0 && from_top < 180.0 {
                    let v = from_top - from_right * 0.9;
                    let fade = (1.0 - from_right / 230.0).clamp(0.0, 1.0) * (1.0 - from_top / 180.0).clamp(0.0, 1.0);
                    let bands: [(f32, f32, f32); 3] = [(-20.0, 18.0, 90.0), (28.0, 46.0, 60.0), (56.0, 66.0, 40.0)];
                    for (a, bb, alpha) in bands {
                        let cover = (v - a + 0.7).clamp(0.0, 1.0) * (bb - v + 0.7).clamp(0.0, 1.0);
                        if cover > 0.0 {
                            let k = cover * fade;
                            r += alpha * 0.8 * k;
                            g += alpha * 0.05 * k;
                            b += alpha * 0.1 * k;
                        }
                    }
                }

                let idx = ((y * self.w + x) * 4) as usize;
                self.px[idx] = b.clamp(0.0, 255.0) as u8;
                self.px[idx + 1] = g.clamp(0.0, 255.0) as u8;
                self.px[idx + 2] = r.clamp(0.0, 255.0) as u8;
                self.px[idx + 3] = 255;
            }
        }
    }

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
            let fr = fill_top[0] as f32 + (fill_bot[0] as f32 - fill_top[0] as f32) * ty;
            let fg = fill_top[1] as f32 + (fill_bot[1] as f32 - fill_top[1] as f32) * ty;
            let fb = fill_top[2] as f32 + (fill_bot[2] as f32 - fill_top[2] as f32) * ty;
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
                    self.blend_px(px, py, fr as u8, fg as u8, fb as u8, cov * fill_alpha);
                    if border_w > 0.0 && dist > -border_w - 0.5 {
                        let bcov = (0.5 - dist).clamp(0.0, 1.0) * (dist + border_w + 0.5).clamp(0.0, 1.0);
                        self.blend_px(px, py, border[0], border[1], border[2], bcov);
                    }
                }
            }
        }
    }

    fn disc(&mut self, cx: f32, cy: f32, r: f32, col: [u8; 3], glow_r: f32, glow_a: f32) {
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
                } else if glow_r > 0.0 && d < glow_r {
                    let g = (1.0 - d / glow_r).powi(2) * glow_a;
                    self.add_px(px, py, col[0] as f32, col[1] as f32, col[2] as f32, g);
                }
            }
        }
    }

    fn hline_fade(&mut self, x: i32, y: i32, w: i32, col: [u8; 3], a: f32) {
        for i in 0..w {
            let t = i as f32 / w.max(1) as f32;
            let k = (1.0 - (t - 0.5).abs() * 2.0).clamp(0.0, 1.0);
            self.blend_px(x + i, y, col[0], col[1], col[2], a * (0.25 + 0.75 * k));
        }
    }
}

fn card(c: &mut Canvas, s: f32, x: i32, y: i32, w: i32, h: i32, hover: f32) {
    c.glow_round_rect(
        x as f32 * s,
        y as f32 * s,
        w as f32 * s,
        h as f32 * s,
        12.0 * s,
        [20, 19, 22],
        [13, 12, 15],
        0.94,
        lerp_rgb([58, 40, 44], [214, 48, 66], hover * 0.7),
        1.1 * s,
        [214, 34, 54],
        8.0 * s,
        0.10 + 0.18 * hover,
    );
}

fn pill_secondary(c: &mut Canvas, s: f32, x: i32, y: i32, w: i32, h: i32, hover: f32, enabled: bool) {
    let a = if enabled { 0.95 } else { 0.55 };
    c.glow_round_rect(
        x as f32 * s,
        y as f32 * s,
        w as f32 * s,
        h as f32 * s,
        (h as f32 * 0.5) * s,
        lerp_rgb([32, 30, 34], [48, 28, 32], hover),
        lerp_rgb([22, 21, 24], [34, 20, 24], hover),
        a,
        lerp_rgb([70, 52, 56], [232, 56, 74], hover),
        1.1 * s,
        [220, 36, 56],
        7.0 * s,
        0.28 * hover,
    );
}

fn pill_primary(c: &mut Canvas, s: f32, x: i32, y: i32, w: i32, h: i32, hover: f32, pulse: f32, pressed: bool) {
    let top = if pressed { [176, 24, 40] } else { lerp_rgb([232, 46, 66], [250, 78, 92], hover) };
    let bot = if pressed { [132, 16, 30] } else { lerp_rgb([176, 24, 42], [206, 34, 54], hover) };
    c.glow_round_rect(
        x as f32 * s,
        y as f32 * s,
        w as f32 * s,
        h as f32 * s,
        (h as f32 * 0.5) * s,
        top,
        bot,
        1.0,
        [255, 120, 128],
        1.0 * s,
        [235, 36, 56],
        (8.0 + 4.0 * pulse) * s,
        0.28 + 0.32 * pulse + 0.12 * hover,
    );
}

fn fade_of(app: &App, h: Hover) -> f32 {
    fade_index(h).map(|i| app.fades[i]).unwrap_or(0.0)
}

fn pulse_amount(app: &App) -> f32 {
    if app.preview_mode {
        return app.preview_pulse;
    }
    if !matches!(phase(app), Phase::Ready | Phase::GameFound) {
        return 0.0;
    }
    let t = app.anim_start.elapsed().as_secs_f32();
    0.5 + 0.5 * (t * 2.2).sin()
}

unsafe fn paint_to_dib(
    ref_dc: HDC,
    w: i32,
    h: i32,
    s: f32,
    app: &App,
) -> Option<(HDC, gdi::HBITMAP, HGDIOBJ, *mut u8)> {
    load_fonts();
    let mem = CreateCompatibleDC(ref_dc);
    if mem.is_null() {
        return None;
    }
    let mut bmi: gdi::BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = std::mem::size_of::<gdi::BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h;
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
    SetBkMode(mem, TRANSPARENT as i32);

    {
        let slice = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        let mut c = Canvas { w, h, px: slice };
        c.fill_backdrop(s);

        // Red neon edge just inside the rounded window.
        let inset = 2.0 * s;
        c.glow_round_rect(
            inset,
            inset,
            w as f32 - inset * 2.0,
            h as f32 - inset * 2.0,
            14.0 * s,
            [0, 0, 0],
            [0, 0, 0],
            0.0,
            [232, 48, 68],
            1.4 * s,
            [220, 30, 50],
            7.0 * s,
            0.55,
        );

        // Title bar
        let tf = fade_of(app, Hover::MinBtn);
        let cf = fade_of(app, Hover::CloseBtn);
        pill_secondary(&mut c, s, MIN_X, WINBTN_Y, WINBTN_W, WINBTN_H, tf, true);
        c.glow_round_rect(
            CLOSE_X as f32 * s,
            WINBTN_Y as f32 * s,
            WINBTN_W as f32 * s,
            WINBTN_H as f32 * s,
            (WINBTN_H as f32 * 0.5) * s,
            lerp_rgb([32, 30, 34], [150, 28, 42], cf),
            lerp_rgb([22, 21, 24], [110, 18, 30], cf),
            0.95,
            lerp_rgb([70, 52, 56], [255, 90, 100], cf),
            1.1 * s,
            [220, 36, 56],
            7.0 * s,
            0.3 * cf,
        );

        // Hero + cards
        card(&mut c, s, LX, HERO_Y, LW, HERO_H, 0.0);
        let pulse = pulse_amount(app);
        pill_primary(
            &mut c,
            s,
            PRI_X,
            PRI_Y,
            PRI_W,
            PRI_H,
            fade_of(app, Hover::InstallBtn),
            pulse,
            app.pressed == Hover::InstallBtn,
        );
        pill_secondary(&mut c, s, BROWSE_X, SEC_Y, SEC_W, SEC_H, fade_of(app, Hover::BrowseBtn), true);
        pill_secondary(
            &mut c,
            s,
            UNINST_X,
            SEC_Y,
            SEC_W,
            SEC_H,
            fade_of(app, Hover::UninstallBtn),
            app.install_dir.is_some(),
        );

        for i in 0..4 {
            let col = i % 2;
            let row = i / 2;
            let x = LX + col * (CARD_W + CARD_GAP);
            let y = CARDS_Y + row * (CARD_H + CARD_GAP);
            card(&mut c, s, x, y, CARD_W, CARD_H, 0.0);
        }

        card(&mut c, s, LX, UPD_Y, LW, UPD_H, if app.has_update_banner() { 0.45 } else { 0.0 });
        if app.has_update_banner() {
            pill_primary(
                &mut c,
                s,
                UPD_BTN_X,
                UPD_BTN_Y,
                UPD_BTN_W,
                UPD_BTN_H,
                fade_of(app, Hover::UpdateBigBtn),
                0.15,
                app.pressed == Hover::UpdateBigBtn,
            );
        }

        // Only an active update download shows a progress bar.
        if app.update_downloading {
            let track_x = LX + 16;
            let track_y = UPD_Y + 60;
            let track_w = if app.has_update_banner() { UPD_BTN_X - track_x - 16 } else { LW - 32 };
            c.glow_round_rect(
                track_x as f32 * s, track_y as f32 * s, track_w as f32 * s, 6.0 * s,
                3.0 * s, [42, 42, 46], [36, 36, 40], 1.0,
                [0, 0, 0], 0.0, [0, 0, 0], 0.0, 0.0,
            );
            let t = if app.preview_mode { 0.35 } else { app.anim_start.elapsed().as_secs_f32() };
            let span = 0.34;
            let pos = (t * 0.55).fract();
            let start = pos * (1.0 + span) - span;
            let a = start.clamp(0.0, 1.0);
            let b = (start + span).clamp(0.0, 1.0);
            c.glow_round_rect(
                (track_x as f32 + a * track_w as f32) * s,
                track_y as f32 * s,
                ((b - a).max(0.02) * track_w as f32).max(4.0) * s,
                6.0 * s, 3.0 * s,
                [244, 70, 86], [190, 28, 46], 1.0,
                [0, 0, 0], 0.0, [230, 40, 60], 3.0 * s, 0.25,
            );
        }

        card(&mut c, s, LX, LINKS_Y, LW, LINKS_H, 0.0);
        let links = [
            (link_x(0), LINK_ROW1, Hover::Lang),
            (link_x(1), LINK_ROW1, Hover::CheckBtn),
            (link_x(2), LINK_ROW1, Hover::ZipBtn),
            (link_x(0), LINK_ROW2, Hover::ReportsLink),
            (link_x(1), LINK_ROW2, Hover::DataLink),
            (link_x(2), LINK_ROW2, Hover::DebugBtn),
        ];
        for (x, y, hv) in links {
            pill_secondary(&mut c, s, x, y, LINK_W, LINK_H, fade_of(app, hv), true);
        }

        card(&mut c, s, RX, CL_Y, RW, CL_H, 0.0);

        // status dot
        let (_, dot) = phase_text(app);
        c.disc(px(s, LX + 28) as f32, px(s, HERO_Y + 75) as f32, 4.2 * s, dot, 8.0 * s, 0.7);

        if app.lang_open {
            let top = drop_top();
            let dh = lang::COUNT as i32 * DROP_ROW + DROP_PAD * 2;
            c.glow_round_rect(
                link_x(0) as f32 * s,
                top as f32 * s,
                DROP_W as f32 * s,
                dh as f32 * s,
                10.0 * s,
                [26, 24, 28],
                [16, 15, 18],
                0.98,
                [214, 48, 66],
                1.2 * s,
                [220, 36, 56],
                10.0 * s,
                0.35,
            );
        }

        // focus ring
        if let Some(f) = app.focus {
            if let Some((x, y, fw, fh, rad)) = focus_rect(app, f) {
                c.glow_round_rect(
                    (x - 3) as f32 * s,
                    (y - 3) as f32 * s,
                    (fw + 6) as f32 * s,
                    (fh + 6) as f32 * s,
                    rad * s,
                    [0, 0, 0],
                    [0, 0, 0],
                    0.0,
                    [255, 150, 156],
                    1.6 * s,
                    [255, 70, 84],
                    6.0 * s,
                    0.45,
                );
            }
        }

        draw_changelog_bar(&mut c, s, app);
    }

    let changelog_end = changelog_max_scroll(app);
    // Fade changelog text near the top and bottom of its scrolling area.
    let fade_x0 = px(s, RX + 8).clamp(0, w);
    let fade_x1 = px(s, RX + RW - 16).clamp(0, w);
    let fade_top = px(s, CL_Y + 44).clamp(0, h);
    let fade_bottom = px(s, CL_Y + CL_H - 12).clamp(0, h);
    let fade_h = px(s, 16).max(1);
    let pixels = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
    let mut saved: Vec<(usize, usize, Vec<u8>)> = Vec::new();
    for y in fade_top..fade_bottom {
        let mut edge = fade_h;
        if app.changelog_scroll > 0.5 {
            edge = edge.min(y - fade_top);
        }
        if app.changelog_scroll < changelog_end {
            edge = edge.min(fade_bottom - 1 - y);
        }
        if edge < fade_h {
            let start = ((y * w + fade_x0) * 4) as usize;
            let len = ((fade_x1 - fade_x0).max(0) * 4) as usize;
            saved.push((start, edge as usize, pixels[start..start + len].to_vec()));
        }
    }
    draw_texts(mem, s, app);
    gdi::GdiFlush();
    let pixels = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
    for (start, edge, background) in saved {
        let alpha = edge as f32 / fade_h as f32;
        for (i, bg) in background.iter().enumerate() {
            if i % 4 != 3 {
                let fg = pixels[start + i] as f32;
                pixels[start + i] = (*bg as f32 + (fg - *bg as f32) * alpha).round() as u8;
            }
        }
    }
    // Keep `bmp` selected in `mem` so callers can BitBlt from `mem`;
    // caller restores `old_bmp` before deleting `bmp` and `mem`.
    Some((mem, bmp, old_bmp, bits as *mut u8))
}

fn focus_rect(app: &App, f: Hover) -> Option<(i32, i32, i32, i32, f32)> {
    Some(match f {
        Hover::InstallBtn => (PRI_X, PRI_Y, PRI_W, PRI_H, PRI_H as f32 * 0.5),
        Hover::BrowseBtn => (BROWSE_X, SEC_Y, SEC_W, SEC_H, SEC_H as f32 * 0.5),
        Hover::UninstallBtn => (UNINST_X, SEC_Y, SEC_W, SEC_H, SEC_H as f32 * 0.5),
        Hover::UpdateBigBtn if app.has_update_banner() => (UPD_BTN_X, UPD_BTN_Y, UPD_BTN_W, UPD_BTN_H, UPD_BTN_H as f32 * 0.5),
        Hover::Lang => (link_x(0), LINK_ROW1, LINK_W, LINK_H, LINK_H as f32 * 0.5),
        Hover::CheckBtn => (link_x(1), LINK_ROW1, LINK_W, LINK_H, LINK_H as f32 * 0.5),
        Hover::ZipBtn => (link_x(2), LINK_ROW1, LINK_W, LINK_H, LINK_H as f32 * 0.5),
        Hover::ReportsLink => (link_x(0), LINK_ROW2, LINK_W, LINK_H, LINK_H as f32 * 0.5),
        Hover::DataLink => (link_x(1), LINK_ROW2, LINK_W, LINK_H, LINK_H as f32 * 0.5),
        Hover::DebugBtn => (link_x(2), LINK_ROW2, LINK_W, LINK_H, LINK_H as f32 * 0.5),
        Hover::MinBtn => (MIN_X, WINBTN_Y, WINBTN_W, WINBTN_H, WINBTN_H as f32 * 0.5),
        Hover::CloseBtn => (CLOSE_X, WINBTN_Y, WINBTN_W, WINBTN_H, WINBTN_H as f32 * 0.5),
        _ => return None,
    })
}

fn draw_changelog_bar(c: &mut Canvas, s: f32, app: &App) {
    let lines = changelog_lines(app);
    let view = changelog_view_h();
    let content: f32 = lines.iter().map(|l| l.2 as f32).sum();
    if content <= view as f32 + 1.0 {
        return;
    }
    let track_h = view as f32;
    let thumb_h = (track_h * view as f32 / content).max(28.0);
    let max = (content - view as f32).max(1.0);
    let t = (app.changelog_scroll / max).clamp(0.0, 1.0);
    let y = CL_Y as f32 + 44.0 + t * (track_h - thumb_h);
    let x = (RX + RW - 12) as f32;
    c.glow_round_rect(x * s, (CL_Y + 44) as f32 * s, 3.0 * s, track_h * s, 1.5 * s, [40, 36, 40], [32, 30, 34], 0.8, [0, 0, 0], 0.0, [0, 0, 0], 0.0, 0.0);
    c.glow_round_rect(x * s, y * s, 3.0 * s, thumb_h * s, 1.5 * s, [220, 52, 70], [170, 30, 46], 0.95, [0, 0, 0], 0.0, [220, 40, 58], 4.0 * s, 0.3);
}

fn changelog_view_h() -> i32 {
    CL_H - 56
}

fn wrap_words(text: &str, max_chars: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if line.is_empty() {
            line.push_str(word);
        } else if line.chars().count() + 1 + word.chars().count() <= max_chars {
            line.push(' ');
            line.push_str(word);
        } else {
            out.push(std::mem::take(&mut line));
            line.push_str(word);
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// (kind, text, height)
fn changelog_lines(app: &App) -> Vec<(LineKind, String, i32)> {
    let entries = all_changelog_entries(app);
    let mut lines = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        if i > 0 {
            lines.push((LineKind::Blank, String::new(), 8));
        }
        let title = if e.date.is_empty() {
            e.tag.clone()
        } else {
            format!("{}   ·   {}", e.tag, e.date)
        };
        lines.push((LineKind::Version, title, 24));
        for (name, items) in [
            ("Added", &e.sections.added),
            ("Changed", &e.sections.changed),
            ("Fixed", &e.sections.fixed),
            ("Removed", &e.sections.removed),
        ] {
            if items.is_empty() {
                continue;
            }
            lines.push((LineKind::Section, name.to_string(), 20));
            for it in items {
                for (wi, part) in wrap_words(it, 52).into_iter().enumerate() {
                    let text = if wi == 0 { format!("•  {part}") } else { format!("    {part}") };
                    lines.push((LineKind::Item, text, CL_ROW));
                }
            }
        }
    }
    lines
}

fn changelog_max_scroll(app: &App) -> f32 {
    let content: i32 = changelog_lines(app).iter().map(|l| l.2).sum();
    (content - changelog_view_h()).max(0) as f32
}

fn all_changelog_entries(app: &App) -> Vec<Entry> {
    let mut entries = Vec::new();
    if let Some(online) = &app.online_changelog {
        entries.push(online.clone());
    }
    entries.extend(changelog::embedded_entries());
    entries
}

fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Center,
    Right,
}

unsafe fn make_font(size: i32, weight: i32) -> HGDIOBJ {
    let face = if INTER_LOADED.load(std::sync::atomic::Ordering::Relaxed) {
        "Inter"
    } else {
        "Segoe UI"
    };
    CreateFontW(
        -size,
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
        5,
        0,
        wide(face).as_ptr(),
    ) as HGDIOBJ
}

fn is_arabic(value: &str) -> bool {
    value.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c))
}

unsafe fn measure(dc: HDC, value: &str, size: i32, weight: i32) -> i32 {
    let font = make_font(size, weight);
    let old = SelectObject(dc, font);
    let w = wide(value);
    let len = if w.last() == Some(&0) { w.len() - 1 } else { w.len() };
    let mut extent: windows_sys::Win32::Foundation::SIZE = std::mem::zeroed();
    gdi::GetTextExtentPoint32W(dc, w.as_ptr(), len as i32, &mut extent);
    SelectObject(dc, old);
    DeleteObject(font);
    extent.cx
}

#[allow(clippy::too_many_arguments)]
unsafe fn put_px(dc: HDC, x: i32, y: i32, value: &str, size: i32, weight: i32, align: Align, color: COLORREF) {
    let font = make_font(size, weight);
    let old = SelectObject(dc, font);
    let w = wide(value);
    let len = if w.last() == Some(&0) { w.len() - 1 } else { w.len() };
    let mut extent: windows_sys::Win32::Foundation::SIZE = std::mem::zeroed();
    gdi::GetTextExtentPoint32W(dc, w.as_ptr(), len as i32, &mut extent);
    let left = match align {
        Align::Left => x,
        Align::Center => x - extent.cx / 2,
        Align::Right => x - extent.cx,
    };
    SetTextColor(dc, color);
    if is_arabic(value) {
        gdi::SetTextAlign(dc, gdi::TA_RTLREADING);
    }
    TextOutW(dc, left, y, w.as_ptr(), len as i32);
    if is_arabic(value) {
        gdi::SetTextAlign(dc, 0);
    }
    SelectObject(dc, old);
    DeleteObject(font);
}

#[allow(clippy::too_many_arguments)]
unsafe fn put(dc: HDC, s: f32, x: i32, y: i32, value: &str, size: i32, weight: i32, align: Align, color: COLORREF) {
    put_px(dc, px(s, x), px(s, y), value, px(s, size).max(8), weight, align, color);
}

unsafe fn wordmark(dc: HDC, s: f32, x: i32, y: i32, size: i32) {
    put(dc, s, x, y, "body", size, SEMI, Align::Left, WHITE);
    let bw = measure(dc, "body", px(s, size).max(8), SEMI);
    put_px(dc, px(s, x) + bw, px(s, y), "SOR", px(s, size).max(8), SEMI, Align::Left, RED_BRIGHT);
}

fn fit(dc: HDC, s: f32, text: &str, size: i32, weight: i32, max_w: i32) -> String {
    unsafe {
        let max_px = px(s, max_w);
        if measure(dc, text, px(s, size).max(8), weight) <= max_px {
            return text.to_string();
        }
        let mut chars: Vec<char> = text.chars().collect();
        while chars.len() > 1 {
            chars.pop();
            let cand: String = chars.iter().collect::<String>() + "…";
            if measure(dc, &cand, px(s, size).max(8), weight) <= max_px {
                return cand;
            }
        }
        "…".into()
    }
}

unsafe fn middle_ellipsis(dc: HDC, s: f32, text: &str, size: i32, weight: i32, max_w: i32) -> String {
    let max_px = px(s, max_w);
    let font_px = px(s, size).max(8);
    if measure(dc, text, font_px, weight) <= max_px {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let candidate = |keep: usize| -> String {
        let left = keep / 3;
        let right = keep - left;
        let mut out: String = chars[..left].iter().collect();
        out.push('…');
        out.extend(chars[chars.len() - right..].iter());
        out
    };
    let mut lo = 0;
    let mut hi = chars.len().saturating_sub(1);
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        if measure(dc, &candidate(mid), font_px, weight) <= max_px {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    candidate(lo)
}

unsafe fn status_details(dc: HDC, s: f32, app: &App) -> Vec<String> {
    let width = LW - 40;
    let warning = app.install_status == lang::tr().installed_warn;
    if app.install_tone == Tone::Err || warning {
        let message = app.install_status.replace('\r', " ").replace('\n', " ");
        if measure(dc, &message, px(s, 12).max(8), REGULAR) <= px(s, width) {
            return vec![message];
        }
        let words: Vec<&str> = message.split_whitespace().collect();
        let mut first = String::new();
        let mut i = 0;
        while i < words.len() {
            let next = if first.is_empty() { words[i].to_string() } else { format!("{} {}", first, words[i]) };
            if measure(dc, &next, px(s, 12).max(8), REGULAR) > px(s, width) {
                break;
            }
            first = next;
            i += 1;
        }
        if first.is_empty() {
            return vec![middle_ellipsis(dc, s, &message, 12, REGULAR, width)];
        }
        return vec![first, fit(dc, s, &words[i..].join(" "), 12, REGULAR, width)];
    }
    if let Some(dir) = &app.install_dir {
        return vec![middle_ellipsis(dc, s, &dir.display().to_string(), 12, REGULAR, width)];
    }
    let message = app.install_status
        .replace(" — press F8 (or RB + A) in game.", "")
        .replace(" — press F8 in game.", "")
        .replace(" — press F3 in game.", "")
        .replace("F8 (or RB + A)", "F3")
        .replace("F8", "F3");
    vec![fit(dc, s, &message, 12, REGULAR, width)]
}

unsafe fn draw_texts(dc: HDC, s: f32, app: &App) {
    // Title bar
    put(dc, s, 16, 6, "b", 22, SEMI, Align::Left, RED_BRIGHT);
    wordmark(dc, s, 34, 11, 14);
    put(dc, s, 118, 12, &format!("Loader  {}", update::VERSION), 12, MEDIUM, Align::Left, MUTED);
    put(dc, s, MIN_X + WINBTN_W / 2, 9, "–", 16, MEDIUM, Align::Center, SOFT);
    put(dc, s, CLOSE_X + WINBTN_W / 2, 9, "×", 16, MEDIUM, Align::Center, SOFT);

    // Keep underlying text from showing through the language menu.
    if app.lang_open {
        let top = drop_top();
        let dh = lang::COUNT as i32 * DROP_ROW + DROP_PAD * 2;
        gdi::ExcludeClipRect(dc, px(s, link_x(0)), px(s, top), px(s, link_x(0) + DROP_W), px(s, top + dh));
    }

    // Hero logo
    put(dc, s, LX + 16, HERO_Y - 2, "b", 50, SEMI, Align::Left, RED_BRIGHT);
    wordmark(dc, s, LX + 56, HERO_Y + 14, 30);
    put(dc, s, LX + LW - 18, HERO_Y + 22, update::VERSION, 13, MEDIUM, Align::Right, MUTED);

    let (status, _) = phase_text(app);
    let status = fit(dc, s, &status, 15, SEMI, LW - 58);
    put(dc, s, LX + 40, HERO_Y + 66, &status, 15, SEMI, Align::Left, WHITE);
    let details = status_details(dc, s, app);
    let detail_col = if app.install_tone == Tone::Err {
        ERRCOL
    } else if app.install_status == lang::tr().installed_warn {
        AMBER
    } else if app.install_dir.is_some() {
        SOFT
    } else {
        MUTED
    };
    for (i, detail) in details.iter().enumerate() {
        put(dc, s, LX + 18, HERO_Y + 89 + i as i32 * 16, detail, 12, REGULAR, Align::Left, detail_col);
    }

    put(
        dc,
        s,
        PRI_X + PRI_W / 2,
        PRI_Y + 11,
        primary_label(app),
        16,
        SEMI,
        Align::Center,
        WHITE,
    );
    let browse = if app.install_dir.is_some() { "CHANGE FOLDER" } else { "CHOOSE FOLDER" };
    put(dc, s, BROWSE_X + SEC_W / 2, SEC_Y + 5, browse, 11, SEMI, Align::Center, SOFT);
    put(
        dc,
        s,
        UNINST_X + SEC_W / 2,
        SEC_Y + 5,
        "UNINSTALL",
        11,
        SEMI,
        Align::Center,
        if app.install_dir.is_some() { SOFT } else { MUTED },
    );

    // Info cards
    let game_value = match app.game {
        PreviewGame::Loaded => "Loaded in game",
        PreviewGame::Running => "Game found",
        PreviewGame::NotRunning => "Not running",
        PreviewGame::Auto => "Checking…",
    };
    let install_value = if app.install_dir.is_none() {
        "Not installed"
    } else if app.outdated {
        "Needs refresh"
    } else {
        "Installed"
    };
    let game_value = if app.install_dir.is_none() && matches!(app.game, PreviewGame::NotRunning | PreviewGame::Auto) {
        install_value
    } else if matches!(app.game, PreviewGame::NotRunning) {
        install_value
    } else {
        game_value
    };
    let cards: [(&str, String); 4] = [
        ("GAME", game_value.to_string()),
        ("BODYSOR", update::VERSION.to_string()),
        ("MENU KEY", "F3".into()),
        ("VISESOR", "Works alongside viseSOR".into()),
    ];
    for (i, (label, value)) in cards.iter().enumerate() {
        let col = (i % 2) as i32;
        let row = (i / 2) as i32;
        let x = LX + col * (CARD_W + CARD_GAP);
        let y = CARDS_Y + row * (CARD_H + CARD_GAP);
        put(dc, s, x + 12, y + 8, label, 10, SEMI, Align::Left, RED_BRIGHT);
        let shown = fit(dc, s, value, 13, MEDIUM, CARD_W - 22);
        put(dc, s, x + 12, y + 26, &shown, 13, MEDIUM, Align::Left, WHITE);
    }

    // Update card
    let upd_top = if app.update_downloading { UPD_Y + 10 } else { UPD_Y + 21 };
    put(dc, s, LX + 16, upd_top, "UPDATES", 10, SEMI, Align::Left, RED_BRIGHT);
    let upd_line = if app.update_downloading {
        app.update_status_short.clone()
    } else if let Some(err) = &app.update_error {
        format!("Update failed: {err}")
    } else if app.has_update_banner() {
        format!("{} is ready to install", app.update_tag())
    } else if app.check_failed {
        "Could not check for updates".into()
    } else if app.update_status_short == "Offline" {
        "Offline — updates could not be checked".into()
    } else if app.update_checked_ok {
        format!("Up to date  ·  {}", update::VERSION)
    } else if app.update_status_short.is_empty() {
        "Checking for updates…".into()
    } else {
        app.update_status_short.clone()
    };
    let upd_col = if app.update_error.is_some() || app.check_failed {
        ERRCOL
    } else if app.has_update_banner() {
        AMBER
    } else {
        SOFT
    };
    let upd_width = if app.has_update_banner() { UPD_BTN_X - (LX + 16) - 16 } else { LW - 32 };
    let upd_shown = fit(dc, s, &upd_line, 13, MEDIUM, upd_width);
    put(dc, s, LX + 16, upd_top + 20, &upd_shown, 13, MEDIUM, Align::Left, upd_col);
    if app.has_update_banner() {
        let label = if app.update_manual_tag.is_some() && app.update_ready.is_none() {
            "OPEN PAGE"
        } else {
            "UPDATE NOW"
        };
        put(dc, s, UPD_BTN_X + UPD_BTN_W / 2, UPD_BTN_Y + 8, label, 12, SEMI, Align::Center, WHITE);
    }

    // Links
    let lang_name = lang::NAMES[lang::index().min(lang::COUNT - 1)];
    let labels = [
        (link_x(0), LINK_ROW1, lang_name),
        (link_x(1), LINK_ROW1, "Check updates"),
        (link_x(2), LINK_ROW1, "Install zip"),
        (link_x(0), LINK_ROW2, "Reports folder"),
        (link_x(1), LINK_ROW2, "Data folder"),
        (link_x(2), LINK_ROW2, "Debug report"),
    ];
    for (x, y, label) in labels {
        let shown = fit(dc, s, label, 11, MEDIUM, LINK_W - 10);
        put(dc, s, x + LINK_W / 2, y + 6, &shown, 11, MEDIUM, Align::Center, SOFT);
    }

    if app.lang_open {
        gdi::SelectClipRgn(dc, null_mut());
        let top = drop_top();
        for i in 0..lang::COUNT {
            let y = top + DROP_PAD + i as i32 * DROP_ROW;
            let selected = i == lang::index();
            put(
                dc,
                s,
                link_x(0) + 12,
                y + 3,
                lang::NAMES[i],
                12,
                if selected { SEMI } else { REGULAR },
                Align::Left,
                if selected { RED_BRIGHT } else { SOFT },
            );
        }
    }

    // Changelog
    put(dc, s, RX + 18, CL_Y + 14, "Changelog", 16, SEMI, Align::Left, WHITE);
    put(dc, s, RX + RW - 18, CL_Y + 18, "Added · Changed · Fixed · Removed", 11, REGULAR, Align::Right, MUTED);

    let lines = changelog_lines(app);
    let top = CL_Y + 44;
    let bottom = CL_Y + CL_H - 12;
    unsafe {
        gdi::IntersectClipRect(dc, px(s, RX + 8), px(s, top), px(s, RX + RW - 16), px(s, bottom));
    }
    let mut y = top as f32 - app.changelog_scroll;
    for (kind, text, rh) in &lines {
        let rhf = *rh as f32;
        if y + rhf >= top as f32 && y <= bottom as f32 {
            let yi = y.round() as i32;
            match kind {
                LineKind::Version => put(dc, s, RX + 18, yi, text, 14, SEMI, Align::Left, WHITE),
                LineKind::Section => put(dc, s, RX + 18, yi + 1, text, 12, SEMI, Align::Left, RED_BRIGHT),
                LineKind::Item => put(dc, s, RX + 18, yi, text, 12, REGULAR, Align::Left, SOFT),
                LineKind::Blank => {}
            }
        }
        y += rhf;
    }
    unsafe {
        gdi::SelectClipRgn(dc, null_mut());
    }
}

unsafe fn draw_flag(_dc: HDC, _s: f32, _x: i32, _y: i32, _lang: Lang) {}

fn px(scale: f32, value: i32) -> i32 {
    (value as f32 * scale).round() as i32
}

fn shorten(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let clipped: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}…", clipped.chars().take(max_chars.saturating_sub(1)).collect::<String>())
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
    if let Some(ref d) = app.install_dir {
        body.push_str(&crate::detected_other_mods_report(d));
    }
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


// ---------------------------------------------------------------------
// PNG preview exporter (--preview-dir <dir>)
// ---------------------------------------------------------------------


fn ready_clone() -> App {
    let mut ready = base_app(1.0);
    ready.preview_mode = true;
    ready.install_dir = Some(std::path::PathBuf::from(r"C:\Games\vodka-continued"));
    ready.outdated = false;
    ready.install_tone = Tone::Ok;
    ready.install_status = "Ready in C:\\Games\\vodka-continued — press F3 in game.".into();
    ready.game = PreviewGame::NotRunning;
    ready.update_checked_ok = true;
    ready.update_status_short = "Up to date".into();
    ready.preview_pulse = 0.85;
    ready.focus = Some(Hover::InstallBtn);
    ready
}

fn upd_clone() -> App {
    let mut upd = ready_clone();
    upd.focus = None;
    upd.preview_pulse = 0.0;
    upd.update_checked_ok = false;
    upd.preview_update_tag = Some("v0.10".into());
    upd.online_changelog = changelog::parse(
        "## v0.10 (available)\n### Added\n- Example notes shown when a newer release is available.\n",
    )
    .into_iter()
    .next();
    upd
}

pub fn render_previews(out_dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let installed = std::path::PathBuf::from(r"C:\Games\vodka-continued");

    let mut waiting = base_app(1.0);
    waiting.preview_mode = true;
    waiting.install_dir = None;
    waiting.outdated = false;
    waiting.install_tone = Tone::Neutral;
    waiting.install_status = "Choose your game folder to install bodySOR.".into();
    waiting.game = PreviewGame::NotRunning;
    waiting.update_checked_ok = true;
    waiting.update_status_short = "Up to date".into();
    waiting.preview_pulse = 0.0;
    render_one_preview(&waiting, px(1.0, W), px(1.0, H), &out_dir.join("01_waiting.png"))?;

    let mut ready = base_app(1.0);
    ready.preview_mode = true;
    ready.install_dir = Some(installed.clone());
    ready.outdated = false;
    ready.install_tone = Tone::Ok;
    ready.install_status = format!("Ready in C:\\Games\\vodka-continued — press F3 in game.");
    ready.game = PreviewGame::NotRunning;
    ready.update_checked_ok = true;
    ready.update_status_short = "Up to date".into();
    ready.preview_pulse = 0.85;
    ready.focus = Some(Hover::InstallBtn);
    render_one_preview(&ready, px(1.0, W), px(1.0, H), &out_dir.join("02_ready.png"))?;

    let mut injected = ready_clone();
    injected.focus = None;
    injected.game = PreviewGame::Loaded;
    injected.preview_pulse = 0.0;
    injected.install_status = "bodySOR is loaded in the game — press F3 to open the menu.".into();
    render_one_preview(&injected, px(1.0, W), px(1.0, H), &out_dir.join("03_injected.png"))?;

    let mut upd = ready_clone();
    upd.focus = None;
    upd.preview_pulse = 0.0;
    upd.update_checked_ok = false;
    upd.preview_update_tag = Some("v0.10".into());
    upd.preview_update_notes = vec!["A newer bodySOR is available.".into()];
    upd.online_changelog = changelog::parse(
        "## v0.10 (available)\n### Added\n- Example notes shown when a newer release is available.\n",
    )
    .into_iter()
    .next();
    render_one_preview(&upd, px(1.0, W), px(1.0, H), &out_dir.join("04_update_available.png"))?;

    let mut dl = upd_clone();
    dl.update_downloading = true;
    dl.update_status_short = "Downloading v0.10…".into();
    dl.preview_update_tag = Some("v0.10".into());
    render_one_preview(&dl, px(1.0, W), px(1.0, H), &out_dir.join("05_downloading.png"))?;

    let mut err = ready_clone();
    err.focus = None;
    err.preview_pulse = 0.0;
    err.install_tone = Tone::Err;
    err.install_status = "Could not install bodySOR: the game folder is not writable.".into();
    err.update_error = None;
    err.game = PreviewGame::NotRunning;
    render_one_preview(&err, px(1.0, W), px(1.0, H), &out_dir.join("06_error.png"))?;

    let mut scrolled = ready_clone();
    scrolled.focus = None;
    scrolled.preview_pulse = 0.4;
    scrolled.changelog_scroll = 220.0;
    scrolled.changelog_target = 220.0;
    render_one_preview(&scrolled, px(1.0, W), px(1.0, H), &out_dir.join("07_changelog_scrolled.png"))?;

    let mut dpi = ready_clone();
    dpi.scale = 1.5;
    dpi.preview_pulse = 0.7;
    dpi.focus = Some(Hover::InstallBtn);
    render_one_preview(&dpi, px(1.5, W), px(1.5, H), &out_dir.join("08_dpi_150.png"))?;

    // Kept for the older preview names.
    render_one_preview(&ready, px(1.0, W), px(1.0, H), &out_dir.join("loader_up_to_date.png"))?;
    render_one_preview(&upd, px(1.0, W), px(1.0, H), &out_dir.join("loader_update_available.png"))?;
    Ok(())
}

fn render_one_preview(app: &App, w: i32, h: i32, path: &std::path::Path) -> Result<(), String> {
    unsafe {
        let screen = gdi::GetDC(null_mut());
        let (mem, bmp, old_bmp, bits) = paint_to_dib(screen, w, h, app.scale, app).ok_or("CreateDIBSection failed")?;
        let raw = std::slice::from_raw_parts(bits, (w * h * 4) as usize);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for (src, dst) in raw.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = 255;
        }
        SelectObject(mem, old_bmp);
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
