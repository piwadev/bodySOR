//! Height (body size), 30 Face Shape bone sliders, and 8 Clothes Fit bone sliders
//! for GTA VI 1.0.2.1.
//!
//! Faithfully ported from ACDevkit/Kerosene `src/bodyshape.cpp` (MIT / GPL-3.0,
//! crediting Modmee Character Editor, KLVS and Z-ROX, and SixNG/OpenVI).
//!
//! - **Height (100%..125%)**: writes the ped's 4 entity/attachment matrices
//!   (`+0x40`, `+0x28 -> +0x160/+0x1E0`, `+0x38 -> +0x50`) w-slots `+0x1C/+0x2C`
//!   every frame while active, never below the character's natural size.
//! - **Face Shape (30 sliders)** and **Clothes Fit (8 sliders)**: installs
//!   Kerosene's verified 19-byte trampoline hook on `kSkelPose (0x04DA5740)`
//!   once any face/fit slider is non-zero, and applies bone offsets + rebuilds
//!   object-space transforms via `kSkelUpdate (0x04DA4DB0)`.
//! - All memory reads and game calls are guarded; prologue mismatches disable
//!   only the pose hook cleanly without affecting body sliders or clothing.

use std::sync::atomic::{AtomicI32, AtomicPtr, AtomicUsize, Ordering};

use bodysor_core::sliders::{FACE_CONTROLS, FIT_CONTROLS, FaceKind, HEIGHT_MAX_PCT, HEIGHT_MIN_PCT};

use super::mem;

const IMAGE_SIZE_MAX: usize = 0x0B06_D000;
const BONE_INDEX_RVA: usize = 0x0007_46E0;
const SKEL_UPDATE_RVA: usize = 0x04DA_4DB0;
const SKEL_POSE_RVA: usize = 0x04DA_5740;
const WORLD_POS_RVA: usize = 0x04FB_4F10;
const WORLD_ROT_RVA: usize = 0x0512_9280;

const SIG_BONE_INDEX: [u8; 16] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x38,
];
const SIG_SKEL_UPDATE: [u8; 16] = [
    0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x8B, 0x81, 0xD4, 0x01, 0x00, 0x00, 0x85, 0xC0, 0x7E, 0x4A,
];
const SIG_WORLD_POS: [u8; 16] = [
    0x56, 0x57, 0x48, 0x83, 0xEC, 0x68, 0xC5, 0xF8, 0x29, 0x74, 0x24, 0x50, 0x41, 0x83, 0xF8, 0xFF,
];
const SIG_WORLD_ROT: [u8; 16] = [
    0x56, 0x57, 0x48, 0x81, 0xEC, 0x98, 0x00, 0x00, 0x00, 0xC5, 0x78, 0x29, 0x8C, 0x24, 0x80, 0x00,
];
const SIG_SKEL_POSE: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x28,
    0x01, 0x00, 0x00,
];

const MAX_SIZE: f32 = 1.25;
const FIT_AXIAL_START: usize = 6;
const FIT_HI_CM: f32 = 10.0;

/// Garment and axial bones for Clothes Fit (exact table from Kerosene `bodyshape.cpp`).
const FIT_BONES: &[(&str, usize)] = &[
    // 5 = Bust of the Clothes
    ("gm_bra_c_spine4_c", 5),
    ("gm_bra_l_breast01_c", 5),
    ("gm_bra_l_breast02_c", 5),
    ("gm_bra_l_breast02_i", 5),
    ("gm_bra_l_breast02_o", 5),
    ("gm_bra_l_breast03_c", 5),
    ("gm_bra_l_breast03_i", 5),
    ("gm_bra_l_breast03_o", 5),
    ("gm_bra_l_breast04_c", 5),
    ("gm_bra_l_breast04_i", 5),
    ("gm_bra_l_strap01_c", 5),
    ("gm_bra_r_breast01_c", 5),
    ("gm_bra_r_breast02_c", 5),
    ("gm_bra_r_breast02_i", 5),
    ("gm_bra_r_breast02_o", 5),
    ("gm_bra_r_breast03_c", 5),
    ("gm_bra_r_breast03_i", 5),
    ("gm_bra_r_breast03_o", 5),
    ("gm_bra_r_breast04_c", 5),
    ("gm_bra_r_breast04_i", 5),
    ("gm_bra_r_strap01_c", 5),
    // 0 = Chest
    ("gm_u01_spine4_cb", 0),
    ("gm_u01_spine4_cf", 0),
    ("gm_u01_spine4_lb", 0),
    ("gm_u01_spine4_lf", 0),
    ("gm_u01_spine4_ls", 0),
    ("gm_u01_spine4_rb", 0),
    ("gm_u01_spine4_rf", 0),
    ("gm_u01_spine4_rs", 0),
    ("gm_u01_spine5_cb", 0),
    ("gm_u01_spine5_cf", 0),
    ("gm_u01_spine5_lb", 0),
    ("gm_u01_spine5_lf", 0),
    ("gm_u01_spine5_rb", 0),
    ("gm_u01_spine5_rf", 0),
    ("gm_u02_spine4_cb", 0),
    ("gm_u02_spine4_cf", 0),
    ("gm_u02_spine4_lb", 0),
    ("gm_u02_spine4_lf", 0),
    ("gm_u02_spine4_ls", 0),
    ("gm_u02_spine4_rb", 0),
    ("gm_u02_spine4_rf", 0),
    ("gm_u02_spine4_rs", 0),
    // 1 = Waist
    ("gm_u01_spine1_cb", 1),
    ("gm_u01_spine1_cf", 1),
    ("gm_u01_spine1_lb", 1),
    ("gm_u01_spine1_lf", 1),
    ("gm_u01_spine1_ls", 1),
    ("gm_u01_spine1_rb", 1),
    ("gm_u01_spine1_rf", 1),
    ("gm_u01_spine1_rs", 1),
    ("gm_u01_spine2_cb", 1),
    ("gm_u01_spine2_cf", 1),
    ("gm_u01_spine2_lb", 1),
    ("gm_u01_spine2_lf", 1),
    ("gm_u01_spine2_ls", 1),
    ("gm_u01_spine2_rb", 1),
    ("gm_u01_spine2_rf", 1),
    ("gm_u01_spine2_rs", 1),
    ("gm_u01_spine3_cb", 1),
    ("gm_u01_spine3_cf", 1),
    ("gm_u01_spine3_lb", 1),
    ("gm_u01_spine3_lf", 1),
    ("gm_u01_spine3_ls", 1),
    ("gm_u01_spine3_rb", 1),
    ("gm_u01_spine3_rf", 1),
    ("gm_u01_spine3_rs", 1),
    // 2 = Hips
    ("gm_u01_pelvis_cb", 2),
    ("gm_u01_pelvis_cf", 2),
    ("gm_u01_pelvis_lb", 2),
    ("gm_u01_pelvis_lf", 2),
    ("gm_u01_pelvis_ls", 2),
    ("gm_u01_pelvis_rb", 2),
    ("gm_u01_pelvis_rf", 2),
    ("gm_u01_pelvis_rs", 2),
    ("gm_l01_pelvis_cb", 2),
    ("gm_l01_pelvis_cf", 2),
    ("gm_l01_pelvis_lb", 2),
    ("gm_l01_pelvis_lf", 2),
    ("gm_l01_pelvis_ls", 2),
    ("gm_l01_pelvis_rb", 2),
    ("gm_l01_pelvis_rf", 2),
    ("gm_l01_pelvis_rs", 2),
    // 3 = Legs
    ("gm_l01_l_thigh01_cb", 3),
    ("gm_l01_l_thigh01_cf", 3),
    ("gm_l01_l_thigh01_in", 3),
    ("gm_l01_l_thigh01_out", 3),
    ("gm_l01_r_thigh01_cb", 3),
    ("gm_l01_r_thigh01_cf", 3),
    ("gm_l01_r_thigh01_in", 3),
    ("gm_l01_r_thigh01_out", 3),
    ("gm_l01_l_calf01_cb", 3),
    ("gm_l01_l_calf01_cf", 3),
    ("gm_l01_r_calf01_cb", 3),
    ("gm_l01_r_calf01_cf", 3),
    // 4 = Shoulders
    ("gm_u01_l_clavicle_c", 4),
    ("gm_u01_r_clavicle_c", 4),
    ("gm_u01_l_upperarm01_c", 4),
    ("gm_u01_r_upperarm01_c", 4),
    ("gm_u01_neck1_cb", 4),
    ("gm_u01_neck1_cf", 4),
    // 6 = Shoulder Width (axial)
    ("skel_l_upperarm", 6),
    ("skel_r_upperarm", 6),
    // 7 = Arm Length (axial)
    ("skel_l_forearm", 7),
    ("skel_r_forearm", 7),
    ("skel_l_hand", 7),
    ("skel_r_hand", 7),
];

/// Desired live morph state for the active character.
#[derive(Clone, Debug)]
pub struct MorphTargets {
    /// Height percentage in `100.0..=125.0` (100 = character default).
    pub height_pct: f32,
    /// 30 Face Shape slider percentages in `-100.0..=100.0`.
    pub face_pct: [f32; 30],
    /// 8 Clothes Fit slider values in cm (`lo..=10.0`).
    pub fit_cm: [f32; 8],
}

impl Default for MorphTargets {
    fn default() -> Self {
        Self {
            height_pct: 100.0,
            face_pct: [0.0; 30],
            fit_cm: [0.0; 8],
        }
    }
}

impl MorphTargets {
    pub fn any_face(&self) -> bool {
        self.face_pct.iter().any(|&v| v.abs() > 0.01)
    }

    pub fn any_fit(&self) -> bool {
        self.fit_cm.iter().any(|&v| v.abs() > 0.01)
    }

    pub fn any_height(&self) -> bool {
        self.height_pct > HEIGHT_MIN_PCT + 0.05
    }
}

/// Computes lowercase Jenkins One-At-A-Time hash (matching Kerosene `util::joaat`).
#[inline]
pub fn joaat(s: &str) -> u32 {
    let mut h: u32 = 0;
    for b in s.bytes() {
        let c = if b.is_ascii_uppercase() { b + 32 } else { b };
        h = h.wrapping_add(u32::from(c));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h = h.wrapping_add(h << 15);
    h
}

/// Computes the exact face bone delta (in bone units: scale share or metres)
/// from a slider percentage in `-100..=100`, clamped to Kerosene's safe adult limits.
#[inline]
pub fn face_value(idx: usize, pct: f32) -> f32 {
    let Some(ctl) = FACE_CONTROLS.get(idx) else {
        return 0.0;
    };
    let p = pct.clamp(-100.0, 100.0);
    let raw = if p >= 0.0 {
        (p / 100.0) * ctl.hi
    } else {
        (-p / 100.0) * ctl.lo
    };
    raw.clamp(ctl.lo, ctl.hi)
}

/// Computes the desired entity matrix w-slot value (`size - 1.0`) from
/// height percentage (`100..=125`) and the character's natural size.
#[inline]
pub fn size_want_delta(height_pct: f32, natural_size: f32) -> f32 {
    let nat = natural_size.clamp(0.85, 1.05);
    let pct = height_pct.clamp(HEIGHT_MIN_PCT, HEIGHT_MAX_PCT);
    let scaled = (nat * (pct / 100.0)).clamp(nat, MAX_SIZE);
    scaled - 1.0
}

// ============================================================================
//  Height (Entity Matrix Size)
// ============================================================================

/// Reads the ped's current matrix size (`1.0 + m[7]`), or `None` if unreadable.
pub fn size_now(ped: usize) -> Option<f32> {
    if ped == 0 {
        return None;
    }
    let mut raw = [0u8; 64];
    if !mem::read(ped + 0x40, &mut raw) {
        return None;
    }
    let w1 = f32::from_le_bytes(raw[0x1C..0x20].try_into().ok()?);
    let w2 = f32::from_le_bytes(raw[0x2C..0x30].try_into().ok()?);
    if !w1.is_finite() || !w2.is_finite() || w1.abs() > 0.3 || (w1 - w2).abs() > 1e-5 {
        return None;
    }
    Some(1.0 + w1)
}

/// Writes `want` (`size - 1.0`) into the four ped matrices that carry body scale.
/// Matches Kerosene `sizeSet()` exactly.
///
/// # Safety
/// Must only be called on GTA VI's script thread with a valid `CPed*`.
pub unsafe fn size_set(ped: usize, want: f32) -> bool {
    if ped == 0 || !want.is_finite() || want.abs() > 0.30 {
        return false;
    }
    let mut pm_raw = [0u8; 64];
    if !mem::read(ped + 0x40, &mut pm_raw) {
        return false;
    }
    let pm_x = f32::from_le_bytes(pm_raw[48..52].try_into().unwrap());
    let pm_y = f32::from_le_bytes(pm_raw[52..56].try_into().unwrap());
    let pm_z = f32::from_le_bytes(pm_raw[56..60].try_into().unwrap());

    let oa = mem::read_u64(ped + 0x28).unwrap_or(0) as usize;
    let ob = mem::read_u64(ped + 0x38).unwrap_or(0) as usize;
    let mats = [
        ped + 0x40,
        if oa > 0x10000 { oa + 0x160 } else { 0 },
        if oa > 0x10000 { oa + 0x1E0 } else { 0 },
        if ob > 0x10000 { ob + 0x50 } else { 0 },
    ];

    let mut wrote = false;
    for &mat in &mats {
        if mat == 0 {
            continue;
        }
        let mut raw = [0u8; 64];
        if !mem::read(mat, &mut raw) {
            continue;
        }
        let w1 = f32::from_le_bytes(raw[0x1C..0x20].try_into().unwrap());
        let w2 = f32::from_le_bytes(raw[0x2C..0x30].try_into().unwrap());
        let mx = f32::from_le_bytes(raw[48..52].try_into().unwrap());
        let my = f32::from_le_bytes(raw[52..56].try_into().unwrap());
        let mz = f32::from_le_bytes(raw[56..60].try_into().unwrap());
        if !w1.is_finite()
            || !w2.is_finite()
            || w1.abs() > 0.3
            || w2.abs() > 0.3
            || (w1 - w2).abs() > 1e-5
        {
            continue;
        }
        if (mx - pm_x).abs() > 1.0 || (my - pm_y).abs() > 1.0 || (mz - pm_z).abs() > 1.0 {
            continue;
        }
        if (w1 - want).abs() < 1e-5 {
            continue;
        }
        let b = want.to_le_bytes();
        if mem::write(mat + 0x1C, &b) && mem::write(mat + 0x2C, &b) {
            wrote = true;
        }
    }
    wrote
}

// ============================================================================
//  Skeleton Pose Hook (Face Shape & Clothes Fit)
// ============================================================================

#[derive(Clone, Copy)]
struct FaceEnt {
    slot: i32,
    bone: i32,
    t: [f32; 3],
    s: [f32; 3],
    lt: [f32; 3],
    bt: [f32; 3],
    ls: [f32; 3],
    bs: [f32; 3],
    seen: bool,
}

impl Default for FaceEnt {
    fn default() -> Self {
        Self {
            slot: -1,
            bone: -1,
            t: [0.0; 3],
            s: [1.0; 3],
            lt: [0.0; 3],
            bt: [0.0; 3],
            ls: [0.0; 3],
            bs: [1.0; 3],
            seen: false,
        }
    }
}

struct FaceSet {
    skel: usize,
    n: usize,
    slots: i32,
    e: [FaceEnt; 48],
}

impl Default for FaceSet {
    fn default() -> Self {
        Self {
            skel: 0,
            n: 0,
            slots: 0,
            e: [FaceEnt::default(); 48],
        }
    }
}

#[derive(Clone, Copy, Default)]
struct FitEnt {
    slot: i32,
    grp: usize,
    lt: [f32; 3],
    bt: [f32; 3],
    seen: bool,
}

struct FitSet {
    skel: usize,
    n: usize,
    slots: i32,
    off: [f32; 8],
    e: [FitEnt; 128],
}

impl Default for FitSet {
    fn default() -> Self {
        Self {
            skel: 0,
            n: 0,
            slots: 0,
            off: [0.0; 8],
            e: [FitEnt::default(); 128],
        }
    }
}

static GAME_BASE: AtomicUsize = AtomicUsize::new(0);
/// 0 = unchecked, 1 = pose hook installed & live, -1 = unavailable/unsupported on this build.
static POSE_HOOK_STATE: AtomicI32 = AtomicI32::new(0);
static LIVE_FACE: AtomicPtr<FaceSet> = AtomicPtr::new(std::ptr::null_mut());
static LIVE_FIT: AtomicPtr<FitSet> = AtomicPtr::new(std::ptr::null_mut());

// Triple-buffered sets so the lock-free pose callback never reads freed memory.
static mut FACE_RING: [FaceSet; 3] = [
    FaceSet { skel: 0, n: 0, slots: 0, e: [FaceEnt { slot: -1, bone: -1, t: [0.0; 3], s: [1.0; 3], lt: [0.0; 3], bt: [0.0; 3], ls: [0.0; 3], bs: [1.0; 3], seen: false }; 48] },
    FaceSet { skel: 0, n: 0, slots: 0, e: [FaceEnt { slot: -1, bone: -1, t: [0.0; 3], s: [1.0; 3], lt: [0.0; 3], bt: [0.0; 3], ls: [0.0; 3], bs: [1.0; 3], seen: false }; 48] },
    FaceSet { skel: 0, n: 0, slots: 0, e: [FaceEnt { slot: -1, bone: -1, t: [0.0; 3], s: [1.0; 3], lt: [0.0; 3], bt: [0.0; 3], ls: [0.0; 3], bs: [1.0; 3], seen: false }; 48] },
];
static mut FACE_NEXT: usize = 0;

static mut FIT_RING: [FitSet; 3] = [
    FitSet { skel: 0, n: 0, slots: 0, off: [0.0; 8], e: [FitEnt { slot: -1, grp: 0, lt: [0.0; 3], bt: [0.0; 3], seen: false }; 128] },
    FitSet { skel: 0, n: 0, slots: 0, off: [0.0; 8], e: [FitEnt { slot: -1, grp: 0, lt: [0.0; 3], bt: [0.0; 3], seen: false }; 128] },
    FitSet { skel: 0, n: 0, slots: 0, off: [0.0; 8], e: [FitEnt { slot: -1, grp: 0, lt: [0.0; 3], bt: [0.0; 3], seen: false }; 128] },
];
static mut FIT_NEXT: usize = 0;

#[repr(C)]
struct HookPage {
    magic: u64,
    target: u64,
    cb: AtomicUsize,
    busy: AtomicI32,
    installed: u32,
    saved: [u8; 24],
    tramp: u64,
    stub: [u8; 0x60],
    tramp_code: [u8; 0x40],
}

static HOOK_PAGE: AtomicPtr<HookPage> = AtomicPtr::new(std::ptr::null_mut());

#[inline]
fn qrot(q: &[f32; 4], v: &[f32; 3]) -> [f32; 3] {
    let tx = 2.0 * (q[1] * v[2] - q[2] * v[1]);
    let ty = 2.0 * (q[2] * v[0] - q[0] * v[2]);
    let tz = 2.0 * (q[0] * v[1] - q[1] * v[0]);
    [
        v[0] + q[3] * tx + (q[1] * tz - q[2] * ty),
        v[1] + q[3] * ty + (q[2] * tx - q[0] * tz),
        v[2] + q[3] * tz + (q[0] * ty - q[1] * tx),
    ]
}

#[inline]
fn vlen(v: &[f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn sig_ok(base: usize, rva: usize, expected: &[u8]) -> bool {
    mem::read_vec(base + rva, expected.len()).is_some_and(|b| b == expected)
}

/// Checks whether the pose-hook helpers exist in this game build.
pub fn pose_helpers_ok(base: usize) -> bool {
    base != 0
        && sig_ok(base, BONE_INDEX_RVA, &SIG_BONE_INDEX)
        && sig_ok(base, SKEL_UPDATE_RVA, &SIG_SKEL_UPDATE)
        && sig_ok(base, WORLD_POS_RVA, &SIG_WORLD_POS)
        && sig_ok(base, WORLD_ROT_RVA, &SIG_WORLD_ROT)
}

pub fn pose_hook_active() -> bool {
    POSE_HOOK_STATE.load(Ordering::Relaxed) == 1
}

/// Runs inside the game's skeleton pose routine (`kSkelPose`) after the game finishes
/// posing a skeleton. Applies active Face Shape and Clothes Fit offsets lock-free.
unsafe extern "win64" fn pose_callback(skel: usize) {
    let base = GAME_BASE.load(Ordering::Relaxed);
    if base == 0 || skel == 0 {
        return;
    }
    let mut dirty = false;

    // 1. Face shape bone offsets & scales
    let face_ptr = LIVE_FACE.load(Ordering::Acquire);
    if !face_ptr.is_null() {
        let s = unsafe { &mut *face_ptr };
        if s.skel == skel {
            let buf = unsafe { *(skel as *const usize) };
            let n = unsafe { *((skel + 0x1D8) as *const i32) };
            if buf != 0 && n == s.slots {
                for i in 0..s.n {
                    let e = &mut s.e[i];
                    if e.slot < 0 || e.slot >= n {
                        continue;
                    }
                    let d = (buf + (e.slot as usize) * 48) as *mut f32;
                    unsafe {
                        if !e.seen
                            || *d.add(4) != e.lt[0]
                            || *d.add(5) != e.lt[1]
                            || *d.add(6) != e.lt[2]
                        {
                            e.bt = [*d.add(4), *d.add(5), *d.add(6)];
                        }
                        if !e.seen
                            || *d.add(8) != e.ls[0]
                            || *d.add(9) != e.ls[1]
                            || *d.add(10) != e.ls[2]
                        {
                            e.bs = [*d.add(8), *d.add(9), *d.add(10)];
                        }
                        let nt = [e.bt[0] + e.t[0], e.bt[1] + e.t[1], e.bt[2] + e.t[2]];
                        let ns = [e.bs[0] * e.s[0], e.bs[1] * e.s[1], e.bs[2] * e.s[2]];
                        if (nt[0] + nt[1] + nt[2] + ns[0] + ns[1] + ns[2]).is_finite() {
                            *d.add(4) = nt[0];
                            *d.add(5) = nt[1];
                            *d.add(6) = nt[2];
                            *d.add(8) = ns[0];
                            *d.add(9) = ns[1];
                            *d.add(10) = ns[2];
                            e.lt = nt;
                            e.ls = ns;
                            e.seen = true;
                            dirty = true;
                        }
                    }
                }
            }
        }
    }

    // 2. Clothes fit & axial shoulder/arm bone offsets
    let fit_ptr = LIVE_FIT.load(Ordering::Acquire);
    if !fit_ptr.is_null() {
        let s = unsafe { &mut *fit_ptr };
        if s.skel == skel {
            let buf = unsafe { *(skel as *const usize) };
            let n = unsafe { *((skel + 0x1D8) as *const i32) };
            if buf != 0 && n == s.slots {
                for i in 0..s.n {
                    let e = &mut s.e[i];
                    if e.slot < 0 || e.slot >= n {
                        continue;
                    }
                    let d = (buf + (e.slot as usize) * 48) as *mut f32;
                    unsafe {
                        if !e.seen
                            || *d.add(4) != e.lt[0]
                            || *d.add(5) != e.lt[1]
                            || *d.add(6) != e.lt[2]
                        {
                            e.bt = [*d.add(4), *d.add(5), *d.add(6)];
                        }
                        if e.grp >= FIT_AXIAL_START {
                            let al = vlen(&e.bt);
                            let ao = s.off[e.grp].max(0.0) * if e.grp == 7 { 0.5 } else { 1.0 };
                            if al.is_finite() && al >= 0.01 {
                                let k = 1.0 + ao / al;
                                let at = [e.bt[0] * k, e.bt[1] * k, e.bt[2] * k];
                                *d.add(4) = at[0];
                                *d.add(5) = at[1];
                                *d.add(6) = at[2];
                                e.lt = at;
                                e.seen = true;
                                dirty = true;
                            }
                        } else {
                            let len = (e.bt[1] * e.bt[1] + e.bt[2] * e.bt[2]).sqrt();
                            if len.is_finite() {
                                let mut o = if len < 0.01 { 0.0 } else { s.off[e.grp] };
                                if o < -len * 0.8 {
                                    o = -len * 0.8;
                                }
                                let ul = if len < 0.01 { 1.0 } else { len };
                                let nt = [
                                    e.bt[0],
                                    e.bt[1] + (e.bt[1] / ul) * o,
                                    e.bt[2] + (e.bt[2] / ul) * o,
                                ];
                                *d.add(4) = nt[0];
                                *d.add(5) = nt[1];
                                *d.add(6) = nt[2];
                                e.lt = nt;
                                e.seen = true;
                                dirty = true;
                            }
                        }
                    }
                }
            }
        }
    }

    if dirty {
        let upd: unsafe extern "win64" fn(usize) =
            unsafe { std::mem::transmute(base + SKEL_UPDATE_RVA) };
        unsafe { upd(skel) };
    }
}

/// Ensures the `kSkelPose (0x04DA5740)` trampoline hook is installed once needed.
#[cfg(windows)]
pub unsafe fn ensure_pose_hook(base: usize) -> bool {
    let st = POSE_HOOK_STATE.load(Ordering::Relaxed);
    if st == 1 {
        return true;
    }
    if st == -1 {
        return false;
    }
    GAME_BASE.store(base, Ordering::Relaxed);
    if !pose_helpers_ok(base) || !sig_ok(base, SKEL_POSE_RVA, &SIG_SKEL_POSE) {
        POSE_HOOK_STATE.store(-1, Ordering::Relaxed);
        super::bodysor_bridge::diag_log(
            "pose_morphs: kSkelPose prologue mismatch (another mod hooked it or different build); face/fit disabled",
        );
        return false;
    }

    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualProtect,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenThread, ResumeThread,
        SuspendThread, THREAD_GET_CONTEXT, THREAD_SUSPEND_RESUME,
    };

    let page = unsafe {
        VirtualAlloc(
            std::ptr::null(),
            std::mem::size_of::<HookPage>(),
            MEM_COMMIT | MEM_RESERVE,
            PAGE_EXECUTE_READWRITE,
        )
    } as *mut HookPage;
    if page.is_null() {
        POSE_HOOK_STATE.store(-1, Ordering::Relaxed);
        return false;
    }
    unsafe { std::ptr::write_bytes(page, 0, 1) };
    let h = unsafe { &mut *page };
    let target = base + SKEL_POSE_RVA;
    h.magic = 0x3145_534F_5052_4F53; // "SORPOSE1"
    h.target = target as u64;
    h.cb = AtomicUsize::new(pose_callback as usize);
    h.busy = AtomicI32::new(0);
    h.saved[..19].copy_from_slice(&SIG_SKEL_POSE);

    // Build trampoline: 19 saved bytes + FF 25 00000000 + u64(target + 19)
    h.tramp_code[..19].copy_from_slice(&SIG_SKEL_POSE);
    h.tramp_code[19..25].copy_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
    let back = (target + 19) as u64;
    h.tramp_code[25..33].copy_from_slice(&back.to_le_bytes());
    h.tramp = h.tramp_code.as_ptr() as u64;

    // Build stub matching Kerosene's exact x64 register-preserving sequence.
    let mut off = 0usize;
    let emit = |buf: &mut [u8], o: &mut usize, bytes: &[u8]| {
        buf[*o..*o + bytes.len()].copy_from_slice(bytes);
        *o += bytes.len();
    };
    let emit_rel32 = |buf: &mut [u8], o: &mut usize, dst_addr: usize| {
        let next_ip = buf.as_ptr() as usize + *o + 4;
        let rel = (dst_addr as isize - next_ip as isize) as i32;
        buf[*o..*o + 4].copy_from_slice(&rel.to_le_bytes());
        *o += 4;
    };

    let tramp_field = (&raw const h.tramp) as usize;
    let busy_field = (&raw const h.busy) as usize;
    let cb_field = (&raw const h.cb) as usize;

    emit(&mut h.stub, &mut off, &[0x53, 0x56, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xCB]);
    emit(&mut h.stub, &mut off, &[0xFF, 0x15]);
    emit_rel32(&mut h.stub, &mut off, tramp_field);
    emit(&mut h.stub, &mut off, &[0x48, 0x89, 0xC6, 0xF0, 0xFF, 0x05]);
    emit_rel32(&mut h.stub, &mut off, busy_field);
    emit(&mut h.stub, &mut off, &[0x48, 0x8B, 0x05]);
    emit_rel32(&mut h.stub, &mut off, cb_field);
    emit(&mut h.stub, &mut off, &[0x48, 0x85, 0xC0, 0x74, 0x05, 0x48, 0x89, 0xD9, 0xFF, 0xD0]);
    emit(&mut h.stub, &mut off, &[0xF0, 0xFF, 0x0D]);
    emit_rel32(&mut h.stub, &mut off, busy_field);
    emit(&mut h.stub, &mut off, &[0x48, 0x89, 0xF0, 0x48, 0x83, 0xC4, 0x28, 0x5E, 0x5B, 0xC3]);

    // Build 19-byte absolute jump: FF 25 00000000 <stub_addr> + 5x NOP
    let mut jmp = [0x90u8; 19];
    jmp[0..6].copy_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
    let stub_addr = h.stub.as_ptr() as u64;
    jmp[6..14].copy_from_slice(&stub_addr.to_le_bytes());

    // Suspend sibling threads briefly while patching kSkelPose.
    let pid = unsafe { GetCurrentProcessId() };
    let me = unsafe { GetCurrentThreadId() };
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    let mut threads = Vec::with_capacity(64);
    if !snap.is_null() && snap != -1isize as _ {
        let mut te: THREADENTRY32 = unsafe { std::mem::zeroed() };
        te.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        if unsafe { Thread32First(snap, &mut te) } != 0 {
            loop {
                if te.th32OwnerProcessID == pid && te.th32ThreadID != me {
                    let th = unsafe {
                        OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT, 0, te.th32ThreadID)
                    };
                    if !th.is_null() {
                        threads.push((th, false));
                    }
                }
                if unsafe { Thread32Next(snap, &mut te) } == 0 {
                    break;
                }
            }
        }
        unsafe { CloseHandle(snap) };
    }
    for (th, held) in &mut threads {
        if unsafe { SuspendThread(*th) } != u32::MAX {
            *held = true;
        }
    }

    let mut old_prot = 0u32;
    let patched = unsafe {
        VirtualProtect(target as *const _, 19, PAGE_EXECUTE_READWRITE, &mut old_prot) != 0
    };
    if patched {
        unsafe {
            std::ptr::copy_nonoverlapping(jmp.as_ptr(), target as *mut u8, 19);
            let mut tmp = 0u32;
            VirtualProtect(target as *const _, 19, old_prot, &mut tmp);
            FlushInstructionCache(GetCurrentProcess(), target as *const _, 19);
        }
    }
    for (th, held) in threads {
        if held {
            unsafe { ResumeThread(th) };
        }
        unsafe { CloseHandle(th) };
    }

    if patched {
        h.installed = 1;
        HOOK_PAGE.store(page, Ordering::Release);
        POSE_HOOK_STATE.store(1, Ordering::Relaxed);
        super::bodysor_bridge::diag_log("pose_morphs: installed kSkelPose hook for face & fit sliders");
        true
    } else {
        POSE_HOOK_STATE.store(-1, Ordering::Relaxed);
        super::bodysor_bridge::diag_log("pose_morphs: VirtualProtect failed on kSkelPose");
        false
    }
}

#[cfg(not(windows))]
pub unsafe fn ensure_pose_hook(_base: usize) -> bool {
    false
}

// ============================================================================
//  Skeleton inspection + Face / Fit binding
// ============================================================================

struct Skel {
    obj: usize,
    buf: usize,
    n: i32,
    n0: u32,
    count: u32,
}

impl Skel {
    fn slot_tab(&self) -> usize {
        self.buf + ((2 * self.n as usize) + 1) * 48
    }

    fn slot_of(&self, bone: i32) -> i32 {
        if bone < 0 || bone >= self.count as i32 {
            return -1;
        }
        let mut raw = [0u8; 2];
        if !mem::read(self.slot_tab() + (bone as usize) * 2, &mut raw) {
            return -1;
        }
        let s = i16::from_le_bytes(raw) as i32;
        if s < 0 || s >= self.n { -1 } else { s }
    }

    fn parent_of(&self, bone: i32) -> i32 {
        if bone < 0 {
            return -1;
        }
        let mut raw = [0u8; 2];
        if (bone as u32) < self.n0 {
            let sd = mem::read_u64(self.obj + 0x18).unwrap_or(0) as usize;
            let par0 = if sd > 0x10000 {
                mem::read_u64(sd + 0x40).unwrap_or(0) as usize
            } else {
                0
            };
            if par0 > 0x10000 && mem::read(par0 + (bone as usize) * 2, &mut raw) {
                return i16::from_le_bytes(raw) as i32;
            }
        } else {
            let par1 = mem::read_u64(self.obj + 0x198).unwrap_or(0) as usize;
            if par1 > 0x10000 && mem::read(par1 + ((bone as u32 - self.n0) as usize) * 2, &mut raw) {
                return i16::from_le_bytes(raw) as i32;
            }
        }
        -1
    }
}

fn in_image(base: usize, addr: usize) -> bool {
    addr >= base && addr < base.saturating_add(IMAGE_SIZE_MAX)
}


#[cfg(windows)]
unsafe fn open_skel(base: usize, ped: usize) -> Option<Skel> {
    if ped < 0x10000 {
        return None;
    }
    let vt = mem::read_u64(ped)? as usize;
    if !in_image(base, vt) {
        return None;
    }
    let getter = mem::read_u64(vt + 0xA8)? as usize;
    if !in_image(base, getter) {
        return None;
    }
    let obj = unsafe { super::vehguard::guarded4(getter, ped as u64, 0, 0, 0) } as usize;
    if obj < 0x10000 {
        return None;
    }
    let buf = mem::read_u64(obj)? as usize;
    let p = mem::read_u32(obj + 0x14)?;
    let n0 = mem::read_u32(obj + 0x1D0)?;
    let count = mem::read_u32(obj + 0x1D4)?;
    let n = mem::read_u32(obj + 0x1D8)? as i32;
    if buf < 0x10000 || n <= 0 || n > 2048 || count == 0 || count > 4096 || p == 0 || p > 48 || n0 > count {
        return None;
    }
    let needed = (2 * (n as usize) + 1) * 48 + (count as usize) * 4;
    let mut probe = [0u8; 4];
    if !mem::read(buf, &mut probe) || !mem::read(buf + needed.saturating_sub(4), &mut probe) {
        return None;
    }
    Some(Skel { obj, buf, n, n0, count })
}

#[cfg(windows)]
unsafe fn bone_index(base: usize, skel: usize, name: &str) -> i32 {
    let id = joaat(name);
    let mut ix: i32 = -1;
    let ok = unsafe {
        super::vehguard::guarded4(base + BONE_INDEX_RVA, skel as u64, u64::from(id), &mut ix as *mut i32 as u64, 0)
    } & 0xFF != 0;
    if ok { ix } else { -1 }
}

#[repr(C, align(16))]
#[derive(Default)]
struct V4 {
    x: f32,
    y: f32,
    z: f32,
    w: f32,
}

#[cfg(windows)]
unsafe fn world_pos(base: usize, skel: usize, bone: i32) -> Option<[f32; 3]> {
    if bone < 0 {
        return None;
    }
    let mut v = V4::default();
    unsafe {
        super::vehguard::guarded4(base + WORLD_POS_RVA, skel as u64, &mut v as *mut V4 as u64, bone as u32 as u64, 0);
    }
    if !(v.x + v.y + v.z).is_finite() {
        return None;
    }
    Some([v.x, v.y, v.z])
}

#[cfg(windows)]
unsafe fn world_rot(base: usize, skel: usize, bone: i32) -> Option<[f32; 4]> {
    if bone < 0 {
        return None;
    }
    let mut v = V4::default();
    unsafe {
        super::vehguard::guarded4(base + WORLD_ROT_RVA, skel as u64, &mut v as *mut V4 as u64, bone as u32 as u64, 0);
    }
    if !(v.x + v.y + v.z + v.w).is_finite() {
        return None;
    }
    Some([v.x, v.y, v.z, v.w])
}

fn norm3(v: &mut [f32; 3]) -> bool {
    let l = vlen(v);
    if !(l > 1e-6) {
        return false;
    }
    v[0] /= l;
    v[1] /= l;
    v[2] /= l;
    true
}


/// Rebinds all 30 Face Shape bone offsets to the player's current skeleton.
#[cfg(windows)]
pub unsafe fn bind_face(base: usize, ped: usize, targets: &MorphTargets) -> bool {
    if !targets.any_face() {
        LIVE_FACE.store(std::ptr::null_mut(), Ordering::Release);
        return true;
    }
    if !unsafe { ensure_pose_hook(base) } {
        return false;
    }
    let Some(s) = (unsafe { open_skel(base, ped) }) else {
        return false;
    };
    let el = match unsafe { world_pos(base, s.obj, bone_index(base, s.obj, "fb_l_eyeball")) } {
        Some(v) => v,
        None => return false,
    };
    let er = match unsafe { world_pos(base, s.obj, bone_index(base, s.obj, "fb_r_eyeball")) } {
        Some(v) => v,
        None => return false,
    };
    let hd = match unsafe { world_pos(base, s.obj, bone_index(base, s.obj, "skel_head")) } {
        Some(v) => v,
        None => return false,
    };
    let nk = match unsafe { world_pos(base, s.obj, bone_index(base, s.obj, "skel_neck1")) } {
        Some(v) => v,
        None => return false,
    };

    let mut side = [el[0] - er[0], el[1] - er[1], el[2] - er[2]];
    let mut up = [hd[0] - nk[0], hd[1] - nk[1], hd[2] - nk[2]];
    if !norm3(&mut side) {
        return false;
    }
    let du = up[0] * side[0] + up[1] * side[1] + up[2] * side[2];
    for i in 0..3 {
        up[i] -= side[i] * du;
    }
    if !norm3(&mut up) {
        return false;
    }
    let mut fwd = [
        side[1] * up[2] - side[2] * up[1],
        side[2] * up[0] - side[0] * up[2],
        side[0] * up[1] - side[1] * up[0],
    ];
    let em = [
        (el[0] + er[0]) * 0.5 - hd[0],
        (el[1] + er[1]) * 0.5 - hd[1],
        (el[2] + er[2]) * 0.5 - hd[2],
    ];
    if fwd[0] * em[0] + fwd[1] * em[1] + fwd[2] * em[2] < 0.0 {
        fwd = [-fwd[0], -fwd[1], -fwd[2]];
    }
    let dirs = [side, up, fwd];

    let live = LIVE_FACE.load(Ordering::Acquire);
    let slot_idx = unsafe {
        let i = FACE_NEXT;
        FACE_NEXT = (FACE_NEXT + 1) % 3;
        i
    };
    let set = unsafe { &mut FACE_RING[slot_idx] };
    *set = FaceSet::default();
    set.skel = s.obj;
    set.slots = s.n;

    for (c_idx, ctrl) in FACE_CONTROLS.iter().enumerate() {
        let pct = targets.face_pct[c_idx];
        if pct.abs() < 0.01 {
            continue;
        }
        let v = face_value(c_idx, pct).clamp(ctrl.lo, ctrl.hi);
        if v == 0.0 {
            continue;
        }
        for (k, &bone_name) in ctrl.bones.iter().enumerate() {
            if bone_name.is_empty() { continue; }
            let b = unsafe { bone_index(base, s.obj, bone_name) };
            let slot = s.slot_of(b);
            if slot < 0 {
                continue;
            }
            let entry_idx = if let Some(pos) = (0..set.n).find(|&i| set.e[i].slot == slot) {
                pos
            } else if set.n < set.e.len() {
                let pos = set.n;
                set.n += 1;
                let e = &mut set.e[pos];
                *e = FaceEnt::default();
                e.slot = slot;
                e.bone = b;
                if !live.is_null() {
                    let prev = unsafe { &*live };
                    if prev.skel == set.skel {
                        for j in 0..prev.n {
                            if prev.e[j].slot == slot && prev.e[j].seen {
                                e.lt = prev.e[j].lt;
                                e.bt = prev.e[j].bt;
                                e.ls = prev.e[j].ls;
                                e.bs = prev.e[j].bs;
                                e.seen = true;
                                break;
                            }
                        }
                    }
                }
                pos
            } else {
                continue;
            };

            let e = &mut set.e[entry_idx];
            match ctrl.kind {
                FaceKind::ScaleAll => {
                    for x in &mut e.s {
                        *x *= 1.0 + v;
                    }
                }
                FaceKind::ScaleSide | FaceKind::ScaleUp | FaceKind::ScaleFwd => {
                    let dir_idx = match ctrl.kind {
                        FaceKind::ScaleSide => 0,
                        FaceKind::ScaleUp => 1,
                        _ => 2,
                    };
                    if let Some(q) = unsafe { world_rot(base, s.obj, e.bone) } {
                        let mut best = 0usize;
                        let mut bd = -1.0f32;
                        for a in 0..3 {
                            let ax = [
                                if a == 0 { 1.0 } else { 0.0 },
                                if a == 1 { 1.0 } else { 0.0 },
                                if a == 2 { 1.0 } else { 0.0 },
                            ];
                            let w = qrot(&q, &ax);
                            let d = (w[0] * dirs[dir_idx][0]
                                + w[1] * dirs[dir_idx][1]
                                + w[2] * dirs[dir_idx][2])
                                .abs();
                            if d > bd {
                                bd = d;
                                best = a;
                            }
                        }
                        e.s[best] *= 1.0 + v;
                    }
                }
                FaceKind::MoveSide | FaceKind::MoveUp | FaceKind::MoveFwd | FaceKind::MoveBack => {
                    let parent = s.parent_of(e.bone);
                    if let Some(q) = unsafe { world_rot(base, s.obj, parent) } {
                        let want = match ctrl.kind {
                            FaceKind::MoveSide => dirs[0],
                            FaceKind::MoveUp => dirs[1],
                            FaceKind::MoveFwd | FaceKind::MoveBack => dirs[2],
                            _ => dirs[0],
                        };
                        let sg = if (matches!(ctrl.kind, FaceKind::MoveSide) && k == 1)
                            || matches!(ctrl.kind, FaceKind::MoveBack)
                        {
                            -1.0f32
                        } else {
                            1.0f32
                        };
                        let wv = [want[0] * v * sg, want[1] * v * sg, want[2] * v * sg];
                        let qc = [-q[0], -q[1], -q[2], q[3]];
                        let lv = qrot(&qc, &wv);
                        if (lv[0] + lv[1] + lv[2]).is_finite() {
                            for i in 0..3 {
                                e.t[i] += lv[i];
                            }
                        }
                    }
                }
            }
        }
    }

    LIVE_FACE.store(set as *mut FaceSet, Ordering::Release);
    true
}

#[cfg(not(windows))]
pub unsafe fn bind_face(_base: usize, _ped: usize, _targets: &MorphTargets) -> bool {
    false
}

/// Rebinds all 8 Clothes Fit & axial shoulder/arm bone offsets to the player's current skeleton.
#[cfg(windows)]
pub unsafe fn bind_fit(base: usize, ped: usize, targets: &MorphTargets) -> bool {
    if !targets.any_fit() {
        LIVE_FIT.store(std::ptr::null_mut(), Ordering::Release);
        return true;
    }
    if !unsafe { ensure_pose_hook(base) } {
        return false;
    }
    let Some(s) = (unsafe { open_skel(base, ped) }) else {
        return false;
    };

    let live = LIVE_FIT.load(Ordering::Acquire);
    let slot_idx = unsafe {
        let i = FIT_NEXT;
        FIT_NEXT = (FIT_NEXT + 1) % 3;
        i
    };
    let set = unsafe { &mut FIT_RING[slot_idx] };
    *set = FitSet::default();
    set.skel = s.obj;
    set.slots = s.n;

    for (c, ctrl) in FIT_CONTROLS.iter().enumerate() {
        set.off[c] = targets.fit_cm[c].clamp(ctrl.min_cm, FIT_HI_CM) * 0.01;
    }

    for &(bone_name, grp) in FIT_BONES {
        if grp >= set.off.len() || set.off[grp] == 0.0 {
            continue;
        }
        let bi = unsafe { bone_index(base, s.obj, bone_name) };
        let slot = s.slot_of(bi);
        if slot < 0 || set.n >= set.e.len() {
            continue;
        }
        let pos = set.n;
        set.n += 1;
        let e = &mut set.e[pos];
        *e = FitEnt::default();
        if !live.is_null() {
            let prev = unsafe { &*live };
            if prev.skel == set.skel {
                for j in 0..prev.n {
                    if prev.e[j].slot == slot {
                        *e = prev.e[j];
                        break;
                    }
                }
            }
        }
        e.slot = slot;
        e.grp = grp;
    }

    LIVE_FIT.store(set as *mut FitSet, Ordering::Release);
    true
}

#[cfg(not(windows))]
pub unsafe fn bind_fit(_base: usize, _ped: usize, _targets: &MorphTargets) -> bool {
    false
}

/// Disables the pose callback cleanly on DLL uninject so no game thread jumps into unloaded code.
pub fn shutdown() {
    LIVE_FACE.store(std::ptr::null_mut(), Ordering::Release);
    LIVE_FIT.store(std::ptr::null_mut(), Ordering::Release);
    let page = HOOK_PAGE.load(Ordering::Acquire);
    if !page.is_null() {
        let h = unsafe { &*page };
        h.cb.store(0, Ordering::Release);
        for _ in 0..200 {
            if h.busy.load(Ordering::Acquire) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}
