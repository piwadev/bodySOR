//! Single-player NPC aimbot: pure targeting math, latency-compensated closed-loop
//! camera/mouse controller, ped-origin velocity prediction, sticky lock with
//! brief LOS grace, config atomics, and runtime diagnostics.
//!
//! Safety & persistence:
//! - Single-player NPCs only (never targets players).
//! - Master toggle (`enabled`) is NEVER persisted and always starts OFF on launch.
//! - Tuning options are persisted in `settings.toml`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Target body part choices (order matches `target_part` index).
pub const TARGET_CHOICES: &[&str] = &["Head", "Neck", "Chest", "Pelvis"];

/// Target selection priority choices.
pub const PRIORITY_CHOICES: &[&str] = &["Crosshair", "Distance", "Hybrid"];

/// Activation trigger choices.
pub const AIM_KEY_CHOICES: &[&str] = &["Hold Aim", "Aim or Fire", "Always On"];

/// Standard RAGE skeleton bone IDs.
pub const BONE_HEAD: u64 = 31086;
pub const BONE_NECK: u64 = 39317;
pub const BONE_CHEST: u64 = 24818;
pub const BONE_PELVIS: u64 = 11816;

/// Fallback vertical offsets from ped origin (metres) when bone lookup fails.
pub const HEAD_FALLBACK_Z: f32 = 0.65;
pub const NECK_FALLBACK_Z: f32 = 0.50;
pub const CHEST_FALLBACK_Z: f32 = 0.25;
pub const PELVIS_FALLBACK_Z: f32 = 0.02;

/// How long sticky lock tolerates brief LOS/visibility dropouts (~150 ms).
pub const LOS_GRACE: Duration = Duration::from_millis(150);

// --- Config atomics (master toggle is NEVER persisted) ---
static ENABLED: AtomicBool = AtomicBool::new(false);
static TARGET_PART: AtomicU8 = AtomicU8::new(0); // 0=Head, 1=Neck, 2=Chest, 3=Pelvis
static PRIORITY: AtomicU8 = AtomicU8::new(0); // 0=Crosshair, 1=Distance, 2=Hybrid
static AIM_KEY: AtomicU8 = AtomicU8::new(0); // 0=Hold Aim, 1=Aim or Fire, 2=Always On
static MAX_DIST_BITS: AtomicU32 = AtomicU32::new(100.0_f32.to_bits());
static FOV_DEG_BITS: AtomicU32 = AtomicU32::new(15.0_f32.to_bits());
static SMOOTHING_BITS: AtomicU32 = AtomicU32::new(2.0_f32.to_bits()); // 0=Instant
static PREDICTION: AtomicBool = AtomicBool::new(true);
static IN_VEHICLE: AtomicBool = AtomicBool::new(false); // off by default
static SILENT_AIM: AtomicBool = AtomicBool::new(false);
static ONLY_HOSTILE: AtomicBool = AtomicBool::new(false);
static VISIBLE_ONLY: AtomicBool = AtomicBool::new(true);

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub enabled: bool,
    pub target_part: u8,
    pub priority: u8,
    pub aim_key: u8,
    pub max_distance: f32,
    pub fov_deg: f32,
    pub smoothing: f32,
    pub prediction: bool,
    pub in_vehicle: bool,
    pub silent_aim: bool,
    pub only_hostile: bool,
    pub visible_only: bool,
}

pub fn config() -> Config {
    Config {
        enabled: ENABLED.load(Ordering::Relaxed),
        target_part: TARGET_PART.load(Ordering::Relaxed).min(3),
        priority: PRIORITY.load(Ordering::Relaxed).min(2),
        aim_key: AIM_KEY.load(Ordering::Relaxed).min(2),
        max_distance: f32::from_bits(MAX_DIST_BITS.load(Ordering::Relaxed)).clamp(20.0, 250.0),
        fov_deg: f32::from_bits(FOV_DEG_BITS.load(Ordering::Relaxed)).clamp(2.0, 60.0),
        smoothing: f32::from_bits(SMOOTHING_BITS.load(Ordering::Relaxed)).clamp(0.0, 10.0),
        prediction: PREDICTION.load(Ordering::Relaxed),
        in_vehicle: IN_VEHICLE.load(Ordering::Relaxed),
        silent_aim: SILENT_AIM.load(Ordering::Relaxed),
        only_hostile: ONLY_HOSTILE.load(Ordering::Relaxed),
        visible_only: VISIBLE_ONLY.load(Ordering::Relaxed),
    }
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
    if !on {
        clear_lock();
    }
}

pub fn set_target_part(idx: usize) {
    TARGET_PART.store(idx.min(3) as u8, Ordering::Relaxed);
}

pub fn set_priority(idx: usize) {
    PRIORITY.store(idx.min(2) as u8, Ordering::Relaxed);
}

pub fn set_aim_key(idx: usize) {
    AIM_KEY.store(idx.min(2) as u8, Ordering::Relaxed);
}

pub fn set_max_distance(m: f32) {
    MAX_DIST_BITS.store(m.clamp(20.0, 250.0).to_bits(), Ordering::Relaxed);
}

pub fn set_fov_deg(deg: f32) {
    FOV_DEG_BITS.store(deg.clamp(2.0, 60.0).to_bits(), Ordering::Relaxed);
}

pub fn set_smoothing(s: f32) {
    SMOOTHING_BITS.store(s.clamp(0.0, 10.0).to_bits(), Ordering::Relaxed);
}

pub fn set_prediction(on: bool) {
    PREDICTION.store(on, Ordering::Relaxed);
}

pub fn set_in_vehicle(on: bool) {
    IN_VEHICLE.store(on, Ordering::Relaxed);
}

pub fn set_silent_aim(on: bool) {
    SILENT_AIM.store(on, Ordering::Relaxed);
}

pub fn set_only_hostile(on: bool) {
    ONLY_HOSTILE.store(on, Ordering::Relaxed);
}

pub fn set_visible_only(on: bool) {
    VISIBLE_ONLY.store(on, Ordering::Relaxed);
}

/// Restores saved tuning options from `settings.toml`. Never enables the aimbot.
#[allow(clippy::too_many_arguments)]
pub fn load_settings(
    target_part: Option<usize>,
    priority: Option<usize>,
    aim_key: Option<usize>,
    max_distance: Option<f32>,
    fov_deg: Option<f32>,
    smoothing: Option<f32>,
    prediction: Option<bool>,
    in_vehicle: Option<bool>,
    silent_aim: Option<bool>,
    only_hostile: Option<bool>,
    visible_only: Option<bool>,
) {
    if let Some(v) = target_part {
        set_target_part(v);
    }
    if let Some(v) = priority {
        set_priority(v);
    }
    if let Some(v) = aim_key {
        set_aim_key(v);
    }
    if let Some(v) = max_distance {
        set_max_distance(v);
    }
    if let Some(v) = fov_deg {
        set_fov_deg(v);
    }
    if let Some(v) = smoothing {
        set_smoothing(v);
    }
    if let Some(v) = prediction {
        set_prediction(v);
    }
    if let Some(v) = in_vehicle {
        set_in_vehicle(v);
    }
    if let Some(v) = silent_aim {
        set_silent_aim(v);
    }
    if let Some(v) = only_hostile {
        set_only_hostile(v);
    }
    if let Some(v) = visible_only {
        set_visible_only(v);
    }
}

// --- Pure targeting math ---

#[derive(Clone, Copy, Debug)]
pub struct AimCamera {
    pub pos: [f32; 3],
    pub right: [f32; 3],
    pub fwd: [f32; 3],
    pub up: [f32; 3],
    pub fov_deg: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AimDelta {
    /// Distance from camera to target point (metres).
    pub distance: f32,
    /// Total cone angle between camera forward vector and target (degrees, 0..=90).
    pub fov_angle_deg: f32,
    /// Signed horizontal angle to target (degrees; positive = target is to the right).
    pub yaw_delta_deg: f32,
    /// Signed vertical angle to target (degrees; positive = target is above crosshair).
    pub pitch_delta_deg: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct AimCandidate {
    pub id: u64,
    pub delta: AimDelta,
}

#[inline]
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn len3(v: [f32; 3]) -> f32 {
    dot3(v, v).sqrt()
}

/// Computes angular deltas from the camera crosshair to `target`.
/// Returns `None` if the target is behind the camera or degenerate.
pub fn angle_to_target(cam: &AimCamera, target: [f32; 3]) -> Option<AimDelta> {
    let diff = sub3(target, cam.pos);
    let distance = len3(diff);
    if !distance.is_finite() || distance < 0.25 {
        return None;
    }
    let dir = [diff[0] / distance, diff[1] / distance, diff[2] / distance];
    let fwd_dot = dot3(dir, cam.fwd);
    if !fwd_dot.is_finite() || fwd_dot <= 0.001 {
        return None;
    }
    let right_dot = dot3(dir, cam.right);
    let up_dot = dot3(dir, cam.up);
    let fov_angle_deg = fwd_dot.clamp(-1.0, 1.0).acos().to_degrees();
    let yaw_delta_deg = right_dot.atan2(fwd_dot).to_degrees();
    let pitch_delta_deg = up_dot.atan2(fwd_dot).to_degrees();
    if !(fov_angle_deg.is_finite() && yaw_delta_deg.is_finite() && pitch_delta_deg.is_finite()) {
        return None;
    }
    Some(AimDelta {
        distance,
        fov_angle_deg,
        yaw_delta_deg,
        pitch_delta_deg,
    })
}

/// Fast dot-product pre-filter (no trig) to reject peds outside distance or
/// `cos_min` (precomputed `(fov_deg + margin).to_radians().cos()`).
#[inline]
pub fn cheap_in_cone(cam: &AimCamera, pos: [f32; 3], max_dist: f32, cos_min: f32) -> Option<(f32, f32)> {
    let dx = pos[0] - cam.pos[0];
    let dy = pos[1] - cam.pos[1];
    let dz = pos[2] - cam.pos[2];
    let d2 = dx * dx + dy * dy + dz * dz;
    if !d2.is_finite() || d2 < 0.0625 || d2 > max_dist * max_dist {
        return None;
    }
    let dist = d2.sqrt();
    let fwd = (dx * cam.fwd[0] + dy * cam.fwd[1] + dz * cam.fwd[2]) / dist;
    if fwd < cos_min {
        return None;
    }
    Some((dist, fwd))
}

fn near_ped(ped_pos: [f32; 3], bp: [f32; 3]) -> bool {
    bp.iter().all(|c| c.is_finite()) && bp != [0.0; 3] && len3(sub3(bp, ped_pos)) <= 2.2
}

/// Relaxed vertical bounds so crouching and seated-in-vehicle peds pass while
/// still rejecting bone lookups that returned the exact ped origin.
pub fn head_bone_ok(ped_pos: [f32; 3], head: Option<[f32; 3]>, chest: Option<[f32; 3]>) -> bool {
    let Some(h) = head else { return false };
    if !near_ped(ped_pos, h) || len3(sub3(h, ped_pos)) < 0.12 {
        return false;
    }
    let dz = h[2] - ped_pos[2];
    if !(0.15..=1.25).contains(&dz) {
        return false;
    }
    match chest {
        Some(c) if chest_bone_ok(ped_pos, Some(c)) => h[2] > c[2] + 0.04,
        _ => true,
    }
}

pub fn chest_bone_ok(ped_pos: [f32; 3], chest: Option<[f32; 3]>) -> bool {
    let Some(c) = chest else { return false };
    if !near_ped(ped_pos, c) || len3(sub3(c, ped_pos)) < 0.05 {
        return false;
    }
    let dz = c[2] - ped_pos[2];
    (-0.10..=0.75).contains(&dz)
}

pub fn bone_ok_for_part(ped_pos: [f32; 3], bp: Option<[f32; 3]>, target_part: u8) -> bool {
    let Some(p) = bp else { return false };
    if !near_ped(ped_pos, p) {
        return false;
    }
    let dz = p[2] - ped_pos[2];
    match target_part {
        0 => len3(sub3(p, ped_pos)) >= 0.12 && (0.15..=1.25).contains(&dz), // Head (incl. crouched/seated)
        1 => len3(sub3(p, ped_pos)) >= 0.08 && (0.08..=1.05).contains(&dz), // Neck
        2 => len3(sub3(p, ped_pos)) >= 0.05 && (-0.10..=0.75).contains(&dz), // Chest
        _ => (-0.50..=0.45).contains(&dz),                                  // Pelvis
    }
}

/// Validates a bone coordinate against the ped origin; falls back to a reliable
/// vertical offset for Head/Neck/Chest/Pelvis if the bone read failed.
pub fn target_bone_or_fallback(
    ped_pos: [f32; 3],
    bone_pos: Option<[f32; 3]>,
    target_part: u8,
) -> [f32; 3] {
    if bone_ok_for_part(ped_pos, bone_pos, target_part)
        && let Some(bp) = bone_pos
    {
        return bp;
    }
    let dz = match target_part {
        0 => HEAD_FALLBACK_Z,
        1 => NECK_FALLBACK_Z,
        2 => CHEST_FALLBACK_Z,
        _ => PELVIS_FALLBACK_Z,
    };
    [ped_pos[0], ped_pos[1], ped_pos[2] + dz]
}

/// Lower score = better candidate according to `priority` (0=Crosshair, 1=Distance, 2=Hybrid).
#[inline]
pub fn candidate_score(delta: &AimDelta, priority: u8) -> f32 {
    match priority {
        1 => delta.distance,
        2 => delta.fov_angle_deg + delta.distance * 0.15,
        _ => delta.fov_angle_deg,
    }
}

/// Picks the best target within `max_distance` and `fov_deg`, preserving
/// `sticky_id` with a 1.35x FOV hysteresis margin.
pub fn select_target_with_priority(
    candidates: &[AimCandidate],
    sticky_id: Option<u64>,
    max_distance: f32,
    fov_deg: f32,
    priority: u8,
) -> Option<AimCandidate> {
    if let Some(sid) = sticky_id {
        let sticky_fov = (fov_deg * 1.35).min(65.0);
        if let Some(c) = candidates.iter().find(|c| {
            c.id == sid && c.delta.distance <= max_distance && c.delta.fov_angle_deg <= sticky_fov
        }) {
            return Some(*c);
        }
    }
    candidates
        .iter()
        .filter(|c| c.delta.distance <= max_distance && c.delta.fov_angle_deg <= fov_deg)
        .min_by(|a, b| {
            candidate_score(&a.delta, priority)
                .partial_cmp(&candidate_score(&b.delta, priority))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .copied()
}

pub fn select_target(
    candidates: &[AimCandidate],
    sticky_id: Option<u64>,
    max_distance: f32,
    fov_deg: f32,
) -> Option<AimCandidate> {
    select_target_with_priority(candidates, sticky_id, max_distance, fov_deg, 0)
}

/// Frame-rate independent exponential smoothing step.
/// - `smoothing == 0` -> instant lock (`delta_deg`).
/// - `smoothing > 0` -> time constant `tau = smoothing * 0.016` s.
/// - Deadzone of `0.04°` prevents micro-jitter once centered on the bone.
pub fn smooth_step(delta_deg: f32, smoothing: f32, dt: f32) -> f32 {
    if !delta_deg.is_finite() || delta_deg.abs() < 0.04 {
        return 0.0;
    }
    let s = smoothing.clamp(0.0, 10.0);
    if s <= 0.05 {
        return delta_deg;
    }
    let dt = dt.clamp(0.001, 0.1);
    let tau = s * 0.016;
    let k = (1.0 - (-dt / tau).exp()).clamp(0.0, 1.0);
    delta_deg * k
}

/// Horizontal ped-origin velocity tracker for hitscan lead (~1–2 frames of
/// input/render latency, zero vertical lead, zero extra native calls).
#[derive(Clone, Copy, Debug, Default)]
pub struct VelocityTracker {
    entity: Option<u64>,
    prev_origin: [f32; 3],
    vel_xy: [f32; 2],
}

impl VelocityTracker {
    pub fn reset(&mut self) {
        self.entity = None;
        self.vel_xy = [0.0; 2];
    }

    /// Updates smoothed horizontal velocity from the ped's world `origin`
    /// (not the animated head bone) and applies ~1.5-frame horizontal lead
    /// to `aim_point` when `enabled` is true.
    pub fn predict(
        &mut self,
        entity: u64,
        origin: [f32; 3],
        aim_point: [f32; 3],
        dt: f32,
        enabled: bool,
    ) -> [f32; 3] {
        if self.entity != Some(entity) {
            self.entity = Some(entity);
            self.prev_origin = origin;
            self.vel_xy = [0.0; 2];
            return aim_point;
        }
        let dt = dt.clamp(0.002, 0.1);
        let dx = origin[0] - self.prev_origin[0];
        let dy = origin[1] - self.prev_origin[1];
        let dz = origin[2] - self.prev_origin[2];
        self.prev_origin = origin;
        let step_dist = (dx * dx + dy * dy + dz * dz).sqrt();
        if step_dist > 5.0 || !step_dist.is_finite() {
            self.vel_xy = [0.0; 2];
            return aim_point;
        }
        let mut vx = dx / dt;
        let mut vy = dy / dt;
        let speed = (vx * vx + vy * vy).sqrt();
        if speed > 45.0 {
            let s = 45.0 / speed;
            vx *= s;
            vy *= s;
        }
        // Strong EMA filter to reject animation/quantization noise.
        let alpha = 0.22_f32;
        self.vel_xy[0] = self.vel_xy[0] * (1.0 - alpha) + vx * alpha;
        self.vel_xy[1] = self.vel_xy[1] * (1.0 - alpha) + vy * alpha;
        if !enabled {
            return aim_point;
        }
        // GTA bullets are effectively hitscan: lead only ~1.5 frames of
        // input/render latency horizontally (no vertical lead).
        let lead_t = (dt * 1.5).clamp(0.015, 0.035);
        [
            aim_point[0] + self.vel_xy[0] * lead_t,
            aim_point[1] + self.vel_xy[1] * lead_t,
            aim_point[2],
        ]
    }
}

// --- Latency-compensated closed-loop camera/mouse controller ---

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CamMode {
    NativeProbe,
    NativeVerified,
    Mouse,
}

impl CamMode {
    pub fn label(self) -> &'static str {
        match self {
            CamMode::NativeProbe => "native (probing)",
            CamMode::NativeVerified => "native (verified)",
            CamMode::Mouse => "mouse (closed-loop)",
        }
    }
}

/// Self-contained closed-loop controller (testable in simulation without globals).
#[derive(Clone, Debug)]
pub struct AimController {
    pub mode: CamMode,
    pub sign_yaw: f32,
    pub sign_pitch: f32,
    flipped_yaw: bool,
    flipped_pitch: bool,
    /// Consecutive ticks where actual camera rotation matched commanded native move.
    native_confirm_streak: u32,
    native_probe_ticks: u32,
    native_probe_start_err: f32,
    /// Watchdog in NativeVerified: consecutive ticks with error >= 1.5 deg and no shrink.
    native_stall_ticks: u32,
    native_stall_start_err: f32,
    last_native_cmd: (f32, f32),
    /// Per-axis learned mouse counts per degree at reference FOV (50°).
    pub cpd_x: f32,
    pub cpd_y: f32,
    /// Sub-count fractional remainder carried across frames.
    pub frac_x: f32,
    pub frac_y: f32,
    /// Ring of recent sent mouse counts [t-1, t-2, t-3] for in-flight subtraction.
    sent_ring: [(i32, i32); 3],
    mouse_batch: [MouseBatch; 2],
    mouse_calibrated: [bool; 2],
    /// Rolling calibration window (summed counts vs summed camera rotation).
    cal_frames: u32,
    cal_sent_x: f32,
    cal_sent_y: f32,
    cal_dyaw: f32,
    cal_dpitch: f32,
    /// Previous camera state (yaw, pitch, fov).
    prev_cam: Option<(f32, f32, f32)>,
    /// Diagnostics: did mouse SendInput ever produce measurable camera rotation?
    pub mouse_moves_sent: u64,
    pub mouse_moved_cam: bool,
    pub vel: VelocityTracker,
}

/// One mouse movement awaiting its effect on the camera. Counts and rotation
/// use camera directions: positive is right (yaw) or up (pitch).
#[derive(Clone, Copy, Debug, Default)]
struct MouseBatch {
    active: bool,
    counts: f32,
    observed: f32,
    age: u32,
    waited: f32,
}

impl Default for AimController {
    fn default() -> Self {
        Self::new()
    }
}

impl AimController {
    pub const fn new() -> Self {
        Self {
            mode: CamMode::NativeProbe,
            sign_yaw: 1.0,
            sign_pitch: 1.0,
            flipped_yaw: false,
            flipped_pitch: false,
            native_confirm_streak: 0,
            native_probe_ticks: 0,
            native_probe_start_err: 0.0,
            native_stall_ticks: 0,
            native_stall_start_err: 0.0,
            last_native_cmd: (0.0, 0.0),
            cpd_x: 14.0,
            cpd_y: 14.0,
            frac_x: 0.0,
            frac_y: 0.0,
            sent_ring: [(0, 0); 3],
            mouse_batch: [MouseBatch { active: false, counts: 0.0, observed: 0.0, age: 0, waited: 0.0 }; 2],
            mouse_calibrated: [false; 2],
            cal_frames: 0,
            cal_sent_x: 0.0,
            cal_sent_y: 0.0,
            cal_dyaw: 0.0,
            cal_dpitch: 0.0,
            prev_cam: None,
            mouse_moves_sent: 0,
            mouse_moved_cam: false,
            vel: VelocityTracker {
                entity: None,
                prev_origin: [0.0; 3],
                vel_xy: [0.0; 2],
            },
        }
    }

    pub fn on_release(&mut self) {
        self.frac_x = 0.0;
        self.frac_y = 0.0;
        self.sent_ring = [(0, 0); 3];
        self.mouse_batch = [MouseBatch::default(); 2];
        self.cal_frames = 0;
        self.cal_sent_x = 0.0;
        self.cal_sent_y = 0.0;
        self.cal_dyaw = 0.0;
        self.cal_dpitch = 0.0;
        self.prev_cam = None;
        self.last_native_cmd = (0.0, 0.0);
        self.native_stall_ticks = 0;
        self.vel.reset();
        if self.mode == CamMode::NativeProbe {
            self.native_probe_ticks = 0;
            self.native_confirm_streak = 0;
        }
    }

    /// Observes actual camera rotation against the last commanded native step.
    /// - In `NativeProbe`: requires 3 consecutive ticks of camera rotation matching
    ///   commanded direction and magnitude before promoting to `NativeVerified`;
    ///   flips yaw/pitch signs independently if an axis moved backwards; switches
    ///   to `CamMode::Mouse` after 6 ticks without effect.
    /// - In `NativeVerified`: watchdog demotes to `CamMode::Mouse` if error >= 1.5°
    ///   fails to shrink over 8 consecutive ticks.
    pub fn observe_native(
        &mut self,
        err: f32,
        cam_yaw: f32,
        cam_pitch: f32,
        cmd_yaw: f32,
        cmd_pitch: f32,
    ) -> Option<String> {
        let cam_delta = self.prev_cam.map(|(py, pp, _)| (wrap_deg(cam_yaw - py), cam_pitch - pp));
        let (prev_cmd_y, prev_cmd_p) = self.last_native_cmd;
        self.last_native_cmd = (cmd_yaw, cmd_pitch);

        match self.mode {
            CamMode::Mouse => None,
            CamMode::NativeVerified => {
                if err >= 1.5 {
                    if self.native_stall_ticks == 0 {
                        self.native_stall_start_err = err;
                        self.native_stall_ticks = 1;
                    } else {
                        self.native_stall_ticks += 1;
                        if self.native_stall_ticks >= 8 {
                            let shrunk = self.native_stall_start_err - err;
                            self.native_stall_ticks = 0;
                            if shrunk < (self.native_stall_start_err * 0.2).max(0.25) {
                                self.mode = CamMode::Mouse;
                                return Some(format!(
                                    "aimbot: native camera setter stalled ({:.1} -> {:.1} deg) — demoting to closed-loop mouse",
                                    self.native_stall_start_err, err
                                ));
                            }
                        }
                    }
                } else {
                    self.native_stall_ticks = 0;
                }
                None
            }
            CamMode::NativeProbe => {
                if self.native_probe_ticks == 0 {
                    if err < 0.8 {
                        return None;
                    }
                    self.native_probe_start_err = err;
                    self.native_probe_ticks = 1;
                    self.native_confirm_streak = 0;
                    return None;
                }
                self.native_probe_ticks += 1;

                // Compare actual camera delta with previous commanded step.
                if let Some((dyaw, dpitch)) = cam_delta {
                    let yaw_active = prev_cmd_y.abs() >= 0.25;
                    let pitch_active = prev_cmd_p.abs() >= 0.25;
                    // Positive yaw_step turns right -> positive cam_yaw delta (atan2(fwd.x, fwd.y)).
                    if yaw_active && dyaw.abs() >= 0.15 && dyaw * prev_cmd_y < 0.0 && !self.flipped_yaw {
                        self.flipped_yaw = true;
                        self.sign_yaw = -self.sign_yaw;
                        self.native_probe_ticks = 0;
                        self.native_confirm_streak = 0;
                        return Some("aimbot: native yaw moved backwards — flipped yaw sign".into());
                    }
                    if pitch_active && dpitch.abs() >= 0.15 && dpitch * prev_cmd_p < 0.0 && !self.flipped_pitch {
                        self.flipped_pitch = true;
                        self.sign_pitch = -self.sign_pitch;
                        self.native_probe_ticks = 0;
                        self.native_confirm_streak = 0;
                        return Some("aimbot: native pitch moved backwards — flipped pitch sign".into());
                    }
                    let yaw_ok = !yaw_active || (dyaw * prev_cmd_y > 0.0 && dyaw.abs() >= prev_cmd_y.abs() * 0.25);
                    let pitch_ok = !pitch_active || (dpitch * prev_cmd_p > 0.0 && dpitch.abs() >= prev_cmd_p.abs() * 0.25);
                    if (yaw_active || pitch_active) && yaw_ok && pitch_ok {
                        self.native_confirm_streak += 1;
                        if self.native_confirm_streak >= 3 {
                            self.mode = CamMode::NativeVerified;
                            self.native_probe_ticks = 0;
                            return Some(format!(
                                "aimbot: native camera setter verified over 3 ticks ({:.1} -> {:.1} deg)",
                                self.native_probe_start_err, err
                            ));
                        }
                    } else {
                        self.native_confirm_streak = 0;
                    }
                }

                if self.native_probe_ticks >= 6 {
                    self.native_probe_ticks = 0;
                    self.native_confirm_streak = 0;
                    self.mode = CamMode::Mouse;
                    return Some(format!(
                        "aimbot: native camera setter had no consistent effect ({:.1} -> {:.1} deg) — using closed-loop mouse",
                        self.native_probe_start_err, err
                    ));
                }
                None
            }
        }
    }

    #[inline]
    pub fn fov_scale(fov_deg: f32) -> f32 {
        let f = fov_deg.clamp(15.0, 95.0);
        let ref_tan = (25.0_f32).to_radians().tan();
        let cur_tan = (f * 0.5).to_radians().tan();
        (ref_tan / cur_tan).clamp(0.45, 3.0)
    }

    /// Follows each outstanding mouse movement until the camera responds.
    /// Each axis waits for its previous movement, so delayed input cannot be
    /// sent twice, and aggregates rotations over several responses to learn
    /// the actual counts per degree.
    pub fn learn_mouse(&mut self, cam_yaw: f32, cam_pitch: f32, cam_fov: f32) {
        if let Some((py, pp, _)) = self.prev_cam {
            let deltas = [wrap_deg(cam_yaw - py), cam_pitch - pp];
            for axis in 0..2 {
                let mut b = self.mouse_batch[axis];
                if !b.active {
                    continue;
                }
                b.age += 1;
                b.observed += deltas[axis];
                let expected = b.counts / if axis == 0 { self.cpd_x } else { self.cpd_y };
                let response = b.observed * b.counts > 0.0
                    && b.observed.abs() >= (expected.abs() * 0.15).clamp(0.015, 0.12);
                if response {
                    self.mouse_moved_cam = true;
                }

                if response && b.counts.abs() >= 3.0 && b.observed.abs() < 90.0 {
                    if axis == 0 {
                        self.cal_sent_x += b.counts;
                        self.cal_dyaw += b.observed;
                    } else {
                        self.cal_sent_y += b.counts;
                        self.cal_dpitch += b.observed;
                    }
                    let (sum_counts, sum_rot) = if axis == 0 {
                        (self.cal_sent_x, self.cal_dyaw)
                    } else {
                        (self.cal_sent_y, self.cal_dpitch)
                    };
                    // Learn immediately from the first useful response; later,
                    // combine several movements into one calibration window.
                    if !self.mouse_calibrated[axis] || sum_counts.abs() >= 18.0 {
                        if sum_rot.abs() >= 0.08 && sum_counts * sum_rot > 0.0 {
                            let obs = (sum_counts / sum_rot).abs();
                            if obs.is_finite() && (2.0..=120.0).contains(&obs) {
                                let cpd = if axis == 0 { &mut self.cpd_x } else { &mut self.cpd_y };
                                *cpd = if self.mouse_calibrated[axis] {
                                    (*cpd * 0.5 + obs * 0.5).clamp(2.0, 120.0)
                                } else {
                                    obs
                                };
                                self.mouse_calibrated[axis] = true;
                            }
                        }
                        if axis == 0 {
                            self.cal_sent_x = 0.0;
                            self.cal_dyaw = 0.0;
                        } else {
                            self.cal_sent_y = 0.0;
                            self.cal_dpitch = 0.0;
                        }
                    } else if sum_rot * sum_counts < 0.0 {
                        if axis == 0 {
                            self.cal_sent_x = 0.0;
                            self.cal_dyaw = 0.0;
                        } else {
                            self.cal_sent_y = 0.0;
                            self.cal_dpitch = 0.0;
                        }
                    }
                } else if response {
                    // Tiny movements still complete the pending batch.
                }

                let opposite = b.observed * b.counts < 0.0 && b.observed.abs() >= 0.25;
                if response || opposite || b.age >= 4 {
                    b.active = false;
                    self.cal_frames += 1;
                }
                self.mouse_batch[axis] = b;
            }
        }
        self.prev_cam = Some((cam_yaw, cam_pitch, cam_fov));
        self.sent_ring[2] = self.sent_ring[1];
        self.sent_ring[1] = self.sent_ring[0];
        self.sent_ring[0] = (0, 0);
    }

    /// Converts angular error into mouse counts. Pending movement is already
    /// accounted for by waiting for it; this prevents overshooting when the
    /// game reads mouse input one to three frames late.
    pub fn mouse_counts_from_error(
        &mut self,
        yaw_err: f32,
        pitch_err: f32,
        smoothing: f32,
        dt: f32,
        cam_fov: f32,
    ) -> (i32, i32) {
        let scale = Self::fov_scale(cam_fov);
        let errors = [yaw_err, pitch_err];
        let mut out = [0i32; 2];
        for axis in 0..2 {
            if self.mouse_batch[axis].active {
                self.mouse_batch[axis].waited += dt.clamp(0.001, 0.1);
                continue;
            }
            let elapsed = self.mouse_batch[axis].waited + dt.clamp(0.001, 0.1);
            self.mouse_batch[axis] = MouseBatch::default();
            let err = errors[axis];
            if !err.is_finite() {
                continue;
            }
            if err.abs() < 0.04 {
                continue;
            }
            let s = smoothing.clamp(0.0, 10.0);
            let mut step = if s <= 0.05 {
                err
            } else {
                err * (1.0 - (-elapsed.min(0.1) / (s * 0.016)).exp())
            };
            if !self.mouse_calibrated[axis] {
                // The first movement also measures sensitivity. Keep it small
                // so an unknown, very sensitive mouse cannot swing past.
                step *= 0.35;
            }
            let cpd = if axis == 0 { self.cpd_x } else { self.cpd_y };
            let frac = if axis == 0 { &mut self.frac_x } else { &mut self.frac_y };
            let signed = if axis == 0 { step } else { -step };
            let raw = (signed * cpd * scale).clamp(-240.0, 240.0) + *frac;
            // Never carry a remainder into a movement larger than the error,
            // except for the single count needed to accumulate fractions.
            let n = raw.round() as i32;
            *frac = (raw - n as f32).clamp(-0.99, 0.99);
            out[axis] = n;
            if n != 0 {
                let camera_counts = if axis == 0 { n as f32 } else { -n as f32 };
                self.mouse_batch[axis] = MouseBatch {
                    active: true,
                    counts: camera_counts / scale,
                    observed: 0.0,
                    age: 0,
                    waited: 0.0,
                };
            }
        }
        self.sent_ring[0] = (out[0], out[1]);
        if out[0] != 0 || out[1] != 0 {
            self.mouse_moves_sent = self.mouse_moves_sent.saturating_add(1);
        }
        (out[0], out[1])
    }
}

fn wrap_deg(a: f32) -> f32 {
    let mut v = a % 360.0;
    if v > 180.0 {
        v -= 360.0;
    }
    if v < -180.0 {
        v += 360.0;
    }
    v
}

// --- Global runtime state & diagnostics ---

struct Runtime {
    ctrl: AimController,
    locked_entity: Option<u64>,
    last_visible_at: Option<Instant>,
    last_tick: Option<Instant>,
    reason: Option<&'static str>,
    reason_at: Option<Instant>,
    aiming: bool,
    total_ticks: u64,
    win_ticks: u32,
    win_start: Option<Instant>,
    ticks_per_sec: f32,
    avg_us: f32,
    max_us: u32,
    last_err_deg: f32,
    locked_dist_m: f32,
    candidates_scanned: u32,
    los_checks: u32,
    los_cache_hits: u32,
    silent_shots: u64,
    last_diag_log: Option<Instant>,
}

static STATE: Mutex<Runtime> = Mutex::new(Runtime {
    ctrl: AimController::new(),
    locked_entity: None,
    last_visible_at: None,
    last_tick: None,
    reason: None,
    reason_at: None,
    aiming: false,
    total_ticks: 0,
    win_ticks: 0,
    win_start: None,
    ticks_per_sec: 0.0,
    avg_us: 0.0,
    max_us: 0,
    last_err_deg: 0.0,
    locked_dist_m: 0.0,
    candidates_scanned: 0,
    los_checks: 0,
    los_cache_hits: 0,
    silent_shots: 0,
    last_diag_log: None,
});

pub fn clear_lock() {
    if let Ok(mut st) = STATE.lock() {
        st.locked_entity = None;
        st.last_visible_at = None;
        st.last_tick = None;
        st.ctrl.on_release();
    }
}

pub fn locked_entity() -> Option<u64> {
    STATE.lock().ok().and_then(|st| st.locked_entity)
}

pub fn set_locked_entity(id: Option<u64>) {
    if let Ok(mut st) = STATE.lock() {
        if st.locked_entity != id {
            st.ctrl.vel.reset();
            st.last_visible_at = id.map(|_| Instant::now());
        }
        st.locked_entity = id;
    }
}

/// Marks the sticky target as visible right now.
pub fn note_sticky_visible() {
    if let Ok(mut st) = STATE.lock() {
        st.last_visible_at = Some(Instant::now());
    }
}

/// True if the sticky target was seen within `LOS_GRACE` (~150 ms).
pub fn sticky_in_los_grace() -> bool {
    STATE
        .lock()
        .ok()
        .and_then(|st| st.last_visible_at)
        .is_some_and(|t| t.elapsed() <= LOS_GRACE)
}

pub fn step_dt() -> f32 {
    let now = Instant::now();
    if let Ok(mut st) = STATE.lock() {
        let dt = st
            .last_tick
            .map(|prev| now.duration_since(prev).as_secs_f32().clamp(0.001, 0.1))
            .unwrap_or(1.0 / 60.0);
        st.last_tick = Some(now);
        dt
    } else {
        1.0 / 60.0
    }
}

pub fn predict_target(
    entity: u64,
    origin: [f32; 3],
    aim_point: [f32; 3],
    dt: f32,
    enabled: bool,
) -> [f32; 3] {
    if let Ok(mut st) = STATE.lock() {
        st.ctrl.vel.predict(entity, origin, aim_point, dt, enabled)
    } else {
        aim_point
    }
}

pub fn cam_mode() -> CamMode {
    STATE.lock().map(|st| st.ctrl.mode).unwrap_or(CamMode::Mouse)
}

pub fn native_signs() -> (f32, f32) {
    STATE
        .lock()
        .map(|st| (st.ctrl.sign_yaw, st.ctrl.sign_pitch))
        .unwrap_or((1.0, 1.0))
}

pub fn observe_native(
    err: f32,
    cam_yaw: f32,
    cam_pitch: f32,
    cmd_yaw: f32,
    cmd_pitch: f32,
) -> Option<String> {
    STATE
        .lock()
        .ok()?
        .ctrl
        .observe_native(err, cam_yaw, cam_pitch, cmd_yaw, cmd_pitch)
}

pub fn learn_mouse(cam_yaw: f32, cam_pitch: f32, cam_fov: f32) {
    if let Ok(mut st) = STATE.lock() {
        st.ctrl.learn_mouse(cam_yaw, cam_pitch, cam_fov);
    }
}

pub fn mouse_counts_from_error(
    yaw_err: f32,
    pitch_err: f32,
    smoothing: f32,
    dt: f32,
    cam_fov: f32,
) -> (i32, i32) {
    STATE
        .lock()
        .map(|mut st| st.ctrl.mouse_counts_from_error(yaw_err, pitch_err, smoothing, dt, cam_fov))
        .unwrap_or((0, 0))
}

pub fn note_silent_shot() {
    if let Ok(mut st) = STATE.lock() {
        st.silent_shots = st.silent_shots.saturating_add(1);
    }
}

pub fn record_tick(
    elapsed_us: u32,
    err_deg: f32,
    dist_m: f32,
    candidates: u32,
    los_checks: u32,
    los_hits: u32,
) -> Option<String> {
    let Ok(mut st) = STATE.lock() else { return None };
    let now = Instant::now();
    st.total_ticks = st.total_ticks.saturating_add(1);
    st.win_ticks = st.win_ticks.saturating_add(1);
    if let Some(ws) = st.win_start {
        let secs = now.duration_since(ws).as_secs_f32();
        if secs >= 1.0 {
            st.ticks_per_sec = st.win_ticks as f32 / secs;
            st.win_ticks = 0;
            st.win_start = Some(now);
        }
    } else {
        st.win_start = Some(now);
    }
    st.avg_us = if st.avg_us == 0.0 {
        elapsed_us as f32
    } else {
        st.avg_us * 0.9 + (elapsed_us as f32) * 0.1
    };
    st.max_us = st.max_us.max(elapsed_us);
    st.last_err_deg = err_deg;
    st.locked_dist_m = dist_m;
    st.candidates_scanned = candidates;
    st.los_checks = los_checks;
    st.los_cache_hits = los_hits;

    let due = st
        .last_diag_log
        .is_none_or(|t| t.elapsed() >= Duration::from_secs(10));
    if due && dist_m > 0.0 {
        st.last_diag_log = Some(now);
        return Some(format!(
            "aimbot: mode={} rate={:.0}/s cost={:.0}us (max {}us) err={:.2}deg dist={:.1}m cpd=({:.1},{:.1}) mouse_moved={} los={}/{}",
            st.ctrl.mode.label(),
            st.ticks_per_sec,
            st.avg_us,
            st.max_us,
            st.last_err_deg,
            st.locked_dist_m,
            st.ctrl.cpd_x,
            st.ctrl.cpd_y,
            st.ctrl.mouse_moved_cam,
            st.los_checks,
            st.los_cache_hits
        ));
    }
    None
}

pub fn note_reason(aiming: bool, reason: &'static str) -> Option<String> {
    let Ok(mut st) = STATE.lock() else { return None };
    if !aiming {
        st.aiming = false;
        st.reason = None;
        return None;
    }
    let fresh_session = !st.aiming;
    st.aiming = true;
    let same = st.reason == Some(reason);
    let recent = st.reason_at.is_some_and(|t| t.elapsed() < Duration::from_secs(3));
    if !fresh_session && (same || recent) {
        return None;
    }
    st.reason = Some(reason);
    st.reason_at = Some(Instant::now());
    Some(format!("aimbot: no target — {reason}"))
}

pub fn diagnostics() -> String {
    let cfg = config();
    let Ok(st) = STATE.lock() else {
        return "aimbot: state unavailable".into();
    };
    let part = TARGET_CHOICES.get(cfg.target_part as usize).copied().unwrap_or("Head");
    let prio = PRIORITY_CHOICES.get(cfg.priority as usize).copied().unwrap_or("Crosshair");
    let key = AIM_KEY_CHOICES.get(cfg.aim_key as usize).copied().unwrap_or("Hold Aim");
    format!(
        "enabled: {} | target: {} | priority: {} | key: {}
         fov: {:.0} deg | max_dist: {:.0} m | smoothing: {:.1} | predict: {} | vehicle: {} | silent: {} | hostile: {} | visible: {}
         drive: {} | signs: (yaw {:+.0}, pitch {:+.0}) | cpd: ({:.1}, {:.1}) counts/deg | mouse_sent: {} | mouse_moved_cam: {}
         ticks: {} ({:.1}/s) | cost: avg {:.0} us, peak {} us | last_err: {:.2} deg | locked_dist: {:.1} m
         last_scan: {} candidates, {} LOS probes, {} LOS cache hits | silent_shots: {} | last_reject: {}",
        cfg.enabled,
        part,
        prio,
        key,
        cfg.fov_deg,
        cfg.max_distance,
        cfg.smoothing,
        cfg.prediction,
        cfg.in_vehicle,
        cfg.silent_aim,
        cfg.only_hostile,
        cfg.visible_only,
        st.ctrl.mode.label(),
        st.ctrl.sign_yaw,
        st.ctrl.sign_pitch,
        st.ctrl.cpd_x,
        st.ctrl.cpd_y,
        st.ctrl.mouse_moves_sent,
        st.ctrl.mouse_moved_cam,
        st.total_ticks,
        st.ticks_per_sec,
        st.avg_us,
        st.max_us,
        st.last_err_deg,
        st.locked_dist_m,
        st.candidates_scanned,
        st.los_checks,
        st.los_cache_hits,
        st.silent_shots,
        st.reason.unwrap_or("none"),
    )
}

#[cfg(windows)]
pub fn game_in_front() -> bool {
    unsafe extern "system" {
        fn GetForegroundWindow() -> *mut core::ffi::c_void;
        fn GetWindowThreadProcessId(hwnd: *mut core::ffi::c_void, pid: *mut u32) -> u32;
        fn GetCurrentProcessId() -> u32;
    }
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, &mut pid);
        pid == GetCurrentProcessId()
    }
}

#[cfg(not(windows))]
pub fn game_in_front() -> bool {
    true
}

#[cfg(windows)]
pub fn send_mouse_delta(dx: i32, dy: i32) {
    if dx == 0 && dy == 0 {
        return;
    }
    #[repr(C)]
    struct MouseInput {
        dx: i32,
        dy: i32,
        mouse_data: u32,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }
    #[repr(C)]
    struct Input {
        r#type: u32,
        _pad: u32,
        mi: MouseInput,
    }
    const INPUT_MOUSE: u32 = 0;
    const MOUSEEVENTF_MOVE: u32 = 0x0001;
    unsafe extern "system" {
        fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
    }
    let input = Input {
        r#type: INPUT_MOUSE,
        _pad: 0,
        mi: MouseInput {
            dx,
            dy,
            mouse_data: 0,
            dw_flags: MOUSEEVENTF_MOVE,
            time: 0,
            dw_extra_info: 0,
        },
    };
    unsafe {
        SendInput(1, &input, std::mem::size_of::<Input>() as i32);
    }
}

#[cfg(not(windows))]
pub fn send_mouse_delta(_dx: i32, _dy: i32) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_cam() -> AimCamera {
        AimCamera {
            pos: [0.0, 0.0, 1.7],
            right: [1.0, 0.0, 0.0],
            fwd: [0.0, 1.0, 0.0],
            up: [0.0, 0.0, 1.0],
            fov_deg: 50.0,
        }
    }

    fn cam_from_angles(pos: [f32; 3], yaw_deg: f32, pitch_deg: f32, fov_deg: f32) -> AimCamera {
        let yr = yaw_deg.to_radians();
        let pr = pitch_deg.to_radians();
        let fwd = [yr.sin() * pr.cos(), yr.cos() * pr.cos(), pr.sin()];
        let right = [yr.cos(), -yr.sin(), 0.0];
        let up = [
            right[1] * fwd[2] - right[2] * fwd[1],
            right[2] * fwd[0] - right[0] * fwd[2],
            right[0] * fwd[1] - right[1] * fwd[0],
        ];
        AimCamera { pos, right, fwd, up, fov_deg }
    }

    fn run_mouse_sim(true_cpd_50: f32, latency_frames: usize, smoothing: f32, cam_fov: f32) -> (f32, f32, bool) {
        let eff_cpd = true_cpd_50 * AimController::fov_scale(cam_fov);
        let mut ctrl = AimController::new();
        ctrl.mode = CamMode::Mouse;
        let mut yaw = 0.0_f32;
        let mut pitch = 0.0_f32;
        let target = [4.5, 25.0, 3.2]; // ~10.2 deg right, ~3.4 deg up
        let dt = 1.0 / 60.0;
        let mut queue = std::collections::VecDeque::from(vec![(0i32, 0i32); latency_frames]);
        let mut max_err = 0.0_f32;

        for _ in 0..60 {
            let applied = queue.pop_front().unwrap_or((0, 0));
            yaw += applied.0 as f32 / eff_cpd;
            pitch -= applied.1 as f32 / eff_cpd;

            ctrl.learn_mouse(yaw, pitch, cam_fov);
            let cam = cam_from_angles([0.0, 0.0, 1.7], yaw, pitch, cam_fov);
            let delta = angle_to_target(&cam, target).unwrap();
            max_err = max_err.max(delta.fov_angle_deg);
            let next = ctrl.mouse_counts_from_error(
                delta.yaw_delta_deg,
                delta.pitch_delta_deg,
                smoothing,
                dt,
                cam_fov,
            );
            queue.push_back(next);
        }

        let final_cam = cam_from_angles([0.0, 0.0, 1.7], yaw, pitch, cam_fov);
        let final_err = angle_to_target(&final_cam, target).unwrap().fov_angle_deg;
        (final_err, max_err, ctrl.mouse_moved_cam)
    }

    #[test]
    fn angle_to_centered_target_is_zero() {
        let cam = test_cam();
        let d = angle_to_target(&cam, [0.0, 20.0, 1.7]).unwrap();
        assert!((d.distance - 20.0).abs() < 1e-4);
        assert!(d.fov_angle_deg.abs() < 1e-4);
    }

    #[test]
    fn target_behind_camera_returns_none() {
        assert!(angle_to_target(&test_cam(), [0.0, -5.0, 1.7]).is_none());
    }

    #[test]
    fn bone_validation_accepts_crouched_and_seated_peds_but_rejects_origin() {
        let ped = [10.0, 20.0, 5.0];
        // Crouched head at +0.25 m above origin is accepted:
        let crouched_head = [10.05, 20.02, 5.25];
        assert!(head_bone_ok(ped, Some(crouched_head), None));
        // Exact origin is rejected:
        assert!(!head_bone_ok(ped, Some(ped), None));
        assert_eq!(target_bone_or_fallback(ped, Some(ped), 0)[2], 5.0 + HEAD_FALLBACK_Z);
    }

    #[test]
    fn native_probe_requires_repeated_evidence_and_watchdog_demotes_on_stall() {
        let mut ctrl = AimController::new();
        // Single lucky drop must not verify native mode:
        ctrl.learn_mouse(0.0, 0.0, 50.0);
        assert!(ctrl.observe_native(8.0, 0.0, 0.0, 2.0, 0.0).is_none());
        assert!(ctrl.observe_native(6.0, 2.0, 0.0, 2.0, 0.0).is_none());
        assert_eq!(ctrl.mode, CamMode::NativeProbe);
        // If subsequent frames do not move, falls back to Mouse by tick 6:
        let mut msg = None;
        for _ in 0..5 {
            ctrl.learn_mouse(2.0, 0.0, 50.0);
            if let Some(line) = ctrl.observe_native(6.0, 2.0, 0.0, 2.0, 0.0) {
                msg = Some(line);
            }
        }
        assert!(msg.is_some());
        assert_eq!(ctrl.mode, CamMode::Mouse);

        // Watchdog in NativeVerified demotes if stalled for 8 ticks:
        ctrl.mode = CamMode::NativeVerified;
        let mut demoted = None;
        for _ in 0..8 {
            demoted = ctrl.observe_native(5.0, 2.0, 0.0, 1.0, 0.0);
        }
        assert!(demoted.is_some());
        assert_eq!(ctrl.mode, CamMode::Mouse);
    }

    #[test]
    fn closed_loop_mouse_converges_under_2_and_3_frame_latency_instant_smoothing_and_extreme_cpd() {
        // Test smoothing=0 (instant) and smoothing=2 across 2-frame and 3-frame latency
        // with true_cpd far below (6.0) and far above (40.0) the 14.0 default.
        for &(cpd, lat, smooth, fov) in &[
            (6.0, 2, 0.0, 50.0),
            (40.0, 2, 0.0, 35.0),
            (6.0, 3, 2.0, 50.0),
            (40.0, 3, 0.0, 50.0),
            (22.0, 2, 2.0, 35.0),
        ] {
            let (final_err, max_err, moved) = run_mouse_sim(cpd, lat, smooth, fov);
            assert!(moved, "cpd={cpd} lat={lat}: mouse_moved_cam not set");
            assert!(
                max_err < 20.0,
                "cpd={cpd} lat={lat} smooth={smooth}: oscillated/diverged (max_err={max_err:.2})"
            );
            assert!(
                final_err < 0.35,
                "cpd={cpd} lat={lat} smooth={smooth}: did not converge (final_err={final_err:.3})"
            );
        }
    }

    #[test]
    fn velocity_prediction_tracks_ped_origin_horizontally_only() {
        let mut vt = VelocityTracker::default();
        let dt = 1.0 / 60.0;
        let mut origin = [0.0_f32, 30.0, 1.0];
        let mut lead = origin;
        for _ in 0..20 {
            origin[0] += 6.0 * dt;
            origin[2] += 2.0 * dt; // vertical motion must NOT be led
            let head = [origin[0], origin[1], origin[2] + 0.65];
            lead = vt.predict(7, origin, head, dt, true);
        }
        let expected_head_z = origin[2] + 0.65;
        assert!((lead[2] - expected_head_z).abs() < 1e-5, "vertical lead must be zero");
        assert!(lead[0] > origin[0] + 0.05 && lead[0] < origin[0] + 0.30, "lead_x={}", lead[0] - origin[0]);
    }
}
