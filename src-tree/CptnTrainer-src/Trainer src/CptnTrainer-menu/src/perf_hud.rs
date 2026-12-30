// CptnTrainer - a standalone in-game trainer
// Copyright (C) 2025-2026 CptnMath
//
// License: GNU Affero General Public License v3 with additional terms
// (attribution is mandatory in any reuse, including AI-generated output).
// See the LICENSE file at the repository root. This notice must not be
// removed.
//
// viseSOR Performance Overlay -- separate from the Trainer Perf cost panel.
// Off by default, zero cost when off. Measures real game simulation frames
// from game::actions::frame_hook and samples CPU/RAM/GPU/VRAM at ~2 Hz on
// a background thread using standard Windows APIs (dynamically loaded where
// needed). Any unreadable stat is hidden rather than faked.

use crate::model::Value;
use crate::overlay::Cmd;
use crate::paint::Colour;
use crate::settings::{self, Settings};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

pub const CORNER_NAMES: [&str; 4] = ["Top-Left", "Top-Right", "Bottom-Left", "Bottom-Right"];

const FRAME_CAP: usize = 120;
const GRAPH_POINTS: usize = 60;

#[derive(Clone, Debug)]
pub struct Config {
    pub enabled: bool,
    pub show_fps: bool,
    pub show_graph: bool,
    pub show_cpu: bool,
    pub show_ram: bool,
    pub show_gpu: bool,
    pub show_vram: bool,
    /// 0 = Top-Left, 1 = Top-Right, 2 = Bottom-Left, 3 = Bottom-Right
    pub corner: usize,
    pub scale: f32,
    pub opacity: u8,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            show_fps: true,
            show_graph: true,
            show_cpu: true,
            show_ram: true,
            show_gpu: true,
            show_vram: true,
            corner: 1, // Top-Right
            scale: 1.0,
            opacity: 90,
        }
    }
}

/// A point-in-time snapshot rendered by the HUD (also constructed with example
/// values in the preview harness only).
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    /// Presented output FPS (when a present-level counter is available).
    pub output_fps: Option<f32>,
    /// Base (rendered / simulation) FPS from game::actions::frame_hook.
    pub base_fps: Option<f32>,
    pub frame_ms: Option<f32>,
    pub avg_fps: Option<f32>,
    pub low_1pct_fps: Option<f32>,
    /// Recent frame times in milliseconds (oldest first), up to GRAPH_POINTS.
    pub graph_ms: Vec<f32>,
    pub cpu_pct: Option<f32>,
    pub ram_used_gb: Option<f32>,
    pub ram_total_gb: Option<f32>,
    pub gpu_pct: Option<f32>,
    pub vram_used_gb: Option<f32>,
    pub vram_total_gb: Option<f32>,
    /// Frame generation name from the probe wire, if it reports one.
    pub framegen: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct SysStats {
    cpu_pct: Option<f32>,
    ram_used_gb: Option<f32>,
    ram_total_gb: Option<f32>,
    gpu_pct: Option<f32>,
    vram_used_gb: Option<f32>,
    vram_total_gb: Option<f32>,
}

struct FrameRing {
    last: Option<Instant>,
    ms: VecDeque<f32>,
}

impl Default for FrameRing {
    fn default() -> Self {
        Self { last: None, ms: VecDeque::with_capacity(FRAME_CAP) }
    }
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static SAMPLER_RUNNING: AtomicBool = AtomicBool::new(false);
static CONFIG: OnceLock<RwLock<Config>> = OnceLock::new();
static BASE_FRAMES: OnceLock<Mutex<FrameRing>> = OnceLock::new();
static PRESENT_FRAMES: OnceLock<Mutex<FrameRing>> = OnceLock::new();
static SYS_STATS: OnceLock<RwLock<SysStats>> = OnceLock::new();

fn config_store() -> &'static RwLock<Config> {
    CONFIG.get_or_init(|| {
        let cfg = load_config();
        ENABLED.store(cfg.enabled, Ordering::Relaxed);
        if cfg.enabled {
            ensure_sampler_thread();
        }
        RwLock::new(cfg)
    })
}

fn load_config() -> Config {
    let doc = Settings::load();
    load_config_from_doc(&doc)
}

pub fn load_config_from_doc(doc: &Settings) -> Config {
    let mut c = Config::default();
    if doc.get("perf_hud.enabled").is_some() { c.enabled = doc.boolean("perf_hud.enabled"); }
    if doc.get("perf_hud.show_fps").is_some() { c.show_fps = doc.boolean("perf_hud.show_fps"); }
    if doc.get("perf_hud.show_graph").is_some() { c.show_graph = doc.boolean("perf_hud.show_graph"); }
    if doc.get("perf_hud.show_cpu").is_some() { c.show_cpu = doc.boolean("perf_hud.show_cpu"); }
    if doc.get("perf_hud.show_ram").is_some() { c.show_ram = doc.boolean("perf_hud.show_ram"); }
    if doc.get("perf_hud.show_gpu").is_some() { c.show_gpu = doc.boolean("perf_hud.show_gpu"); }
    if doc.get("perf_hud.show_vram").is_some() { c.show_vram = doc.boolean("perf_hud.show_vram"); }
    if let Some(v) = doc.integer("perf_hud.corner") {
        c.corner = (v.max(0) as usize).min(CORNER_NAMES.len() - 1);
    }
    if let Some(v) = doc.number("perf_hud.scale") {
        c.scale = (v as f32).clamp(0.75, 1.75);
    }
    if let Some(v) = doc.integer("perf_hud.opacity") {
        c.opacity = v.clamp(20, 100) as u8;
    }
    c
}

fn save_config(c: &Config) {
    settings::write_through(|doc| {
        doc.set("perf_hud.enabled", settings::boolean(c.enabled));
        doc.set("perf_hud.show_fps", settings::boolean(c.show_fps));
        doc.set("perf_hud.show_graph", settings::boolean(c.show_graph));
        doc.set("perf_hud.show_cpu", settings::boolean(c.show_cpu));
        doc.set("perf_hud.show_ram", settings::boolean(c.show_ram));
        doc.set("perf_hud.show_gpu", settings::boolean(c.show_gpu));
        doc.set("perf_hud.show_vram", settings::boolean(c.show_vram));
        doc.set("perf_hud.corner", settings::integer(c.corner as i64));
        doc.set("perf_hud.scale", settings::float(f64::from(c.scale)));
        doc.set("perf_hud.opacity", settings::integer(i64::from(c.opacity)));
    });
    #[cfg(test)]
    let _ = c;
}

/// Fast single-atomic check used in frame_hook and the HUD thread: zero cost when off.
#[inline]
pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn init() {
    let _ = config_store();
}

pub fn config() -> Config {
    config_store().read().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn set_enabled(on: bool) {
    let mut g = config_store().write().unwrap_or_else(|e| e.into_inner());
    g.enabled = on;
    ENABLED.store(on, Ordering::Relaxed);
    let copy = g.clone();
    drop(g);
    save_config(&copy);
    if on {
        ensure_sampler_thread();
    } else if let Some(m) = BASE_FRAMES.get()
        && let Ok(mut r) = m.lock()
    {
        r.last = None;
        r.ms.clear();
    }
}

/// Called from game::actions::frame_hook() only when is_enabled() is true.
pub fn record_base_frame() {
    let now = Instant::now();
    let ring = BASE_FRAMES.get_or_init(|| Mutex::new(FrameRing::default()));
    if let Ok(mut r) = ring.try_lock() {
        if let Some(prev) = r.last {
            let ms = now.duration_since(prev).as_secs_f32() * 1000.0;
            if ms > 0.2 && ms < 1000.0 {
                if r.ms.len() >= FRAME_CAP {
                    r.ms.pop_front();
                }
                r.ms.push_back(ms);
            }
        }
        r.last = Some(now);
    }
}

/// Optional present-level frame hook point (for output FPS with frame gen).
#[allow(dead_code)]
pub fn record_presented_frame() {
    if !is_enabled() {
        return;
    }
    let now = Instant::now();
    let ring = PRESENT_FRAMES.get_or_init(|| Mutex::new(FrameRing::default()));
    if let Ok(mut r) = ring.try_lock() {
        if let Some(prev) = r.last {
            let ms = now.duration_since(prev).as_secs_f32() * 1000.0;
            if ms > 0.2 && ms < 1000.0 {
                if r.ms.len() >= FRAME_CAP {
                    r.ms.pop_front();
                }
                r.ms.push_back(ms);
            }
        }
        r.last = Some(now);
    }
}

fn summarize_ring(ring: &FrameRing) -> Option<(f32, f32, f32, f32, Vec<f32>)> {
    if ring.ms.len() < 4 {
        return None;
    }
    if let Some(last) = ring.last
        && last.elapsed() > Duration::from_secs(2)
    {
        return None;
    }
    let n = ring.ms.len();
    let recent_n = n.min(12);
    let recent_avg_ms: f32 = ring.ms.iter().rev().take(recent_n).sum::<f32>() / recent_n as f32;
    let cur_fps = 1000.0 / recent_avg_ms.max(0.1);
    let avg_ms: f32 = ring.ms.iter().sum::<f32>() / n as f32;
    let avg_fps = 1000.0 / avg_ms.max(0.1);

    let mut sorted: Vec<f32> = ring.ms.iter().copied().collect();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let p99_idx = ((sorted.len() as f32 * 0.99).floor() as usize).min(sorted.len() - 1);
    let low_1pct_fps = 1000.0 / sorted[p99_idx].max(0.1);

    let skip = n.saturating_sub(GRAPH_POINTS);
    let graph: Vec<f32> = ring.ms.iter().skip(skip).copied().collect();
    Some((cur_fps, recent_avg_ms, avg_fps, low_1pct_fps, graph))
}

pub fn snapshot() -> Snapshot {
    let mut snap = Snapshot::default();
    if let Some(m) = PRESENT_FRAMES.get()
        && let Ok(r) = m.lock()
        && let Some((cur, ms, avg, low, graph)) = summarize_ring(&r)
    {
        snap.output_fps = Some(cur);
        snap.frame_ms = Some(ms);
        snap.avg_fps = Some(avg);
        snap.low_1pct_fps = Some(low);
        snap.graph_ms = graph;
    }
    if let Some(m) = BASE_FRAMES.get()
        && let Ok(r) = m.lock()
        && let Some((cur, ms, avg, low, graph)) = summarize_ring(&r)
    {
        snap.base_fps = Some(cur);
        if snap.output_fps.is_none() {
            snap.frame_ms = Some(ms);
            snap.avg_fps = Some(avg);
            snap.low_1pct_fps = Some(low);
            snap.graph_ms = graph;
        }
    }
    if let Some(rw) = SYS_STATS.get()
        && let Ok(st) = rw.read()
    {
        snap.cpu_pct = st.cpu_pct;
        snap.ram_used_gb = st.ram_used_gb;
        snap.ram_total_gb = st.ram_total_gb;
        snap.gpu_pct = st.gpu_pct;
        snap.vram_used_gb = st.vram_used_gb;
        snap.vram_total_gb = st.vram_total_gb;
    }
    snap.framegen = framegen_name();
    snap
}

/// Name reported by the probe wire, if any. "off" and empty are treated as none.
pub fn framegen_name() -> Option<String> {
    let wire = crate::probe::snapshot()?;
    let name = wire.framegen()?;
    let low = name.to_ascii_lowercase();
    if low == "off" || low == "none" || low == "disabled" {
        None
    } else {
        Some(name)
    }
}

pub fn debug_report_section() -> String {
    let cfg = config();
    let snap = snapshot();
    let mut out = String::new();
    out.push_str(&format!("enabled: {}\n", cfg.enabled));
    out.push_str("fps source: base game frame hook (game::actions::frame_hook). Presented output FPS is not measured; frame generation is not counted.\n");
    match snap.base_fps {
        Some(v) => out.push_str(&format!("base fps: {v:.1}\n")),
        None => out.push_str("base fps: unavailable\n"),
    }
    match snap.output_fps {
        Some(v) => out.push_str(&format!("output fps: {v:.1}\n")),
        None => out.push_str("output fps: not measured\n"),
    }
    match framegen_name() {
        Some(n) => out.push_str(&format!("frame generation: {n}\n")),
        None => out.push_str("frame generation: not reported\n"),
    }
    out
}

// ------------------------------------------------------------ Settings bridge

pub fn value(id: &str) -> Option<Value> {
    let rest = id.strip_prefix("perf_hud.")?;
    let c = config();
    match rest {
        "enabled" => Some(Value::Bool(c.enabled)),
        "show_fps" => Some(Value::Bool(c.show_fps)),
        "show_graph" => Some(Value::Bool(c.show_graph)),
        "show_cpu" => Some(Value::Bool(c.show_cpu)),
        "show_ram" => Some(Value::Bool(c.show_ram)),
        "show_gpu" => Some(Value::Bool(c.show_gpu)),
        "show_vram" => Some(Value::Bool(c.show_vram)),
        "corner" => Some(Value::Index(c.corner)),
        "scale" => Some(Value::Number(f64::from(c.scale))),
        "opacity" => Some(Value::Number(f64::from(c.opacity))),
        _ => None,
    }
}

pub fn set(id: &str, val: Value) -> Option<Result<Option<String>, String>> {
    let rest = id.strip_prefix("perf_hud.")?;
    if rest == "enabled" {
        if let Value::Bool(on) = val {
            set_enabled(on);
            return Some(Ok(None));
        }
        return None;
    }
    let mut g = config_store().write().unwrap_or_else(|e| e.into_inner());
    match (rest, val) {
        ("show_fps", Value::Bool(b)) => g.show_fps = b,
        ("show_graph", Value::Bool(b)) => g.show_graph = b,
        ("show_cpu", Value::Bool(b)) => g.show_cpu = b,
        ("show_ram", Value::Bool(b)) => g.show_ram = b,
        ("show_gpu", Value::Bool(b)) => g.show_gpu = b,
        ("show_vram", Value::Bool(b)) => g.show_vram = b,
        ("corner", Value::Index(i)) => g.corner = i.min(CORNER_NAMES.len() - 1),
        ("scale", Value::Number(v)) => g.scale = (v as f32).clamp(0.75, 1.75),
        ("opacity", Value::Number(v)) => g.opacity = v.round().clamp(20.0, 100.0) as u8,
        _ => return None,
    }
    let copy = g.clone();
    drop(g);
    save_config(&copy);
    Some(Ok(None))
}

// -------------------------------------------------- Background 2 Hz Sampler

fn ensure_sampler_thread() {
    #[cfg(all(windows, not(test)))]
    {
        if SAMPLER_RUNNING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("viseSOR-perf-hud".into())
            .spawn(|| {
                let mut sampler = win_sampler::WinSampler::new();
                while ENABLED.load(Ordering::Relaxed) && !crate::app::quit_requested() {
                    let st = sampler.sample();
                    let cell = SYS_STATS.get_or_init(|| RwLock::new(SysStats::default()));
                    if let Ok(mut w) = cell.write() {
                        *w = st;
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                SAMPLER_RUNNING.store(false, Ordering::Release);
            });
    }
}

#[cfg(all(windows, not(test)))]
mod win_sampler {
    use super::SysStats;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::GetSystemTimes;

    fn ft_u64(ft: FILETIME) -> u64 {
        (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime)
    }

    type PdhOpenQueryW = unsafe extern "system" fn(*const u16, usize, *mut isize) -> i32;
    type PdhAddEnglishCounterW = unsafe extern "system" fn(isize, *const u16, usize, *mut isize) -> i32;
    type PdhCollectQueryData = unsafe extern "system" fn(isize) -> i32;
    type PdhGetFormattedCounterArrayW = unsafe extern "system" fn(isize, u32, *mut u32, *mut u32, *mut c_void) -> i32;
    type PdhCloseQuery = unsafe extern "system" fn(isize) -> i32;

    #[repr(C)]
    struct PdhFmtCounterValueItemW {
        name: *mut u16,
        status: u32,
        _pad: u32,
        double_val: f64,
    }

    struct PdhGpu {
        query: isize,
        counter: isize,
        collect: PdhCollectQueryData,
        get_array: PdhGetFormattedCounterArrayW,
        close: PdhCloseQuery,
    }

    impl PdhGpu {
        fn try_init() -> Option<Self> {
            unsafe {
                let h = LoadLibraryA(b"pdh.dll\0".as_ptr());
                if h.is_null() { return None; }
                let open: PdhOpenQueryW = std::mem::transmute(GetProcAddress(h, b"PdhOpenQueryW\0".as_ptr())?);
                let add: PdhAddEnglishCounterW = std::mem::transmute(GetProcAddress(h, b"PdhAddEnglishCounterW\0".as_ptr())?);
                let collect: PdhCollectQueryData = std::mem::transmute(GetProcAddress(h, b"PdhCollectQueryData\0".as_ptr())?);
                let get_array: PdhGetFormattedCounterArrayW = std::mem::transmute(GetProcAddress(h, b"PdhGetFormattedCounterArrayW\0".as_ptr())?);
                let close: PdhCloseQuery = std::mem::transmute(GetProcAddress(h, b"PdhCloseQuery\0".as_ptr())?);

                let mut query = 0isize;
                if open(null(), 0, &mut query) != 0 { return None; }
                let path: Vec<u16> = "\\GPU Engine(*engtype_3D)\\Utilization Percentage\0".encode_utf16().collect();
                let mut counter = 0isize;
                if add(query, path.as_ptr(), 0, &mut counter) != 0 {
                    close(query);
                    return None;
                }
                let _ = collect(query);
                Some(Self { query, counter, collect, get_array, close })
            }
        }

        fn read_pct(&mut self) -> Option<f32> {
            const PDH_FMT_DOUBLE: u32 = 0x0000_0200;
            const PDH_MORE_DATA: i32 = 0x8000_07D2u32 as i32;
            unsafe {
                if (self.collect)(self.query) != 0 { return None; }
                let mut buf_size = 0u32;
                let mut item_count = 0u32;
                let r1 = (self.get_array)(self.counter, PDH_FMT_DOUBLE, &mut buf_size, &mut item_count, null_mut());
                if r1 != PDH_MORE_DATA || buf_size == 0 || item_count == 0 {
                    return None;
                }
                let mut buf = vec![0u8; buf_size as usize];
                let r2 = (self.get_array)(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut buf_size,
                    &mut item_count,
                    buf.as_mut_ptr().cast(),
                );
                if r2 != 0 { return None; }
                let items = std::slice::from_raw_parts(
                    buf.as_ptr().cast::<PdhFmtCounterValueItemW>(),
                    item_count as usize,
                );
                let mut sum = 0.0f64;
                let mut any = false;
                for it in items {
                    if it.status == 0 && it.double_val.is_finite() {
                        sum += it.double_val.max(0.0);
                        any = true;
                    }
                }
                any.then_some((sum as f32).clamp(0.0, 100.0))
            }
        }
    }

    impl Drop for PdhGpu {
        fn drop(&mut self) {
            unsafe { (self.close)(self.query); }
        }
    }

    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    const IID_IDXGIFACTORY1: Guid = Guid(0x770aae78, 0xf26f, 0x4dba, [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87]);
    const IID_IDXGIADAPTER3: Guid = Guid(0x645967a4, 0x1392, 0x4310, [0xa7, 0x98, 0x80, 0x53, 0xce, 0x3e, 0x93, 0xfd]);

    #[repr(C)]
    struct DxgiQueryVideoMemoryInfo {
        budget: u64,
        current_usage: u64,
        available_for_reservation: u64,
        current_reservation: u64,
    }

    type CreateDxgiFactory1 = unsafe extern "system" fn(*const Guid, *mut *mut c_void) -> i32;

    struct DxgiVram {
        adapter3: *mut c_void,
    }

    unsafe impl Send for DxgiVram {}

    impl DxgiVram {
        fn try_init() -> Option<Self> {
            unsafe {
                let h = LoadLibraryA(b"dxgi.dll\0".as_ptr());
                if h.is_null() { return None; }
                let create: CreateDxgiFactory1 = std::mem::transmute(GetProcAddress(h, b"CreateDXGIFactory1\0".as_ptr())?);
                let mut factory: *mut c_void = null_mut();
                if create(&IID_IDXGIFACTORY1, &mut factory) < 0 || factory.is_null() {
                    return None;
                }
                let f_vtbl = *(factory as *const *const *const c_void);
                let enum_adapters1: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 = std::mem::transmute(*f_vtbl.add(12));
                let f_release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*f_vtbl.add(2));

                let mut adapter1: *mut c_void = null_mut();
                let hr = enum_adapters1(factory, 0, &mut adapter1);
                f_release(factory);
                if hr < 0 || adapter1.is_null() {
                    return None;
                }

                let a_vtbl = *(adapter1 as *const *const *const c_void);
                let qi: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 = std::mem::transmute(*a_vtbl.add(0));
                let a_release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*a_vtbl.add(2));
                let mut adapter3: *mut c_void = null_mut();
                let qhr = qi(adapter1, &IID_IDXGIADAPTER3, &mut adapter3);
                a_release(adapter1);
                if qhr < 0 || adapter3.is_null() {
                    return None;
                }
                Some(Self { adapter3 })
            }
        }

        fn read_gb(&self) -> Option<(f32, f32)> {
            unsafe {
                let vtbl = *(self.adapter3 as *const *const *const c_void);
                let query: unsafe extern "system" fn(*mut c_void, u32, u32, *mut DxgiQueryVideoMemoryInfo) -> i32 = std::mem::transmute(*vtbl.add(14));
                let mut info = DxgiQueryVideoMemoryInfo {
                    budget: 0,
                    current_usage: 0,
                    available_for_reservation: 0,
                    current_reservation: 0,
                };
                if query(self.adapter3, 0, 0, &mut info) < 0 || info.budget == 0 {
                    return None;
                }
                let gb = 1024.0 * 1024.0 * 1024.0;
                Some((info.current_usage as f32 / gb, info.budget as f32 / gb))
            }
        }
    }

    impl Drop for DxgiVram {
        fn drop(&mut self) {
            unsafe {
                let vtbl = *(self.adapter3 as *const *const *const c_void);
                let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vtbl.add(2));
                release(self.adapter3);
            }
        }
    }

    pub struct WinSampler {
        prev_cpu: Option<(u64, u64, u64)>,
        pdh_gpu: Option<PdhGpu>,
        dxgi_vram: Option<DxgiVram>,
    }

    impl WinSampler {
        pub fn new() -> Self {
            Self {
                prev_cpu: read_cpu_times(),
                pdh_gpu: PdhGpu::try_init(),
                dxgi_vram: DxgiVram::try_init(),
            }
        }

        pub fn sample(&mut self) -> SysStats {
            let mut st = SysStats::default();
            if let Some((idle, kernel, user)) = read_cpu_times() {
                if let Some((pi, pk, pu)) = self.prev_cpu {
                    let di = idle.saturating_sub(pi);
                    let dt = kernel.saturating_sub(pk).saturating_add(user.saturating_sub(pu));
                    if dt > 0 {
                        let busy = dt.saturating_sub(di) as f64 / dt as f64;
                        st.cpu_pct = Some((busy * 100.0).clamp(0.0, 100.0) as f32);
                    }
                }
                self.prev_cpu = Some((idle, kernel, user));
            }
            unsafe {
                let mut ms: MEMORYSTATUSEX = std::mem::zeroed();
                ms.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
                if GlobalMemoryStatusEx(&mut ms) != 0 && ms.ullTotalPhys > 0 {
                    let gb = 1024.0 * 1024.0 * 1024.0;
                    let total = ms.ullTotalPhys as f64 / gb;
                    let used = ms.ullTotalPhys.saturating_sub(ms.ullAvailPhys) as f64 / gb;
                    st.ram_used_gb = Some(used as f32);
                    st.ram_total_gb = Some(total as f32);
                }
            }
            if let Some(g) = self.pdh_gpu.as_mut() {
                st.gpu_pct = g.read_pct();
            }
            if let Some(v) = self.dxgi_vram.as_ref()
                && let Some((used, budget)) = v.read_gb()
            {
                st.vram_used_gb = Some(used);
                st.vram_total_gb = Some(budget);
            }
            st
        }
    }

    fn read_cpu_times() -> Option<(u64, u64, u64)> {
        unsafe {
            let mut idle = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
            let mut kernel = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
            let mut user = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
            if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
                Some((ft_u64(idle), ft_u64(kernel), ft_u64(user)))
            } else {
                None
            }
        }
    }
}

// -------------------------------------------------- viseSOR-Styled HUD Drawing

fn fade(col: Colour, op: f32) -> Colour {
    [col[0], col[1], col[2], (f32::from(col[3]) * op.clamp(0.0, 1.0)).round() as u8]
}

/// Draws the live Performance Overlay onto cmds in 1080p virtual coordinates.
pub fn draw(cmds: &mut Vec<Cmd>, canvas_w: f32, canvas_h: f32) {
    if !is_enabled() {
        return;
    }
    let cfg = config();
    let snap = snapshot();
    draw_snapshot(cmds, canvas_w, canvas_h, &cfg, &snap);
}

/// Renders an explicit Snapshot + Config (used by both live HUD and preview).
pub fn draw_snapshot(cmds: &mut Vec<Cmd>, canvas_w: f32, canvas_h: f32, cfg: &Config, snap: &Snapshot) {
    let t = crate::vicex::current_theme();
    let op = f32::from(cfg.opacity) / 100.0;
    let s = cfg.scale.clamp(0.75, 1.75);

    let bg = fade(t.bg, op);
    let card = fade(t.card, op);
    let border = fade(t.border, op);
    let accent = fade(t.accent, op);
    let accent2 = fade(t.logo_accent, op);
    let text = fade(t.text, op);
    let dim = fade(t.text_dim, op);
    let muted = fade(t.text_muted, op);

    let has_fps = cfg.show_fps && (snap.output_fps.is_some() || snap.base_fps.is_some());
    let has_graph = cfg.show_graph && snap.graph_ms.len() >= 4;

    let mut stat_rows: Vec<(&'static str, String, Option<f32>)> = Vec::new();
    if cfg.show_cpu && let Some(v) = snap.cpu_pct {
        stat_rows.push(("CPU", format!("{v:.0}%"), Some(v / 100.0)));
    }
    if cfg.show_ram && let (Some(u), Some(tot)) = (snap.ram_used_gb, snap.ram_total_gb) {
        stat_rows.push(("RAM", format!("{u:.1} / {tot:.0} GB"), Some((u / tot.max(0.1)).clamp(0.0, 1.0))));
    }
    if cfg.show_gpu && let Some(v) = snap.gpu_pct {
        stat_rows.push(("GPU", format!("{v:.0}%"), Some(v / 100.0)));
    }
    if cfg.show_vram && let (Some(u), Some(tot)) = (snap.vram_used_gb, snap.vram_total_gb) {
        stat_rows.push(("VRAM", format!("{u:.1} / {tot:.1} GB"), Some((u / tot.max(0.1)).clamp(0.0, 1.0))));
    }

    let w = 256.0 * s;
    let pad = 12.0 * s;
    let mut h = 28.0 * s;
    if has_fps { h += 54.0 * s; }
    if has_graph { h += 46.0 * s; }
    if !stat_rows.is_empty() {
        h += 8.0 * s + stat_rows.len() as f32 * 22.0 * s;
    }
    if !has_fps && !has_graph && stat_rows.is_empty() {
        h += 26.0 * s;
    }
    h += 8.0 * s;

    let margin = 20.0;
    let x = match cfg.corner {
        0 | 2 => margin,
        _ => (canvas_w - w - margin).max(margin),
    };
    let y = match cfg.corner {
        0 | 1 => margin,
        _ => (canvas_h - h - margin).max(margin),
    };

    cmds.push(Cmd::RoundRect { x, y, w, h, radius: 10.0 * s, colour: border });
    cmds.push(Cmd::RoundRect {
        x: x + 1.0 * s,
        y: y + 1.0 * s,
        w: w - 2.0 * s,
        h: h - 2.0 * s,
        radius: 9.0 * s,
        colour: bg,
    });
    cmds.push(Cmd::Rect { x: x + 14.0 * s, y: y + 1.0 * s, w: (w - 28.0 * s) * 0.55, h: 2.0 * s, colour: accent });
    cmds.push(Cmd::Rect {
        x: x + 14.0 * s + (w - 28.0 * s) * 0.55,
        y: y + 1.0 * s,
        w: (w - 28.0 * s) * 0.45,
        h: 2.0 * s,
        colour: accent2,
    });

    cmds.push(Cmd::Text { x: x + pad, y: y + 8.0 * s, text: "viseSOR".into(), size: 11.5 * s, colour: accent });
    let mode_tag = if snap.output_fps.is_some() { "PERF" } else { "PERF · BASE" };
    cmds.push(Cmd::Label {
        x: x + pad,
        y: y + 9.0 * s,
        w: w - pad * 2.0,
        text: mode_tag.into(),
        size: 10.0 * s,
        colour: muted,
        align: 2,
    });

    let mut cy = y + 26.0 * s;

    if has_fps {
        let (main_fps, sub_base) = match (snap.output_fps, snap.base_fps) {
            (Some(out), Some(base)) => (out, Some(base)),
            (Some(out), None) => (out, None),
            (None, Some(base)) => (base, None),
            (None, None) => (0.0, None),
        };
        let fps_label = if snap.output_fps.is_some() { "FPS" } else { "BASE FPS" };
        cmds.push(Cmd::Text {
            x: x + pad,
            y: cy + 2.0 * s,
            text: format!("{main_fps:.0}"),
            size: 28.0 * s,
            colour: text,
        });
        let main_w = if main_fps >= 100.0 { 54.0 } else { 38.0 };
        cmds.push(Cmd::Text {
            x: x + pad + main_w * s,
            y: cy + 14.0 * s,
            text: fps_label.into(),
            size: 10.5 * s,
            colour: accent,
        });
        if let Some(base) = sub_base {
            cmds.push(Cmd::Text {
                x: x + pad + main_w * s,
                y: cy + 3.0 * s,
                text: format!("Base {base:.0}"),
                size: 10.0 * s,
                colour: dim,
            });
        }
        if let Some(fg) = snap.framegen.as_deref() {
            cmds.push(Cmd::Text {
                x: x + pad + (main_w + 52.0) * s,
                y: cy + 14.0 * s,
                text: fg.to_owned(),
                size: 9.5 * s,
                colour: dim,
            });
        }
        if let Some(ms) = snap.frame_ms {
            cmds.push(Cmd::Label {
                x: x + pad,
                y: cy + 8.0 * s,
                w: w - pad * 2.0,
                text: format!("{ms:.1} ms"),
                size: 13.0 * s,
                colour: dim,
                align: 2,
            });
        }
        let mut sub_parts = Vec::new();
        if let Some(avg) = snap.avg_fps { sub_parts.push(format!("AVG {avg:.0}")); }
        if let Some(low) = snap.low_1pct_fps { sub_parts.push(format!("1% LOW {low:.0}")); }
        if !sub_parts.is_empty() {
            cmds.push(Cmd::Text {
                x: x + pad,
                y: cy + 34.0 * s,
                text: sub_parts.join("   ·   "),
                size: 10.5 * s,
                colour: dim,
            });
        }
        cy += 52.0 * s;
    }

    if has_graph {
        let gx = x + pad;
        let gw = w - pad * 2.0;
        let gh = 36.0 * s;
        cmds.push(Cmd::RoundRect { x: gx, y: cy, w: gw, h: gh, radius: 5.0 * s, colour: card });
        let max_ms = snap
            .graph_ms
            .iter()
            .copied()
            .fold(25.0f32, f32::max)
            .clamp(20.0, 66.0);
        let ref_y = cy + gh - (16.67 / max_ms).clamp(0.05, 0.95) * (gh - 6.0 * s) - 3.0 * s;
        cmds.push(Cmd::Line {
            x1: gx + 4.0 * s,
            y1: ref_y,
            x2: gx + gw - 4.0 * s,
            y2: ref_y,
            width: 1.0,
            colour: fade(t.divider, op * 0.7),
        });
        let pts = &snap.graph_ms;
        let step_x = (gw - 8.0 * s) / (pts.len().saturating_sub(1)).max(1) as f32;
        for i in 0..pts.len().saturating_sub(1) {
            let x1 = gx + 4.0 * s + i as f32 * step_x;
            let x2 = gx + 4.0 * s + (i + 1) as f32 * step_x;
            let y1 = cy + gh - 3.0 * s - (pts[i] / max_ms).clamp(0.0, 1.0) * (gh - 6.0 * s);
            let y2 = cy + gh - 3.0 * s - (pts[i + 1] / max_ms).clamp(0.0, 1.0) * (gh - 6.0 * s);
            let col = if pts[i + 1] > 25.0 { fade([245, 178, 62, 255], op) } else { accent };
            cmds.push(Cmd::Line { x1, y1, x2, y2, width: 1.8 * s, colour: col });
        }
        cy += gh + 10.0 * s;
    }

    if !stat_rows.is_empty() {
        cmds.push(Cmd::Rect { x: x + pad, y: cy, w: w - pad * 2.0, h: 1.0, colour: fade(t.divider, op) });
        cy += 7.0 * s;
        for (lbl, val, frac) in stat_rows {
            cmds.push(Cmd::Text { x: x + pad, y: cy, text: lbl.into(), size: 11.0 * s, colour: muted });
            cmds.push(Cmd::Label {
                x: x + pad,
                y: cy,
                w: w - pad * 2.0,
                text: val,
                size: 11.0 * s,
                colour: text,
                align: 2,
            });
            if let Some(f) = frac {
                let bx = x + pad;
                let bw = w - pad * 2.0;
                let by = cy + 14.5 * s;
                cmds.push(Cmd::RoundRect { x: bx, y: by, w: bw, h: 2.8 * s, radius: 1.4 * s, colour: card });
                if f > 0.01 {
                    let bar_col = if f > 0.90 { fade([248, 92, 106, 255], op) } else { accent };
                    cmds.push(Cmd::RoundRect {
                        x: bx,
                        y: by,
                        w: (bw * f).max(3.0 * s),
                        h: 2.8 * s,
                        radius: 1.4 * s,
                        colour: bar_col,
                    });
                }
            }
            cy += 22.0 * s;
        }
    } else if !has_fps && !has_graph {
        cmds.push(Cmd::Text {
            x: x + pad,
            y: cy + 4.0 * s,
            text: "Waiting for frame data...".into(),
            size: 11.0 * s,
            colour: muted,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_by_default_and_config_roundtrips() {
        let def = Config::default();
        assert!(!def.enabled);
        let mut doc = Settings::empty();
        doc.set("perf_hud.enabled", settings::boolean(true));
        doc.set("perf_hud.corner", settings::integer(3));
        doc.set("perf_hud.scale", settings::float(1.25));
        doc.set("perf_hud.opacity", settings::integer(75));
        doc.set("perf_hud.show_gpu", settings::boolean(false));
        let loaded = load_config_from_doc(&doc);
        assert!(loaded.enabled);
        assert_eq!(loaded.corner, 3);
        assert!((loaded.scale - 1.25).abs() < 0.01);
        assert_eq!(loaded.opacity, 75);
        assert!(!loaded.show_gpu);
    }

    #[test]
    fn frame_ring_computes_fps_avg_and_1pct_low() {
        let mut ring = FrameRing::default();
        ring.last = Some(Instant::now());
        for _ in 0..99 { ring.ms.push_back(10.0); }
        ring.ms.push_back(40.0);
        let (cur, _ms, avg, low, graph) = summarize_ring(&ring).expect("summary");
        assert!(cur > 70.0 && cur < 105.0);
        assert!(avg > 90.0 && avg < 102.0);
        assert!(low < 30.0);
        assert_eq!(graph.len(), GRAPH_POINTS);
    }
}

#[cfg(test)]
mod persist_round_trip {
    use super::*;

    #[test]
    fn perf_hud_survives_real_save_and_load() {
        let _ = std::fs::remove_file(crate::settings::settings_file());
        set_enabled(true);
        let doc = crate::settings::Settings::load();
        assert_eq!(doc.get("perf_hud.enabled").and_then(|v| v.as_bool()), Some(true));
        let loaded = load_config();
        assert!(loaded.enabled);
        set_enabled(false);
        let loaded = load_config();
        assert!(!loaded.enabled);
    }
}
